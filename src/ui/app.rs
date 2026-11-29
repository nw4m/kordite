// UI reference: Serein (https://github.com/ViceVerse-cz/Serein)
// Complete rewrite fixing: SIGKILL (busy-loop), DMs, mutex-per-frame lock contention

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
use super::theme::DiscordTheme;
use super::widgets;

// ── UI state lives directly on the App struct (no mutex per frame) ─────────────
#[derive(Default)]
struct UiState {
    // current user
    me: Option<User>,
    token: String,

    // navigation
    guilds: Vec<Guild>,
    dm_channels: Vec<Channel>,
    current_guild: Option<String>,   // None = DM view
    channels: Vec<Channel>,
    current_channel: Option<String>,

    // messages per channel id
    messages: HashMap<String, Vec<Message>>,
}

impl UiState {
    fn push_message(&mut self, channel_id: String, msg: Message) {
        let v = self.messages.entry(channel_id).or_default();
        // avoid duplicates from REST + gateway race
        if !v.iter().any(|m| m.id == msg.id) {
            v.push(msg);
        }
        if v.len() > 200 {
            v.drain(0..v.len() - 200);
        }
    }

    fn current_messages(&self) -> &[Message] {
        self.current_channel
            .as_deref()
            .and_then(|id| self.messages.get(id))
            .map(Vec::as_slice)
            .unwrap_or(&[])
    }

    fn channel_name(&self) -> String {
        self.current_channel
            .as_deref()
            .and_then(|id| self.channels.iter().find(|c| c.id == id))
            .map(|c| c.display_name())
            .unwrap_or_default()
    }

    fn in_dm_view(&self) -> bool {
        self.current_guild.is_none()
    }
}

// Events sent from async tasks → UI thread via mpsc
enum Ev {
    LoggedIn { me: User, guilds: Vec<Guild> },
    LoginFailed(String),
    Channels(String, Vec<Channel>),   // guild_id, channels
    DmChannels(Vec<Channel>),
    Messages(String, Vec<Message>),   // channel_id, messages
    NewMessage(Message),
    DeleteMessage { id: String, channel_id: String },
    UpdateAvailable { version: String, url: String },
}

// ── App ────────────────────────────────────────────────────────────────────────
enum Screen { Login, Main }

pub struct App {
    screen: Screen,

    // login form
    token_input: String,
    login_error: Option<String>,
    logging_in: bool,

    // all UI data - no mutex in the hot path
    ui: UiState,

    // shared only with async tasks
    plugin_api: Arc<Mutex<PluginApi>>,

    // event channel from async → UI
    ev_rx: tokio::sync::mpsc::Receiver<Ev>,
    ev_tx: tokio::sync::mpsc::Sender<Ev>,

    // tokio runtime (kept alive here)
    rt: tokio::runtime::Runtime,

    // chat input
    input: String,

    // update banner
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

        let saved_token = session::load_token();
        let has_token = saved_token.is_some();
        let token_input = saved_token.unwrap_or_default();

        let mut app = Self {
            screen: if has_token { Screen::Main } else { Screen::Login },
            token_input: token_input.clone(),
            login_error: None,
            logging_in: false,
            ui: UiState::default(),
            plugin_api: Arc::new(Mutex::new(PluginApi::new())),
            ev_rx,
            ev_tx,
            rt,
            input: String::new(),
            update_version: None,
            update_url: None,
        };

        if has_token {
            app.connect(token_input, cc.egui_ctx.clone());
        }

