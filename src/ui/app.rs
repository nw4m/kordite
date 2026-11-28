use std::sync::{Arc, Mutex};
use anyhow::Result;
use log::info;
use slint::{ModelRc, VecModel, SharedString};

use crate::api::ApiClient;
use crate::gateway::GatewayClient;
use crate::plugins::{PluginApi, PluginLoader};
use super::image_cache::create_cache;
use super::state::AppState;

slint::include_modules!();

// first char of a string as a SharedString, uppercase
// used for avatar letters everywhere
fn first_letter(s: &str) -> SharedString {
    s.chars()
        .next()
        .map(|c| SharedString::from(c.to_uppercase().to_string().as_str()))
        .unwrap_or(SharedString::from("?"))
}

pub struct App {
    state: Arc<Mutex<AppState>>,
    plugin_api: Arc<Mutex<PluginApi>>,
}

impl App {
    pub fn new() -> Self {
        Self {
            state: AppState::new(),
            plugin_api: Arc::new(Mutex::new(PluginApi::new())),
        }
    }

    pub fn run_login(&self) -> Result<Option<String>> {
        let login_win = LoginWindow::new()?;
        let token_result: Arc<Mutex<Option<String>>> = Arc::new(Mutex::new(None));
        let token_clone = token_result.clone();
        let win_weak = login_win.as_weak();

        login_win.on_login(move |token_or_email, _password| {
            let token = token_or_email.to_string();
            *token_clone.lock().unwrap() = Some(token);
            if let Some(win) = win_weak.upgrade() {
                win.hide().ok();
            }
        });

        login_win.run()?;
        let result = token_result.lock().unwrap().clone();
        Ok(result)
    }

