// Kordite UI - Discord-like layout
// Reference: Serein (https://github.com/ViceVerse-cz/Serein)

use anyhow::Result;
use egui::*;
use log::info;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use crate::api::ApiClient;
use crate::gateway::{GatewayClient, GatewayEvent};
use crate::models::{Channel, Guild, Message, User};
use crate::plugins::{PluginApi, PluginLoader};
use crate::session;
use crate::updater;
use super::image_cache::ImageCache;
use super::rtl;
use super::theme::DiscordTheme;
use super::widgets;

// ── UI state (all on the struct, no mutex in the draw path) ───────────────────
#[derive(Default)]
struct UiState {
    me: Option<User>,
    token: String,
    guilds: Vec<Guild>,
    current_guild: Option<String>,   // None = not selected, "" = DM view
    channels: Vec<Channel>,          // current view's channels
    current_channel: Option<String>,
    messages: HashMap<String, Vec<Message>>,
    loading_channel: bool,
}

impl UiState {
    fn push_message(&mut self, channel_id: String, msg: Message) {
        let v = self.messages.entry(channel_id).or_default();
        if !v.iter().any(|m| m.id == msg.id) {
            v.push(msg);
        }
        if v.len() > 200 {
            v.drain(0..v.len() - 200);
        }
    }

    fn current_messages(&self) -> &[Message] {
        self.current_channel.as_deref()
            .and_then(|id| self.messages.get(id))
            .map(Vec::as_slice)
            .unwrap_or(&[])
    }

    fn channel_name(&self) -> String {
        self.current_channel.as_deref()
            .and_then(|id| self.channels.iter().find(|c| c.id == id))
            .map(|c| c.display_name())
            .unwrap_or_default()
    }

    fn in_dm_view(&self) -> bool {
        self.current_guild.as_deref() == Some("")
    }
}

// ── events async → UI ─────────────────────────────────────────────────────────
enum Ev {
    LoggedIn { me: User, guilds: Vec<Guild> },
    LoginFailed(String),
    GuildChannels { guild_id: String, channels: Vec<Channel> },
    DmChannels(Vec<Channel>),
    Messages { channel_id: String, messages: Vec<Message> },
    NewMessage(Message),
    DeleteMessage { id: String, channel_id: String },
    UpdateAvailable { version: String, url: String },
}

// ── App ────────────────────────────────────────────────────────────────────────
enum Screen { Login, Main }

pub struct App {
    screen: Screen,
    token_input: String,
    login_error: Option<String>,
    logging_in: bool,

    ui: UiState,
    images: ImageCache,

    plugin_api: Arc<Mutex<PluginApi>>,
    ev_rx: tokio::sync::mpsc::Receiver<Ev>,
    ev_tx: tokio::sync::mpsc::Sender<Ev>,
    rt: tokio::runtime::Runtime,

    input: String,
    update_version: Option<String>,
    update_url: Option<String>,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        super::theme::apply(&cc.egui_ctx);

        let rt = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .expect("tokio runtime");

        let (ev_tx, ev_rx) = tokio::sync::mpsc::channel(256);
        let saved = session::load_token();
        let has = saved.is_some();
        let token_input = saved.unwrap_or_default();

        let mut app = Self {
            screen: if has { Screen::Main } else { Screen::Login },
            token_input: token_input.clone(),
            login_error: None,
            logging_in: false,
            ui: UiState::default(),
            images: ImageCache::default(),
            plugin_api: Arc::new(Mutex::new(PluginApi::new())),
            ev_rx,
            ev_tx,
            rt,
            input: String::new(),
            update_version: None,
            update_url: None,
        };

