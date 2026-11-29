// UI reference: Serein (https://github.com/ViceVerse-cz/Serein)
// layout and color tokens inspired by their design, rewritten for egui + slint→egui migration

use std::sync::{Arc, Mutex};
use anyhow::Result;
use egui::*;
use log::info;

use crate::api::ApiClient;
use crate::gateway::{GatewayClient, GatewayEvent};
use crate::models::Message;
use crate::plugins::{PluginApi, PluginLoader};
use crate::session;
use crate::updater;
use super::image_cache::create_cache;
use super::state::AppState;
use super::theme::DiscordTheme;
use super::widgets;

// what screen we're showing
enum Screen {
    Login,
    Main,
}

pub struct App {
    screen: Screen,

    // login form fields
    token_input: String,
    login_error: Option<String>,
    logging_in: bool,

    // shared state between UI and async tasks
    state: Arc<Mutex<AppState>>,
    plugin_api: Arc<Mutex<PluginApi>>,

    // channel of events coming from the async runtime into the UI
    event_rx: Option<tokio::sync::mpsc::Receiver<UiEvent>>,
    event_tx: Option<tokio::sync::mpsc::Sender<UiEvent>>,

    // the tokio runtime - we keep it alive here
    rt: tokio::runtime::Runtime,

    // message input
    input_text: String,

    // update banner
    update_version: Option<String>,
    update_url: Option<String>,

    // scroll to bottom on new messages
    scroll_to_bottom: bool,
}

// events the async tasks send to the UI thread
enum UiEvent {
    LoggedIn,
    LoginFailed(String),
    GuildsLoaded,
    ChannelsLoaded,
    MessagesLoaded,
    NewMessage,
    UpdateAvailable { version: String, url: String },
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        super::theme::apply(&cc.egui_ctx);

        let rt = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .expect("tokio runtime failed");

        let (event_tx, event_rx) = tokio::sync::mpsc::channel(64);

        // check for saved token on startup
        let saved_token = session::load_token();
        let screen = if saved_token.is_some() { Screen::Main } else { Screen::Login };
        let token_input = saved_token.unwrap_or_default();

        let mut app = Self {
            screen,
            token_input: token_input.clone(),
            login_error: None,
            logging_in: false,
            state: AppState::new(),
            plugin_api: Arc::new(Mutex::new(PluginApi::new())),
            event_rx: Some(event_rx),
            event_tx: Some(event_tx),
            rt,
            input_text: String::new(),
            update_version: None,
            update_url: None,
            scroll_to_bottom: false,
        };

        // if we had a saved token, start connecting immediately
        if !token_input.is_empty() {
            app.start_connection(token_input, cc.egui_ctx.clone());
        }