    pub async fn run_main(&self, token: String) -> Result<()> {
        self.state.lock().unwrap().token = token.clone();

        let mut plugin_api = self.plugin_api.lock().unwrap();
        let loader = PluginLoader::new();
        loader.load_all(&mut plugin_api)?;
        drop(plugin_api);

        let api = Arc::new(ApiClient::new(token.clone())?);

        let http = reqwest::Client::builder().user_agent("Mozilla/5.0").build()?;
        let _img_cache = create_cache(http);

        let me = api.get_me().await?;
        info!("logged in as {}", me.display_name());
        self.state.lock().unwrap().current_user = Some(me.clone());

        let guilds = api.get_guilds().await?;
        self.state.lock().unwrap().guilds = guilds.clone();

        let gateway = GatewayClient::new(token.clone());
        let mut event_rx = gateway.connect().await?;

        let state_clone = self.state.clone();
        let plugin_api_clone = self.plugin_api.clone();
        tokio::spawn(async move {
            while let Some(event) = event_rx.recv().await {
                use crate::gateway::GatewayEvent;
                match event {
                    GatewayEvent::MessageCreate(msg) => {
                        let channel_id = msg.channel_id.clone();
                        let mut ctx = crate::plugins::api::MessageContext {
                            author: msg.author.username.clone(),
                            content: msg.content.clone(),
                            channel_id: channel_id.clone(),
                            cancelled: false,
                        };
                        let show = plugin_api_clone.lock().unwrap().process_message(&mut ctx);
                        if show {
                            state_clone.lock().unwrap().push_message(channel_id, msg);
                        }
                    }
                    GatewayEvent::MessageDelete { id, channel_id } => {
                        let mut state = state_clone.lock().unwrap();
                        if let Some(msgs) = state.messages.get_mut(&channel_id) {
                            msgs.retain(|m| m.id != id);
                        }
                    }
                    _ => {}
                }
            }
        });

        let main_win = MainWindow::new()?;

        // server list
        let server_items: Vec<ServerData> = guilds.iter().map(|g| ServerData {
            id: SharedString::from(g.id.as_str()),
            name: SharedString::from(g.name.as_str()),
            icon_letter: first_letter(&g.name),
            has_notification: false,
        }).collect();
        main_win.set_servers(ModelRc::new(VecModel::from(server_items)));

        // current user info
        let display = me.display_name();
        main_win.set_username(SharedString::from(display.as_str()));
        main_win.set_user_letter(first_letter(&display));
        main_win.set_status_text(SharedString::from("connecting..."));
        main_win.set_connected(false);

        // server click
        let api_clone = api.clone();
        let state_clone = self.state.clone();
        let win_weak = main_win.as_weak();

        main_win.on_server_selected(move |guild_id| {
            let guild_id = guild_id.to_string();
            let api = api_clone.clone();
            let state = state_clone.clone();
            let win = win_weak.clone();

            tokio::spawn(async move {
                // find guild name for the header
                let guild_name = state.lock().unwrap()
                    .guilds.iter()
                    .find(|g| g.id == guild_id)
                    .map(|g| g.name.clone())
                    .unwrap_or_default();

                if let Ok(channels) = api.get_channels(&guild_id).await {
                    let channel_items: Vec<ChannelData> = channels.iter()
                        .filter(|c| c.is_text())
                        .map(|c| ChannelData {
                            id: SharedString::from(c.id.as_str()),
                            name: SharedString::from(c.display_name().as_str()),
                            has_unread: false,
                            is_category: false,
                        }).collect();

                    state.lock().unwrap().channels = channels;
                    state.lock().unwrap().current_guild_id = Some(guild_id);

                    win.upgrade_in_event_loop(move |win| {
                        win.set_channels(ModelRc::new(VecModel::from(channel_items)));
                        win.set_current_guild_name(SharedString::from(guild_name.as_str()));
                        // clear messages when switching servers
                        win.set_messages(ModelRc::new(VecModel::from(vec![])));
                        win.set_current_channel_name(SharedString::from(""));
                    }).ok();
                }
            });
        });

        // channel click
        let api_clone = api.clone();
        let state_clone = self.state.clone();
        let win_weak = main_win.as_weak();

        main_win.on_channel_selected(move |channel_id| {
            let channel_id = channel_id.to_string();
            let api = api_clone.clone();
            let state = state_clone.clone();
            let win = win_weak.clone();

            tokio::spawn(async move {
                if let Ok(messages) = api.get_messages(&channel_id, 50).await {
                    let ch_name = state.lock().unwrap()
                        .channels.iter()
                        .find(|c| c.id == channel_id)
                        .map(|c| c.display_name())
                        .unwrap_or_default();

                    let my_id = state.lock().unwrap()
                        .current_user.as_ref()
                        .map(|u| u.id.clone())
                        .unwrap_or_default();

                    let msg_items: Vec<MessageData> = messages.iter().map(|m| {
                        let img_url = m.image_attachments()
                            .first()
                            .map(|a| a.display_url().to_string())
                            .unwrap_or_default();

                        MessageData {
                            id: SharedString::from(m.id.as_str()),
                            author: SharedString::from(m.author.display_name().as_str()),
                            author_letter: first_letter(&m.author.username),
                            content: SharedString::from(m.content.as_str()),
                            timestamp: SharedString::from(m.formatted_time().as_str()),
                            is_mention: m.mentions_user(&my_id),
                            image_url: SharedString::from(img_url.as_str()),
                            image_width: 0,
                            image_height: 0,
                        }
                    }).collect();

                    let mut s = state.lock().unwrap();
                    s.current_channel_id = Some(channel_id.clone());
                    for msg in messages {
                        s.push_message(channel_id.clone(), msg);
                    }
                    drop(s);

                    win.upgrade_in_event_loop(move |win| {
                        win.set_messages(ModelRc::new(VecModel::from(msg_items)));
                        win.set_current_channel_name(SharedString::from(ch_name.as_str()));
                        win.set_connected(true);
                        win.set_status_text(SharedString::from("connected"));
                    }).ok();
                }
            });
        });

        // send message
        let api_clone = api.clone();
        let state_clone = self.state.clone();
        let plugin_api_clone = self.plugin_api.clone();

        main_win.on_send_message(move |content| {
            let mut content = content.to_string();
            plugin_api_clone.lock().unwrap().process_send(&mut content);
            if content.is_empty() { return; }

            let channel_id = state_clone.lock().unwrap().current_channel_id.clone();
            if let Some(ch_id) = channel_id {
                let api = api_clone.clone();
                tokio::spawn(async move {
                    if let Err(e) = api.send_message(&ch_id, &content).await {
                        log::error!("send failed: {}", e);
                    }
                });
            }
        });

        main_win.on_load_plugins(|| {
            info!("plugin manager - coming soon");
        });

        // wire up the update banner callback - opens browser to release page
        let update_url_cell: Arc<Mutex<String>> = Arc::new(Mutex::new(String::new()));
        let update_url_for_cb = update_url_cell.clone();
        main_win.on_open_update_url(move || {
            let url = update_url_for_cb.lock().unwrap().clone();
            if !url.is_empty() {
                // open in default browser, works on all platforms
                #[cfg(target_os = "windows")]
                let _ = std::process::Command::new("cmd").args(["/c", "start", &url]).spawn();
                #[cfg(target_os = "macos")]
                let _ = std::process::Command::new("open").arg(&url).spawn();
                #[cfg(not(any(target_os = "windows", target_os = "macos")))]
                let _ = std::process::Command::new("xdg-open").arg(&url).spawn();
            }
        });

        // check for updates in background, show banner if newer version found
        let win_weak = main_win.as_weak();
        tokio::spawn(async move {
            if let Some(info) = crate::updater::check_for_update().await {
                *update_url_cell.lock().unwrap() = info.url.clone();
                win_weak.upgrade_in_event_loop(move |win| {
                    win.set_update_version(SharedString::from(info.new_version.as_str()));
                    win.set_update_url(SharedString::from(info.url.as_str()));
                }).ok();
            }
        });

        main_win.run()?;
        Ok(())
    }
}

impl Default for App {
    fn default() -> Self { Self::new() }
}