        if has {
            app.connect(token_input, cc.egui_ctx.clone());
        }
        app
    }

    fn connect(&mut self, token: String, ctx: egui::Context) {
        self.logging_in = true;
        let tx = self.ev_tx.clone();
        let pa = self.plugin_api.clone();

        self.rt.spawn(async move {
            { PluginLoader::new().load_all(&mut pa.lock().unwrap()).ok(); }

            let api = match ApiClient::new(token.clone()) {
                Ok(a) => Arc::new(a),
                Err(e) => { tx.send(Ev::LoginFailed(e.to_string())).await.ok(); return; }
            };
            let me = match api.get_me().await {
                Ok(u) => u,
                Err(e) => { tx.send(Ev::LoginFailed(format!("invalid token: {e}"))).await.ok(); return; }
            };
            info!("logged in as {}", me.display_name());
            session::save_token(&token).ok();

            let guilds = api.get_guilds().await.unwrap_or_default();
            tx.send(Ev::LoggedIn { me, guilds }).await.ok();
            ctx.request_repaint();

            if let Ok(dms) = api.get_dms().await {
                tx.send(Ev::DmChannels(dms)).await.ok();
                ctx.request_repaint();
            }

            // gateway
            let gw = GatewayClient::new(token);
            if let Ok(mut rx) = gw.connect().await {
                let tx2 = tx.clone();
                let pa2 = pa.clone();
                let ctx2 = ctx.clone();
                tokio::spawn(async move {
                    while let Some(ev) = rx.recv().await {
                        match ev {
                            GatewayEvent::MessageCreate(msg) => {
                                let mut mc = crate::plugins::api::MessageContext {
                                    author: msg.author.username.clone(),
                                    content: msg.content.clone(),
                                    channel_id: msg.channel_id.clone(),
                                    cancelled: false,
                                };
                                if pa2.lock().unwrap().process_message(&mut mc) {
                                    tx2.send(Ev::NewMessage(msg)).await.ok();
                                    ctx2.request_repaint();
                                }
                            }
                            GatewayEvent::MessageDelete { id, channel_id } => {
                                tx2.send(Ev::DeleteMessage { id, channel_id }).await.ok();
                                ctx2.request_repaint();
                            }
                            _ => {}
                        }
                    }
                });
            }

            if let Some(info) = updater::check_for_update().await {
                tx.send(Ev::UpdateAvailable { version: info.new_version, url: info.url }).await.ok();
                ctx.request_repaint();
            }
        });
    }

    fn drain_events(&mut self) {
        while let Ok(ev) = self.ev_rx.try_recv() {
            match ev {
                Ev::LoggedIn { me, guilds } => {
                    self.ui.token = self.token_input.clone();
                    self.ui.me = Some(me);
                    self.ui.guilds = guilds;
                    self.screen = Screen::Main;
                    self.logging_in = false;
                    self.login_error = None;
                }
                Ev::LoginFailed(e) => {
                    self.login_error = Some(e);
                    self.logging_in = false;
                }
                Ev::GuildChannels { guild_id, channels } => {
                    self.ui.channels = channels;
                    self.ui.current_guild = Some(guild_id);
                    self.ui.current_channel = None;
                    self.ui.loading_channel = false;
                }
                Ev::DmChannels(dms) => {
                    // if currently in DM view, update channels list too
                    if self.ui.in_dm_view() {
                        self.ui.channels = dms;
                    } else {
                        // store separately and use when switching to DM view
                        // keep them available via a flag
                        self.ui.channels = dms.clone();
                    }
                }
                Ev::Messages { channel_id, messages } => {
                    self.ui.current_channel = Some(channel_id.clone());
                    for m in messages { self.ui.push_message(channel_id.clone(), m); }
                    self.ui.loading_channel = false;
                }
                Ev::NewMessage(msg) => {
                    let ch = msg.channel_id.clone();
                    self.ui.push_message(ch, msg);
                }
                Ev::DeleteMessage { id, channel_id } => {
                    if let Some(v) = self.ui.messages.get_mut(&channel_id) {
                        v.retain(|m| m.id != id);
                    }
                }
                Ev::UpdateAvailable { version, url } => {
                    self.update_version = Some(version);
                    self.update_url = Some(url);
                }
            }
        }
    }

    fn open_guild(&self, guild_id: String, ctx: &egui::Context) {
        let token = self.ui.token.clone();
        let tx = self.ev_tx.clone();
        let ctx = ctx.clone();
        self.rt.spawn(async move {
            if let Ok(api) = ApiClient::new(token) {
                if let Ok(mut chs) = api.get_channels(&guild_id).await {
                    // sort by position
                    chs.sort_by_key(|c| c.position.unwrap_or(0));
                    tx.send(Ev::GuildChannels { guild_id, channels: chs }).await.ok();
                    ctx.request_repaint();
                }
            }
        });
    }

    fn open_dms(&self, ctx: &egui::Context) {
        let token = self.ui.token.clone();
        let tx = self.ev_tx.clone();
        let ctx = ctx.clone();
        self.rt.spawn(async move {
            if let Ok(api) = ApiClient::new(token) {
                if let Ok(dms) = api.get_dms().await {
                    // signal DM view: empty guild_id = DM view
                    tx.send(Ev::GuildChannels { guild_id: String::new(), channels: dms.clone() }).await.ok();
                    tx.send(Ev::DmChannels(dms)).await.ok();
                    ctx.request_repaint();
                }
            }
        });
    }

    fn open_channel(&mut self, channel_id: String, ctx: &egui::Context) {
        // if already loaded, just switch
        if self.ui.messages.contains_key(&channel_id) {
            self.ui.current_channel = Some(channel_id);
            return;
        }
        self.ui.loading_channel = true;
        self.ui.current_channel = Some(channel_id.clone());
        let token = self.ui.token.clone();
        let tx = self.ev_tx.clone();
        let ctx = ctx.clone();
        self.rt.spawn(async move {
            if let Ok(api) = ApiClient::new(token) {
                if let Ok(msgs) = api.get_messages(&channel_id, 50).await {
                    tx.send(Ev::Messages { channel_id, messages: msgs }).await.ok();
                    ctx.request_repaint();
                }
            }
        });
    }

    fn send_message(&mut self, ctx: &egui::Context) {
        let content = self.input.trim().to_string();
        if content.is_empty() { return; }
        self.input.clear();
        let Some(ch) = self.ui.current_channel.clone() else { return };
        let token = self.ui.token.clone();
        let mut content = content;
        self.plugin_api.lock().unwrap().process_send(&mut content);
        let ctx = ctx.clone();
        self.rt.spawn(async move {
            if let Ok(api) = ApiClient::new(token) {
                if let Err(e) = api.send_message(&ch, &content).await {
                    log::error!("send: {e}");
                }
                ctx.request_repaint();
            }
        });
    }

    // ── draw helpers ───────────────────────────────────────────────────

    /// Draw a guild icon: image if available, letter fallback
    fn guild_icon(&mut self, ui: &mut Ui, guild: &Guild, size: f32, selected: bool) {
        if let Some(url) = guild.icon_url() {
            if let Some(tex) = self.images.get_or_fetch(&url, ui.ctx(), &self.rt) {
                let img = Image::from_texture(tex)
                    .fit_to_exact_size(vec2(size, size))
                    .rounding(if selected { 14.0 } else { size / 2.0 });
                ui.add(img);
                return;
            }
        }
        // fallback letter
        let letter = guild.name.chars().next().unwrap_or('?').to_uppercase().to_string();
        widgets::avatar_rect(ui, &letter, size, selected);
    }

    /// Draw a user/channel avatar: image if available, letter fallback
    fn user_avatar(&mut self, ui: &mut Ui, url: Option<&str>, letter: &str, size: f32) {
        if let Some(url) = url {
            if let Some(tex) = self.images.get_or_fetch(url, ui.ctx(), &self.rt) {
                let img = Image::from_texture(tex)
                    .fit_to_exact_size(vec2(size, size))
                    .rounding(size / 2.0);
                ui.add(img);
                return;
            }
        }
        widgets::avatar(ui, letter, size, widgets::avatar_color_pub(letter));
    }

    // ── login screen ───────────────────────────────────────────────────
    fn draw_login(&mut self, ctx: &egui::Context) {
        CentralPanel::default()
            .frame(Frame::none().fill(DiscordTheme::BG_MID))
            .show(ctx, |ui| {
                ui.vertical_centered(|ui| {
                    ui.add_space(100.0);
                    ui.label(RichText::new("Welcome back!")
                        .size(28.0).strong().color(DiscordTheme::TEXT_PRIMARY));
                    ui.add_space(6.0);
                    ui.label(RichText::new("Enter your Discord token to continue.")
                        .size(14.0).color(DiscordTheme::TEXT_DARK));
                    ui.add_space(28.0);

                    Frame::none()
                        .fill(DiscordTheme::BG_DARK)
                        .rounding(8.0)
                        .inner_margin(32.0)
                        .show(ui, |ui| {
                            ui.set_width(400.0);
                            ui.label(RichText::new("TOKEN")
                                .size(11.0).strong().color(DiscordTheme::TEXT_DARK));
                            ui.add_space(6.0);
                            ui.add(TextEdit::singleline(&mut self.token_input)
                                .password(true)
                                .desired_width(f32::INFINITY)
                                .font(FontId::proportional(15.0))
                                .margin(vec2(12.0, 8.0)));
                            ui.add_space(16.0);

                            if let Some(err) = &self.login_error {
                                ui.label(RichText::new(err).size(13.0).color(DiscordTheme::RED));
                                ui.add_space(8.0);
                            }

                            let lbl = if self.logging_in { "Connecting…" } else { "Log In" };
                            if ui.add_enabled(
                                !self.logging_in && !self.token_input.is_empty(),
                                Button::new(RichText::new(lbl).size(15.0).color(Color32::WHITE))
                                    .fill(DiscordTheme::BLURPLE)
                                    .min_size(vec2(400.0, 44.0))
                                    .rounding(4.0),
                            ).clicked() {
                                let t = self.token_input.trim().to_string();
                                self.connect(t, ctx.clone());
                            }
                        });
                });
            });
    }

    // ── main layout ────────────────────────────────────────────────────
    fn draw_main(&mut self, ctx: &egui::Context) {
        // poll image downloads every frame
        self.images.poll();
        self.images.upload_ready(ctx);

        // ── rail (64px) ────────────────────────────────────────────────
        SidePanel::left("rail")
            .exact_width(widgets::RAIL_WIDTH)
            .resizable(false)
            .frame(Frame::none().fill(DiscordTheme::BG_DARKEST))
            .show(ctx, |ui| {
                ui.add_space(8.0);
                ScrollArea::vertical().id_salt("rail_sc").show(ui, |ui| {
                    // Home button
                    let home_sel = self.ui.in_dm_view();
                    if widgets::server_button_text(ui, "@", home_sel).clicked() {
                        self.open_dms(ctx);
                    }
                    ui.add_space(4.0);

                    // divider
                    let (r, _) = ui.allocate_exact_size(
                        vec2(widgets::RAIL_WIDTH - 24.0, 2.0), Sense::hover());
                    ui.painter().rect_filled(r, CornerRadius::same(1), DiscordTheme::BG_HOVER);
                    ui.add_space(4.0);

                    // guilds
                    let guild_data: Vec<(String, String, Option<String>)> = self.ui.guilds.iter()
                        .map(|g| (g.id.clone(), g.name.clone(), g.icon_url()))
                        .collect();

                    let cur = self.ui.current_guild.clone();
                    for (id, name, icon_url) in guild_data {
                        let sel = cur.as_deref() == Some(&id);
                        let first = name.chars().next().unwrap_or('?').to_uppercase().to_string();

                        let (outer, resp) = ui.allocate_exact_size(
                            vec2(widgets::RAIL_WIDTH, 48.0), Sense::click());

                        if ui.is_rect_visible(outer) {
                            // pill indicator
                            let pill_h: f32 = if sel { 40.0 } else if resp.hovered() { 20.0 } else { 0.0 };
                            if pill_h > 0.0 {
                                let pr = Rect::from_min_size(
                                    outer.left_top() + vec2(0.0, (48.0 - pill_h) / 2.0),
                                    vec2(4.0, pill_h),
                                );
                                ui.painter().rect_filled(pr, CornerRadius::same(2), DiscordTheme::TEXT_PRIMARY);
                            }

                            let tile = Rect::from_center_size(
                                outer.center() + vec2(2.0, 0.0),
                                vec2(widgets::RAIL_TILE, widgets::RAIL_TILE),
                            );
                            let rounding = if sel || resp.hovered() { 14.0_f32 } else { 20.0_f32 };

                            // try image
                            let mut drew_image = false;
                            if let Some(url) = &icon_url {
                                if let Some(tex) = self.images.get_or_fetch(url, ctx, &self.rt) {
                                    let img = Image::from_texture(tex)
                                        .fit_to_exact_size(vec2(widgets::RAIL_TILE, widgets::RAIL_TILE))
                                        .rounding(rounding);
                                    ui.put(tile, img);
                                    drew_image = true;
                                }
                            }

                            if !drew_image {
                                let bg = if sel { DiscordTheme::BLURPLE }
                                         else if resp.hovered() { DiscordTheme::BG_HOVER }
                                         else { DiscordTheme::BG_DARK };
                                ui.painter().rect_filled(tile, rounding as u8, bg);
                                ui.painter().text(
                                    tile.center(), Align2::CENTER_CENTER, &first,
                                    FontId::proportional(15.0),
                                    if sel { Color32::WHITE } else { DiscordTheme::TEXT_MUTED },
                                );
                            }

                            // hover tooltip with guild name
                            if resp.hovered() {
                                // show name tooltip to the right
                                egui::show_tooltip_at(ctx, ui.layer_id(), Id::new(&id).with("tt"),
                                    pos2(outer.right() + 8.0, outer.center().y),
                                    |ui| { ui.label(&name); },
                                );
                            }
                        }

                        if resp.clicked() { self.open_guild(id, ctx); }
                    }
                });
            });

        // ── sidebar (232px) ────────────────────────────────────────────
        SidePanel::left("sidebar")
            .exact_width(232.0)
            .resizable(false)
            .frame(Frame::none().fill(DiscordTheme::BG_DARK))
            .show(ctx, |ui| {
                // header
                let header = match self.ui.current_guild.as_deref() {
                    Some("") => "Direct Messages".to_string(),
                    Some(id) => self.ui.guilds.iter()
                        .find(|g| g.id == id).map(|g| g.name.clone()).unwrap_or_default(),
                    None => "Direct Messages".to_string(),
                };

                Frame::none()
                    .fill(DiscordTheme::BG_DARK)
                    .inner_margin(Margin { left: 16, right: 8, top: 14, bottom: 10 })
                    .show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        ui.label(RichText::new(&header)
                            .size(15.0).strong().color(DiscordTheme::TEXT_PRIMARY));
                    });

                let sep = ui.available_rect_before_wrap();
                ui.painter().hline(sep.x_range(), sep.top(),
                    Stroke::new(1.0, DiscordTheme::BORDER));
                ui.add_space(1.0);

                let channels: Vec<Channel> = self.ui.channels.iter()
                    .filter(|c| c.is_text())
                    .cloned().collect();
                let cur_ch = self.ui.current_channel.clone();
                let in_dm = self.ui.in_dm_view();

                // reserve space for user panel
                let user_h = 54.0;
                ScrollArea::vertical()
                    .id_salt("ch_sc")
                    .max_height(ui.available_height() - user_h)
                    .show(ui, |ui| {
                        ui.add_space(6.0);
                        for ch in &channels {
                            let sel = cur_ch.as_deref() == Some(&ch.id);
                            let name = ch.display_name();
                            // clean emoji from channel names (avoid □ boxes)
                            let display_name = rtl::clean_channel_name(&name);

                            if in_dm {
                                // DM row with avatar
                                let av_url = ch.dm_avatar_url();
                                let first = name.chars().next().unwrap_or('?').to_uppercase().to_string();
                                let color = widgets::avatar_color_pub(&first);

                                let desired = vec2(ui.available_width(), 42.0);
                                let (rect, resp) = ui.allocate_exact_size(desired, Sense::click());

                                if ui.is_rect_visible(rect) {
                                    if sel || resp.hovered() {
                                        let bg = if sel { DiscordTheme::BG_SELECTED } else { DiscordTheme::BG_HOVER };
                                        ui.painter().rect_filled(
                                            rect.shrink2(vec2(8.0, 1.0)), CornerRadius::same(4), bg);
                                    }

                                    let av_size = 28.0;
                                    let av_rect = Rect::from_center_size(
                                        rect.left_center() + vec2(20.0, 0.0),
                                        vec2(av_size, av_size),
                                    );

                                    // try avatar image
                                    let mut drew = false;
                                    if let Some(url) = &av_url {
                                        if let Some(tex) = self.images.get_or_fetch(url, ctx, &self.rt) {
                                            let img = Image::from_texture(tex)
                                                .fit_to_exact_size(vec2(av_size, av_size))
                                                .rounding(av_size / 2.0);
                                            ui.put(av_rect, img);
                                            drew = true;
                                        }
                                    }
                                    if !drew {
                                        ui.painter().rect_filled(av_rect, CornerRadius::same((av_size/2.0) as u8), color);
                                        ui.painter().text(av_rect.center(), Align2::CENTER_CENTER,
                                            &first, FontId::proportional(11.0), Color32::WHITE);
                                    }

                                    let tc = if sel { DiscordTheme::TEXT_PRIMARY } else { DiscordTheme::TEXT_DARK };
                                    let nx = rect.left() + 50.0;
                                    let galley = ui.painter().layout(
                                        display_name.clone(), FontId::proportional(14.0), tc,
                                        rect.right() - nx - 8.0);
                                    ui.painter().galley(
                                        pos2(nx, rect.center().y - galley.rect.height() / 2.0),
                                        galley, tc);
                                }

                                if resp.clicked() { self.open_channel(ch.id.clone(), ctx); }
                            } else {
                                // regular channel row - clean emoji from name
                                if widgets::channel_row(ui, &display_name, sel, false).clicked() {
                                    self.open_channel(ch.id.clone(), ctx);
                                }
                            }
                        }
                        ui.add_space(6.0);
                    });

                // user panel
                let (uname, uletter, uavatar) = self.ui.me.as_ref()
                    .map(|u| {
                        let n = u.display_name();
                        let l = n.chars().next().unwrap_or('?').to_uppercase().to_string();
                        let av = u.avatar_url();
                        (n, l, av)
                    })
                    .unwrap_or_else(|| ("…".into(), "?".into(), String::new()));

                ui.with_layout(Layout::bottom_up(Align::LEFT), |ui| {
                    Frame::none()
                        .fill(DiscordTheme::BG_DARKEST)
                        .inner_margin(Margin { left: 8, right: 8, top: 8, bottom: 8 })
                        .show(ui, |ui| {
                            ui.set_min_width(ui.available_width());
                            ui.horizontal(|ui| {
                                // user avatar
                                let av_url = if uavatar.is_empty() { None } else { Some(uavatar.as_str()) };
                                self.user_avatar(ui, av_url, &uletter, 32.0);
                                ui.add_space(8.0);
                                ui.vertical(|ui| {
                                    ui.label(RichText::new(&uname)
                                        .size(13.0).strong().color(DiscordTheme::TEXT_PRIMARY));
                                    ui.label(RichText::new("Online")
                                        .size(11.0).color(DiscordTheme::GREEN));
                                });
                            });
                        });
                });
            });

        // ── chat area ──────────────────────────────────────────────────
        CentralPanel::default()
            .frame(Frame::none().fill(DiscordTheme::BG_MID))
            .show(ctx, |ui| {
                let ch_name = self.ui.channel_name();
                let in_dm = self.ui.in_dm_view();

                // header
                Frame::none()
                    .fill(DiscordTheme::BG_MID)
                    .inner_margin(Margin { left: 16, right: 16, top: 12, bottom: 10 })
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            let pfx = if in_dm && !ch_name.is_empty() { "@" } else { "#" };
                            ui.label(RichText::new(pfx)
                                .size(20.0).strong().color(DiscordTheme::TEXT_DARK));
                            ui.add_space(2.0);
                            ui.label(RichText::new(
                                if ch_name.is_empty() { "Select a channel" } else { &ch_name }
                            ).size(15.0).strong().color(DiscordTheme::TEXT_PRIMARY));

                            if self.ui.loading_channel {
                                ui.add_space(8.0);
                                ui.label(RichText::new("Loading…")
                                    .size(12.0).color(DiscordTheme::TEXT_DARK));
                            }
                        });
                    });

                let r = ui.available_rect_before_wrap();
                ui.painter().hline(r.x_range(), r.top(), Stroke::new(1.0, DiscordTheme::BORDER));
                ui.add_space(1.0);

                // update banner
                if let Some(ver) = self.update_version.clone() {
                    Frame::none()
                        .fill(DiscordTheme::BLURPLE)
                        .inner_margin(Margin { left: 12, right: 12, top: 6, bottom: 6 })
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(format!("New version: {ver}"))
                                    .size(13.0).color(Color32::WHITE));
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if ui.small_button("Download").clicked() {
                                        if let Some(url) = &self.update_url {
                                            open::that(url).ok();
                                        }
                                    }
                                });
                            });
                        });
                }

                // input at bottom
                let input_h = 54.0;
                let msgs_h = ui.available_height() - input_h;

                // messages
                let messages: Vec<Message> = self.ui.current_messages().to_vec();
                let my_id = self.ui.me.as_ref().map(|u| u.id.clone()).unwrap_or_default();

                ScrollArea::vertical()
                    .id_salt("msgs")
                    .max_height(msgs_h)
                    .auto_shrink([false, false])
                    .stick_to_bottom(true)
                    .show(ui, |ui| {
                        if messages.is_empty() && !ch_name.is_empty() && !self.ui.loading_channel {
                            ui.add_space(60.0);
                            ui.vertical_centered(|ui| {
                                let pfx = if in_dm { "@" } else { "#" };
                                ui.label(RichText::new(format!("{pfx} {ch_name}"))
                                    .size(26.0).strong().color(DiscordTheme::TEXT_PRIMARY));
                                ui.add_space(6.0);
                                ui.label(RichText::new("No messages here yet.")
                                    .size(14.0).color(DiscordTheme::TEXT_DARK));
                            });
                        }

                        let avail_w = ui.available_width();
                        for msg in &messages {
                            let author = msg.author.display_name();
                            let av_url = msg.author.avatar_url();
                            let first = author.chars().next().unwrap_or('?').to_uppercase().to_string();
                            let color = widgets::avatar_color_pub(&first);

                            ui.scope(|ui| {
                                ui.set_max_width(avail_w);
                                ui.horizontal_top(|ui| {
                                    ui.add_space(16.0);

                                    // author avatar (40px)
                                    let av_size = 40.0;
                                    let (av_rect, _) = ui.allocate_exact_size(
                                        vec2(av_size, av_size), Sense::hover());
                                    if ui.is_rect_visible(av_rect) {
                                        let mut drew = false;
                                        if let Some(tex) = self.images.get_or_fetch(&av_url, ui.ctx(), &self.rt) {
                                            let img = Image::from_texture(tex)
                                                .fit_to_exact_size(vec2(av_size, av_size))
                                                .rounding(av_size / 2.0);
                                            ui.put(av_rect, img);
                                            drew = true;
                                        }
                                        if !drew {
                                            ui.painter().rect_filled(
                                                av_rect, CornerRadius::same((av_size/2.0) as u8), color);
                                            ui.painter().text(
                                                av_rect.center(), Align2::CENTER_CENTER,
                                                &first, FontId::proportional(16.0), Color32::WHITE);
                                        }
                                    }

                                    ui.add_space(12.0);

                                    let text_w = (avail_w - 16.0 - av_size - 12.0 - 16.0).max(80.0);
                                    ui.vertical(|ui| {
                                        ui.set_max_width(text_w);
                                        // author + time
                                        ui.horizontal_wrapped(|ui| {
                                            ui.label(RichText::new(&author)
                                                .size(15.0).strong().color(DiscordTheme::TEXT_PRIMARY));
                                            ui.add_space(4.0);
                                            ui.label(RichText::new(msg.formatted_time())
                                                .size(11.0).color(DiscordTheme::TEXT_DARK));
                                        });
                                        // content
                                        if !msg.content.is_empty() {
                                            let mention_me = msg.mentions_user(&my_id);
                                            let tc = if mention_me {
                                                DiscordTheme::TEXT_PRIMARY
                                            } else {
                                                DiscordTheme::TEXT_MUTED
                                            };
                                            // apply RTL reordering for Arabic/Hebrew text
                                            let display_content = rtl::visual_order(&msg.content);
                                            ui.label(RichText::new(&display_content).size(15.0).color(tc));
                                        }
                                        // attachments info
                                        for att in &msg.attachments {
                                            ui.label(RichText::new(format!("📎 {}", att.filename))
                                                .size(13.0).color(DiscordTheme::LINK));
                                        }
                                    });
                                });
                            });
                            ui.add_space(6.0);
                        }
                        ui.add_space(8.0);
                    });

                // input
                Frame::none()
                    .fill(DiscordTheme::BG_MID)
                    .inner_margin(Margin { left: 16, right: 16, top: 6, bottom: 10 })
                    .show(ui, |ui| {
                        let can = self.ui.current_channel.is_some();
                        let hint = if ch_name.is_empty() { "Select a channel…".into() }
                                   else { format!("Message #{ch_name}") };
                        let te = TextEdit::singleline(&mut self.input)
                            .hint_text(hint)
                            .desired_width(f32::INFINITY)
                            .font(FontId::proportional(15.0))
                            .margin(vec2(14.0, 10.0))
                            .background_color(DiscordTheme::BG_INPUT);
                        let r = ui.add_enabled(can, te);
                        if r.lost_focus() && ctx.input(|i| i.key_pressed(Key::Enter)) {
                            self.send_message(ctx);
                            r.request_focus();
                        }
                    });
            });
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.drain_events();

        match self.screen {
            Screen::Login => self.draw_login(ctx),
            Screen::Main  => self.draw_main(ctx),
        }

        // only repaint when explicitly asked - prevents CPU busy-loop / SIGKILL
        ctx.request_repaint_after(std::time::Duration::from_secs(60));
    }
}

pub fn run() -> Result<()> {
    eframe::run_native(
        "Kordite",
        eframe::NativeOptions {
            viewport: egui::ViewportBuilder::default()
                .with_title("Kordite")
                .with_inner_size([1020.0, 660.0])
                .with_min_inner_size([680.0, 440.0]),
            ..Default::default()
        },
        Box::new(|cc| Ok(Box::new(App::new(cc)))),
    ).map_err(|e| anyhow::anyhow!("{e}"))
}