        app
    }

    fn start_connection(&mut self, token: String, ctx: egui::Context) {
        self.logging_in = true;
        let state = self.state.clone();
        let plugin_api = self.plugin_api.clone();
        let tx = self.event_tx.clone().unwrap();

        self.rt.spawn(async move {
            // load plugins
            {
                let mut pa = plugin_api.lock().unwrap();
                let loader = PluginLoader::new();
                loader.load_all(&mut pa).ok();
            }

            let api = match ApiClient::new(token.clone()) {
                Ok(a) => Arc::new(a),
                Err(e) => {
                    tx.send(UiEvent::LoginFailed(e.to_string())).await.ok();
                    return;
                }
            };

            // verify token by fetching current user
            let me = match api.get_me().await {
                Ok(u) => u,
                Err(e) => {
                    tx.send(UiEvent::LoginFailed(format!("invalid token: {}", e))).await.ok();
                    return;
                }
            };

            info!("logged in as {}", me.display_name());
            state.lock().unwrap().current_user = Some(me);
            state.lock().unwrap().token = token.clone();

            // save token to OS keyring
            session::save_token(&token).ok();

            // fetch guilds
            if let Ok(guilds) = api.get_guilds().await {
                state.lock().unwrap().guilds = guilds;
                tx.send(UiEvent::GuildsLoaded).await.ok();
            }

            tx.send(UiEvent::LoggedIn).await.ok();
            ctx.request_repaint();

            // start gateway
            let gateway = GatewayClient::new(token);
            if let Ok(mut rx) = gateway.connect().await {
                let state2 = state.clone();
                let plugin_api2 = plugin_api.clone();
                let tx2 = tx.clone();
                let ctx2 = ctx.clone();

                tokio::spawn(async move {
                    while let Some(event) = rx.recv().await {
                        match event {
                            GatewayEvent::MessageCreate(msg) => {
                                let channel_id = msg.channel_id.clone();
                                let mut ctx_msg = crate::plugins::api::MessageContext {
                                    author: msg.author.username.clone(),
                                    content: msg.content.clone(),
                                    channel_id: channel_id.clone(),
                                    cancelled: false,
                                };
                                let show = plugin_api2.lock().unwrap().process_message(&mut ctx_msg);
                                if show {
                                    state2.lock().unwrap().push_message(channel_id, msg);
                                    tx2.send(UiEvent::NewMessage).await.ok();
                                    ctx2.request_repaint();
                                }
                            }
                            GatewayEvent::MessageDelete { id, channel_id } => {
                                let mut s = state2.lock().unwrap();
                                if let Some(msgs) = s.messages.get_mut(&channel_id) {
                                    msgs.retain(|m| m.id != id);
                                }
                                ctx2.request_repaint();
                            }
                            _ => {}
                        }
                    }
                });
            }

            // check for updates in background
            if let Some(info) = updater::check_for_update().await {
                tx.send(UiEvent::UpdateAvailable {
                    version: info.new_version,
                    url: info.url,
                }).await.ok();
                ctx.request_repaint();
            }
        });
    }

    fn process_events(&mut self) {
        let Some(rx) = self.event_rx.as_mut() else { return };

        while let Ok(event) = rx.try_recv() {
            match event {
                UiEvent::LoggedIn => {
                    self.screen = Screen::Main;
                    self.logging_in = false;
                    self.login_error = None;
                }
                UiEvent::LoginFailed(e) => {
                    self.login_error = Some(e);
                    self.logging_in = false;
                }
                UiEvent::NewMessage => {
                    self.scroll_to_bottom = true;
                }
                UiEvent::UpdateAvailable { version, url } => {
                    self.update_version = Some(version);
                    self.update_url = Some(url);
                }
                _ => {}
            }
        }
    }

    fn draw_login(&mut self, ctx: &egui::Context) {
        CentralPanel::default()
            .frame(Frame::none().fill(DiscordTheme::BG_MID))
            .show(ctx, |ui| {
                ui.vertical_centered(|ui| {
                    ui.add_space(80.0);

                    ui.label(RichText::new("Welcome back!")
                        .size(28.0)
                        .strong()
                        .color(DiscordTheme::TEXT_PRIMARY));

                    ui.add_space(4.0);

                    ui.label(RichText::new("We're so excited to see you again!")
                        .size(14.0)
                        .color(DiscordTheme::TEXT_MUTED));

                    ui.add_space(24.0);

                    // form box
                    let frame = Frame::none()
                        .fill(DiscordTheme::BG_DARK)
                        .rounding(8.0)
                        .inner_margin(32.0);

                    frame.show(ui, |ui| {
                        ui.set_width(400.0);

                        ui.label(RichText::new("TOKEN OR EMAIL")
                            .size(11.0)
                            .strong()
                            .color(DiscordTheme::TEXT_MUTED));
                        ui.add_space(4.0);

                        let token_field = TextEdit::singleline(&mut self.token_input)
                            .desired_width(f32::INFINITY)
                            .font(FontId::proportional(15.0))
                            .margin(vec2(12.0, 8.0));
                        ui.add(token_field);

                        ui.add_space(16.0);

                        // show error if any
                        if let Some(err) = &self.login_error {
                            ui.label(RichText::new(err)
                                .size(13.0)
                                .color(DiscordTheme::RED));
                            ui.add_space(8.0);
                        }

                        // login button
                        let btn_text = if self.logging_in { "Logging in..." } else { "Log In" };
                        let btn = Button::new(RichText::new(btn_text)
                            .size(15.0)
                            .color(DiscordTheme::TEXT_PRIMARY))
                            .fill(DiscordTheme::BLURPLE)
                            .min_size(vec2(400.0, 44.0))
                            .rounding(4.0);

                        if ui.add_enabled(!self.logging_in && !self.token_input.is_empty(), btn).clicked() {
                            let token = self.token_input.trim().to_string();
                            self.start_connection(token, ctx.clone());
                        }
                    });
                });
            });
    }

    fn draw_main(&mut self, ctx: &egui::Context) {
        // ── server bar (left, 64px) - Serein RAIL_WIDTH ─────────────────
        SidePanel::left("server_bar")
            .exact_width(widgets::RAIL_WIDTH)
            .resizable(false)
            .frame(Frame::none().fill(DiscordTheme::BG_DARKEST))
            .show(ctx, |ui| {
                ui.add_space(12.0);
                ScrollArea::vertical().show(ui, |ui| {
                    // home / DMs button
                    if widgets::server_button(ui, "⌂", false, false).clicked() {
                        // TODO: show DMs
                    }

                    ui.add_space(4.0);

                    // divider
                    ui.horizontal(|ui| {
                        ui.add_space(20.0);
                        let (rect, _) = ui.allocate_exact_size(vec2(32.0, 2.0), Sense::hover());
                        ui.painter().rect_filled(rect, egui::CornerRadius::same(1), Color32::from_rgb(0x3f, 0x41, 0x47));
                    });

                    ui.add_space(4.0);

                    let guilds: Vec<_> = self.state.lock().unwrap()
                        .guilds.iter()
                        .map(|g| (g.id.clone(), g.name.chars().next().unwrap_or('?').to_string()))
                        .collect();

                    let current_guild = self.state.lock().unwrap().current_guild_id.clone();

                    for (id, letter) in guilds {
                        let selected = current_guild.as_deref() == Some(&id);
                        if widgets::server_button(ui, &letter, selected, false).clicked() {
                            self.on_server_click(id, ctx);
                        }
                    }
                });
            });

        // ── channel sidebar (240px) ─────────────────────────────────────
        SidePanel::left("channel_sidebar")
            .exact_width(240.0)
            .resizable(false)
            .frame(Frame::none().fill(DiscordTheme::BG_DARK))
            .show(ctx, |ui| {
                // guild name header
                let guild_name = {
                    let s = self.state.lock().unwrap();
                    s.current_guild_id.as_ref()
                        .and_then(|id| s.guilds.iter().find(|g| &g.id == id))
                        .map(|g| g.name.clone())
                        .unwrap_or_else(|| "Direct Messages".to_string())
                };

                Frame::none()
                    .fill(DiscordTheme::BG_DARK)
                    .inner_margin(Margin { left: 16, right: 12, top: 12, bottom: 12 })
                    .show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        ui.label(RichText::new(&guild_name)
                            .size(15.0)
                            .strong()
                            .color(DiscordTheme::TEXT_PRIMARY));
                    });

                ui.separator();

                // channels list
                let channels: Vec<_> = self.state.lock().unwrap()
                    .channels.iter()
                    .filter(|c| c.is_text())
                    .map(|c| (c.id.clone(), c.display_name()))
                    .collect();

                let current_ch = self.state.lock().unwrap().current_channel_id.clone();

                ScrollArea::vertical()
                    .id_salt("channels")
                    .max_height(ui.available_height() - 60.0)
                    .show(ui, |ui| {
                        ui.add_space(8.0);
                        for (id, name) in channels {
                            let selected = current_ch.as_deref() == Some(&id);
                            if widgets::channel_row(ui, &name, selected, false).clicked() {
                                self.on_channel_click(id, ctx);
                            }
                        }
                    });

                // user panel at bottom
                let (username, user_letter) = {
                    let s = self.state.lock().unwrap();
                    s.current_user.as_ref()
                        .map(|u| {
                            let name = u.display_name();
                            let letter = name.chars().next().unwrap_or('?').to_string();
                            (name, letter)
                        })
                        .unwrap_or_else(|| ("...".to_string(), "?".to_string()))
                };

                ui.with_layout(Layout::bottom_up(Align::LEFT), |ui| {
                    Frame::none()
                        .fill(Color32::from_rgb(0x23, 0x24, 0x28))
                        .inner_margin(8.0)
                        .show(ui, |ui| {
                            ui.set_min_width(ui.available_width());
                            ui.horizontal(|ui| {
                                widgets::avatar(ui, &user_letter, 32.0,
                                    widgets::avatar_color_pub(&user_letter));

                                ui.add_space(8.0);

                                ui.vertical(|ui| {
                                    ui.label(RichText::new(&username)
                                        .size(13.0)
                                        .strong()
                                        .color(DiscordTheme::TEXT_PRIMARY));
                                    ui.label(RichText::new("Online")
                                        .size(11.0)
                                        .color(DiscordTheme::GREEN));
                                });

                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if ui.small_button("⚙").clicked() {
                                        // TODO: settings
                                    }
                                    if ui.small_button("⬡").clicked() {
                                        // TODO: plugins
                                    }
                                });
                            });
                        });
                });
            });

        // ── main chat area ──────────────────────────────────────────────
        CentralPanel::default()
            .frame(Frame::none().fill(DiscordTheme::BG_MID))
            .show(ctx, |ui| {
                // channel header
                let ch_name = {
                    let s = self.state.lock().unwrap();
                    s.current_channel_id.as_ref()
                        .and_then(|id| s.channels.iter().find(|c| &c.id == id))
                        .map(|c| c.display_name())
                        .unwrap_or_default()
                };

                Frame::none()
                    .fill(DiscordTheme::BG_MID)
                    .inner_margin(Margin { left: 16, right: 16, top: 12, bottom: 12 })
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("#")
                                .size(22.0)
                                .strong()
                                .color(DiscordTheme::TEXT_DARK));
                            ui.label(RichText::new(if ch_name.is_empty() { "Select a channel" } else { &ch_name })
                                .size(15.0)
                                .strong()
                                .color(DiscordTheme::TEXT_PRIMARY));
                        });
                    });

                ui.separator();

                // update banner
                if let Some(ver) = &self.update_version.clone() {
                    Frame::none()
                        .fill(DiscordTheme::BLURPLE)
                        .inner_margin(8.0)
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(format!("⬆ Update available: {}", ver))
                                    .size(13.0)
                                    .strong()
                                    .color(Color32::WHITE));
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if ui.button("Download").clicked() {
                                        if let Some(url) = &self.update_url {
                                            open::that(url).ok();
                                        }
                                    }
                                });
                            });
                        });
                }

                // messages
                let messages: Vec<Message> = {
                    let s = self.state.lock().unwrap();
                    s.current_channel_id.as_ref()
                        .and_then(|id| s.messages.get(id))
                        .cloned()
                        .unwrap_or_default()
                };

                let my_id = self.state.lock().unwrap()
                    .current_user.as_ref()
                    .map(|u| u.id.clone())
                    .unwrap_or_default();

                let scroll_area = ScrollArea::vertical()
                    .id_salt("messages")
                    .auto_shrink([false, false])
                    .stick_to_bottom(true);

                scroll_area.show(ui, |ui| {
                    if messages.is_empty() && !ch_name.is_empty() {
                        ui.add_space(40.0);
                        ui.vertical_centered(|ui| {
                            ui.label(RichText::new(format!("# {}", ch_name))
                                .size(28.0)
                                .strong()
                                .color(DiscordTheme::TEXT_PRIMARY));
                            ui.label(RichText::new("This is the start of the channel.")
                                .size(15.0)
                                .color(DiscordTheme::TEXT_MUTED));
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
                });

                // input box at the bottom
                ui.with_layout(Layout::bottom_up(Align::LEFT), |ui| {
                    Frame::none()
                        .fill(DiscordTheme::BG_MID)
                        .inner_margin(Margin { left: 16, right: 16, top: 8, bottom: 12 })
                        .show(ui, |ui| {
                            let placeholder = if ch_name.is_empty() {
                                "Message...".to_string()
                            } else {
                                format!("Message #{}", ch_name)
                            };

                            let input = TextEdit::singleline(&mut self.input_text)
                                .hint_text(placeholder)
                                .desired_width(f32::INFINITY)
                                .font(FontId::proportional(15.0))
                                .margin(vec2(16.0, 10.0))
                                .background_color(DiscordTheme::BG_INPUT);

                            let resp = ui.add(input);

                            if resp.lost_focus() && ctx.input(|i| i.key_pressed(Key::Enter)) {
                                self.send_message(ctx);
                            }
                        });
                });
            });
    }

    fn on_server_click(&mut self, guild_id: String, ctx: &egui::Context) {
        let api_token = self.state.lock().unwrap().token.clone();
        let state = self.state.clone();
        let ctx = ctx.clone();

        self.rt.spawn(async move {
            if let Ok(api) = ApiClient::new(api_token) {
                if let Ok(channels) = api.get_channels(&guild_id).await {
                    let mut s = state.lock().unwrap();
                    s.channels = channels;
                    s.current_guild_id = Some(guild_id);
                    s.current_channel_id = None;
                }
                ctx.request_repaint();
            }
        });
    }

    fn on_channel_click(&mut self, channel_id: String, ctx: &egui::Context) {
        let api_token = self.state.lock().unwrap().token.clone();
        let state = self.state.clone();
        let ctx = ctx.clone();
        let tx = self.event_tx.clone().unwrap();

        self.rt.spawn(async move {
            if let Ok(api) = ApiClient::new(api_token) {
                if let Ok(messages) = api.get_messages(&channel_id, 50).await {
                    let mut s = state.lock().unwrap();
                    s.current_channel_id = Some(channel_id.clone());
                    for msg in messages {
                        s.push_message(channel_id.clone(), msg);
                    }
                }
                tx.send(UiEvent::MessagesLoaded).await.ok();
                ctx.request_repaint();
            }
        });
    }

    fn send_message(&mut self, ctx: &egui::Context) {
        let content = self.input_text.trim().to_string();
        if content.is_empty() { return; }
        self.input_text.clear();

        let channel_id = match self.state.lock().unwrap().current_channel_id.clone() {
            Some(id) => id,
            None => return,
        };

        let api_token = self.state.lock().unwrap().token.clone();
        let mut content_mut = content.clone();
        self.plugin_api.lock().unwrap().process_send(&mut content_mut);
        let ctx = ctx.clone();

        self.rt.spawn(async move {
            if let Ok(api) = ApiClient::new(api_token) {
                if let Err(e) = api.send_message(&channel_id, &content_mut).await {
                    log::error!("send failed: {}", e);
                }
                ctx.request_repaint();
            }
        });
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.process_events();

        match self.screen {
            Screen::Login => self.draw_login(ctx),
            Screen::Main => self.draw_main(ctx),
        }
    }
}

pub fn run() -> Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Kordite")
            .with_inner_size([1000.0, 650.0])
            .with_min_inner_size([700.0, 450.0]),
        ..Default::default()
    };

    eframe::run_native(
        "Kordite",
        options,
        Box::new(|cc| Ok(Box::new(App::new(cc)))),
    ).map_err(|e| anyhow::anyhow!("eframe error: {}", e))
}