        app
    }

    // ── start async connection ─────────────────────────────────────────
    fn connect(&mut self, token: String, ctx: egui::Context) {
        self.logging_in = true;
        let tx = self.ev_tx.clone();
        let plugin_api = self.plugin_api.clone();

        self.rt.spawn(async move {
            // load plugins (quick, synchronous inside the lock)
            {
                let mut pa = plugin_api.lock().unwrap();
                PluginLoader::new().load_all(&mut pa).ok();
            }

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

            // fetch DMs right away
            if let Ok(dms) = api.get_dms().await {
                tx.send(Ev::DmChannels(dms)).await.ok();
                ctx.request_repaint();
            }

            // start gateway
            let gw = GatewayClient::new(token);
            if let Ok(mut rx) = gw.connect().await {
                let tx2 = tx.clone();
                let pa2 = plugin_api.clone();
                let ctx2 = ctx.clone();
                tokio::spawn(async move {
                    while let Some(event) = rx.recv().await {
                        match event {
                            GatewayEvent::MessageCreate(msg) => {
                                let mut mc = crate::plugins::api::MessageContext {
                                    author: msg.author.username.clone(),
                                    content: msg.content.clone(),
                                    channel_id: msg.channel_id.clone(),
                                    cancelled: false,
                                };
                                let show = pa2.lock().unwrap().process_message(&mut mc);
                                if show {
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

            // update check
            if let Some(info) = updater::check_for_update().await {
                tx.send(Ev::UpdateAvailable { version: info.new_version, url: info.url }).await.ok();
                ctx.request_repaint();
            }
        });
    }

    // ── drain async events → UiState ──────────────────────────────────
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
                Ev::Channels(guild_id, chs) => {
                    self.ui.channels = chs;
                    self.ui.current_guild = Some(guild_id);
                    self.ui.current_channel = None;
                }
                Ev::DmChannels(dms) => {
                    self.ui.dm_channels = dms;
                }
                Ev::Messages(ch_id, msgs) => {
                    self.ui.current_channel = Some(ch_id.clone());
                    for m in msgs { self.ui.push_message(ch_id.clone(), m); }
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

    // ── load server channels ───────────────────────────────────────────
    fn open_guild(&self, guild_id: String, ctx: &egui::Context) {
        let token = self.ui.token.clone();
        let tx = self.ev_tx.clone();
        let ctx = ctx.clone();
        self.rt.spawn(async move {
            if let Ok(api) = ApiClient::new(token) {
                if let Ok(chs) = api.get_channels(&guild_id).await {
                    tx.send(Ev::Channels(guild_id, chs)).await.ok();
                    ctx.request_repaint();
                }
            }
        });
    }

    // ── open DM view ───────────────────────────────────────────────────
    fn open_dms(&self, ctx: &egui::Context) {
        // channels list = dm_channels, guild = None
        let tx = self.ev_tx.clone();
        let token = self.ui.token.clone();
        let ctx = ctx.clone();
        self.rt.spawn(async move {
            if let Ok(api) = ApiClient::new(token) {
                if let Ok(dms) = api.get_dms().await {
                    tx.send(Ev::DmChannels(dms.clone())).await.ok();
                    // signal to switch view: send empty guild
                    tx.send(Ev::Channels(String::new(), dms)).await.ok();
                    ctx.request_repaint();
                }
            }
        });
    }

    // ── load channel messages ──────────────────────────────────────────
    fn open_channel(&self, channel_id: String, ctx: &egui::Context) {
        let token = self.ui.token.clone();
        let tx = self.ev_tx.clone();
        let ctx = ctx.clone();
        self.rt.spawn(async move {
            if let Ok(api) = ApiClient::new(token) {
                if let Ok(msgs) = api.get_messages(&channel_id, 50).await {
                    tx.send(Ev::Messages(channel_id, msgs)).await.ok();
                    ctx.request_repaint();
                }
            }
        });
    }

    // ── send message ───────────────────────────────────────────────────
    fn send_message(&mut self, ctx: &egui::Context) {
        let content = self.input.trim().to_string();
        if content.is_empty() { return; }
        self.input.clear();

        let Some(channel_id) = self.ui.current_channel.clone() else { return };
        let token = self.ui.token.clone();
        let mut content = content;
        self.plugin_api.lock().unwrap().process_send(&mut content);
        let ctx = ctx.clone();

        self.rt.spawn(async move {
            if let Ok(api) = ApiClient::new(token) {
                if let Err(e) = api.send_message(&channel_id, &content).await {
                    log::error!("send: {e}");
                }
                ctx.request_repaint();
            }
        });
    }

    // ── draw login screen ──────────────────────────────────────────────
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
                                ui.label(RichText::new(err)
                                    .size(13.0).color(DiscordTheme::RED));
                                ui.add_space(8.0);
                            }

                            let label = if self.logging_in { "Connecting…" } else { "Log In" };
                            let btn = Button::new(RichText::new(label)
                                    .size(15.0).color(Color32::WHITE))
                                .fill(DiscordTheme::BLURPLE)
                                .min_size(vec2(400.0, 44.0))
                                .rounding(4.0);

                            if ui.add_enabled(
                                !self.logging_in && !self.token_input.is_empty(), btn
                            ).clicked() {
                                let t = self.token_input.trim().to_string();
                                self.connect(t, ctx.clone());
                            }
                        });
                });
            });
    }

    // ── draw main layout ───────────────────────────────────────────────
    fn draw_main(&mut self, ctx: &egui::Context) {
        // ── server rail (64px) ─────────────────────────────────────────
        SidePanel::left("rail")
            .exact_width(widgets::RAIL_WIDTH)
            .resizable(false)
            .frame(Frame::none().fill(DiscordTheme::BG_DARKEST))
            .show(ctx, |ui| {
                ui.add_space(8.0);
                ScrollArea::vertical()
                    .id_salt("rail_scroll")
                    .show(ui, |ui| {
                        // Home / DMs button
                        let home_sel = self.ui.current_guild.as_deref() == Some("");
                        if widgets::server_button(ui, "🏠", home_sel, false).clicked() {
                            self.open_dms(ctx);
                        }
                        ui.add_space(4.0);

                        // divider
                        let (r, _) = ui.allocate_exact_size(
                            vec2(widgets::RAIL_WIDTH - 24.0, 2.0), Sense::hover()
                        );
                        ui.painter().rect_filled(r, CornerRadius::same(1),
                            DiscordTheme::BG_HOVER);
                        ui.add_space(4.0);

                        // Guild list
                        let guilds: Vec<(String, String)> = self.ui.guilds.iter()
                            .map(|g| (g.id.clone(),
                                g.name.chars().next().unwrap_or('?').to_uppercase().to_string()))
                            .collect();

                        let cur = self.ui.current_guild.clone();
                        for (id, letter) in guilds {
                            let sel = cur.as_deref() == Some(&id);
                            if widgets::server_button(ui, &letter, sel, false).clicked() {
                                self.open_guild(id, ctx);
                            }
                        }
                    });
            });

        // ── channel sidebar (232px) ────────────────────────────────────
        SidePanel::left("sidebar")
            .exact_width(232.0)
            .resizable(false)
            .frame(Frame::none().fill(DiscordTheme::BG_DARK))
            .show(ctx, |ui| {
                // header - guild / DM name
                let header = match &self.ui.current_guild {
                    Some(id) if id.is_empty() => "Direct Messages".to_string(),
                    Some(id) => self.ui.guilds.iter()
                        .find(|g| &g.id == id)
                        .map(|g| g.name.clone())
                        .unwrap_or_default(),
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

                // thin separator
                let sep = ui.available_rect_before_wrap();
                ui.painter().hline(
                    sep.x_range(),
                    sep.top(),
                    Stroke::new(1.0, DiscordTheme::BORDER),
                );
                ui.add_space(1.0);

                // Channel / DM list
                let channels: Vec<(String, String, bool)> = self.ui.channels.iter()
                    .filter(|c| c.is_text())
                    .map(|c| (c.id.clone(), c.display_name(), c.channel_type == 1 || c.channel_type == 3))
                    .collect();
                let cur_ch = self.ui.current_channel.clone();

                // Calculate bottom user panel height so scroll stops above it
                let user_panel_h = 52.0;
                let avail_h = ui.available_height() - user_panel_h;

                ScrollArea::vertical()
                    .id_salt("ch_scroll")
                    .max_height(avail_h)
                    .show(ui, |ui| {
                        ui.add_space(6.0);
                        for (id, name, is_dm) in channels {
                            let sel = cur_ch.as_deref() == Some(&id);
                            if is_dm {
                                // DM: show as @name
                                if widgets::dm_row(ui, &name, sel).clicked() {
                                    self.open_channel(id, ctx);
                                }
                            } else {
                                if widgets::channel_row(ui, &name, sel, false).clicked() {
                                    self.open_channel(id, ctx);
                                }
                            }
                        }
                        ui.add_space(6.0);
                    });

                // User panel pinned at the bottom
                let (uname, uletter) = self.ui.me.as_ref()
                    .map(|u| {
                        let n = u.display_name();
                        let l = n.chars().next().unwrap_or('?').to_uppercase().to_string();
                        (n, l)
                    })
                    .unwrap_or_else(|| ("…".into(), "?".into()));

                ui.with_layout(Layout::bottom_up(Align::LEFT), |ui| {
                    Frame::none()
                        .fill(DiscordTheme::BG_DARKEST)
                        .inner_margin(Margin { left: 8, right: 8, top: 8, bottom: 8 })
                        .show(ui, |ui| {
                            ui.set_min_width(ui.available_width());
                            ui.set_height(user_panel_h - 16.0);
                            ui.horizontal(|ui| {
                                widgets::avatar(ui, &uletter, 32.0,
                                    widgets::avatar_color_pub(&uletter));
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

        // ── main chat area ─────────────────────────────────────────────
        CentralPanel::default()
            .frame(Frame::none().fill(DiscordTheme::BG_MID))
            .show(ctx, |ui| {
                // channel header bar
                let ch_name = self.ui.channel_name();
                Frame::none()
                    .fill(DiscordTheme::BG_MID)
                    .inner_margin(Margin { left: 16, right: 16, top: 12, bottom: 10 })
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            let prefix = if self.ui.in_dm_view() && !ch_name.is_empty() { "@" } else { "#" };
                            ui.label(RichText::new(prefix)
                                .size(20.0).strong().color(DiscordTheme::TEXT_DARK));
                            ui.add_space(2.0);
                            ui.label(RichText::new(
                                if ch_name.is_empty() { "Select a channel" } else { &ch_name }
                            ).size(15.0).strong().color(DiscordTheme::TEXT_PRIMARY));
                        });
                    });

                // border under header
                let r = ui.available_rect_before_wrap();
                ui.painter().hline(r.x_range(), r.top(),
                    Stroke::new(1.0, DiscordTheme::BORDER));
                ui.add_space(1.0);

                // Update banner
                if let Some(ver) = self.update_version.clone() {
                    Frame::none()
                        .fill(DiscordTheme::BLURPLE)
                        .inner_margin(Margin { left: 12, right: 12, top: 6, bottom: 6 })
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(format!("New version available: {ver}"))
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

                // ── input box (bottom) ─────────────────────────────────
                // Render bottom-up so scroll area gets the remaining space
                let input_h = 52.0;
                let msgs_h = ui.available_height() - input_h;

                // Message list
                let messages: Vec<Message> = self.ui.current_messages().to_vec();
                let my_id = self.ui.me.as_ref().map(|u| u.id.as_str()).unwrap_or("").to_string();

                let scroll = ScrollArea::vertical()
                    .id_salt("msgs")
                    .max_height(msgs_h)
                    .auto_shrink([false, false])
                    .stick_to_bottom(true);

                scroll.show(ui, |ui| {
                    if messages.is_empty() && !ch_name.is_empty() {
                        ui.add_space(60.0);
                        ui.vertical_centered(|ui| {
                            let prefix = if self.ui.in_dm_view() { "@" } else { "#" };
                            ui.label(RichText::new(format!("{prefix} {ch_name}"))
                                .size(26.0).strong().color(DiscordTheme::TEXT_PRIMARY));
                            ui.add_space(6.0);
                            ui.label(RichText::new("No messages yet.")
                                .size(14.0).color(DiscordTheme::TEXT_DARK));
                        });
                    }

                    for msg in &messages {
                        widgets::message_row(
                            ui,
                            &msg.author.display_name(),
                            &msg.formatted_time(),
                            &msg.content,
                            msg.mentions_user(&my_id),
                        );
                    }
                    ui.add_space(8.0);
                });

                // Input
                Frame::none()
                    .fill(DiscordTheme::BG_MID)
                    .inner_margin(Margin { left: 16, right: 16, top: 8, bottom: 10 })
                    .show(ui, |ui| {
                        let can_send = self.ui.current_channel.is_some();
                        let hint = if ch_name.is_empty() {
                            "Select a channel first…".to_string()
                        } else {
                            format!("Message #{ch_name}")
                        };

                        let te = TextEdit::singleline(&mut self.input)
                            .hint_text(hint)
                            .desired_width(f32::INFINITY)
                            .font(FontId::proportional(15.0))
                            .margin(vec2(14.0, 10.0))
                            .background_color(DiscordTheme::BG_INPUT);

                        let r = ui.add_enabled(can_send, te);

                        if r.lost_focus() && ctx.input(|i| i.key_pressed(Key::Enter)) {
                            self.send_message(ctx);
                            // keep focus on the input after sending
                            r.request_focus();
                        }
                    });
            });
    }
}

// ── eframe integration ─────────────────────────────────────────────────────────
impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.drain_events();

        match self.screen {
            Screen::Login => self.draw_login(ctx),
            Screen::Main  => self.draw_main(ctx),
        }

        // CRITICAL: only repaint when asked via request_repaint(), not every frame.
        // Without this egui spins the CPU at 100% and OOM-kills the process.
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
