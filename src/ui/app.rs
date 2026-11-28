use std::sync::{Arc, Mutex};
use anyhow::Result;
use log::info;
use slint::{ModelRc, VecModel, SharedString};

use crate::api::ApiClient;
use crate::gateway::GatewayClient;
use crate::plugins::{PluginApi, PluginLoader};
use super::image_cache::create_cache;
use super::state::AppState;

// slint generated code lives here
slint::include_modules!();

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

    // show the login window and wait for credentials
    pub fn run_login(&self) -> Result<Option<String>> {
        let login_win = LoginWindow::new()?;
        let token_result: Arc<Mutex<Option<String>>> = Arc::new(Mutex::new(None));
        let token_clone = token_result.clone();
        let win_weak = login_win.as_weak();

        login_win.on_login(move |token_or_email, password| {
            let token = if password.is_empty() {
                // assume it's a raw token
                token_or_email.to_string()
            } else {
                // email+pass, we'd need to do an auth request
                // for now just use whatever they put in the first field
                // TODO: implement email login via /auth/login
                token_or_email.to_string()
            };

            *token_clone.lock().unwrap() = Some(token);
            if let Some(win) = win_weak.upgrade() {
                win.hide().ok();
            }
        });

        login_win.run()?;

        let token = token_result.lock().unwrap().clone();
        Ok(token)
    }

    // main app loop after login
    pub async fn run_main(&self, token: String) -> Result<()> {
        // save token to state
        self.state.lock().unwrap().token = token.clone();

        // load plugins before connecting
        let mut plugin_api = self.plugin_api.lock().unwrap();
        let loader = PluginLoader::new();
        loader.load_all(&mut plugin_api)?;
        drop(plugin_api);

        // create API client
        let api = Arc::new(ApiClient::new(token.clone())?);

        // image cache - shared http client so we reuse connections
        let http = reqwest::Client::builder()
            .user_agent("Mozilla/5.0")
            .build()?;
        let _img_cache = create_cache(http);

        // fetch current user
        let me = api.get_me().await?;
        info!("logged in as {}", me.display_name());
        self.state.lock().unwrap().current_user = Some(me.clone());

        // fetch guilds
        let guilds = api.get_guilds().await?;
        self.state.lock().unwrap().guilds = guilds.clone();

        // start gateway
        let gateway = GatewayClient::new(token.clone());
        let mut event_rx = gateway.connect().await?;

        // spawn task to handle gateway events
        let state_clone = self.state.clone();
        let plugin_api_clone = self.plugin_api.clone();
        tokio::spawn(async move {
            while let Some(event) = event_rx.recv().await {
                use crate::gateway::GatewayEvent;
                match event {
                    GatewayEvent::MessageCreate(msg) => {
                        let channel_id = msg.channel_id.clone();
                        let content = msg.content.clone();
                        let author = msg.author.username.clone();

                        // run plugin hooks
                        let mut ctx = crate::plugins::api::MessageContext {
                            author: author.clone(),
                            content: content.clone(),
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

        // build and run the main window
        let main_win = MainWindow::new()?;

        // populate servers list
        let server_items: Vec<ServerData> = guilds.iter().map(|g| ServerData {
            id: SharedString::from(g.id.as_str()),
            name: SharedString::from(g.name.as_str()),
        }).collect();
        main_win.set_servers(ModelRc::new(VecModel::from(server_items)));

        main_win.set_username(SharedString::from(me.display_name().as_str()));
        main_win.set_status_text(SharedString::from("connected"));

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
                if let Ok(channels) = api.get_channels(&guild_id).await {
                    let text_channels: Vec<_> = channels.iter()
                        .filter(|c| c.is_text())
                        .collect();

                    let channel_items: Vec<ChannelData> = text_channels.iter().map(|c| ChannelData {
                        id: SharedString::from(c.id.as_str()),
                        name: SharedString::from(c.display_name().as_str()),
                        has_unread: false,
                    }).collect();

                    state.lock().unwrap().channels = channels;
                    state.lock().unwrap().current_guild_id = Some(guild_id);

                    win.upgrade_in_event_loop(move |win| {
                        win.set_channels(ModelRc::new(VecModel::from(channel_items)));
                    }).ok();
                }
            });
        });

        // channel click - loads messages and their images
        let api_clone = api.clone();
        let state_clone = self.state.clone();
        let img_cache_clone = _img_cache.clone();
        let win_weak = main_win.as_weak();

        main_win.on_channel_selected(move |channel_id| {
            let channel_id = channel_id.to_string();
            let api = api_clone.clone();
            let state = state_clone.clone();
            let img_cache = img_cache_clone.clone();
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

                    // build message items, downloading images as we go
                    let mut msg_items: Vec<MessageData> = Vec::new();

                    for msg in &messages {
                        // get first image attachment if any
                        let img_url = msg.image_attachments()
                            .first()
                            .map(|a| a.display_url().to_string())
                            .unwrap_or_default();

                        msg_items.push(MessageData {
                            id: SharedString::from(msg.id.as_str()),
                            author: SharedString::from(msg.author.display_name().as_str()),
                            content: SharedString::from(msg.content.as_str()),
                            timestamp: SharedString::from(msg.formatted_time().as_str()),
                            is_mention: msg.mentions_user(&my_id),
                            image_url: SharedString::from(img_url.as_str()),
                            image_width: 0,
                            image_height: 0,
                        });
                    }

                    // store messages
                    let mut s = state.lock().unwrap();
                    s.current_channel_id = Some(channel_id.clone());
                    for msg in messages {
                        s.push_message(channel_id.clone(), msg);
                    }
                    drop(s);

                    win.upgrade_in_event_loop(move |win| {
                        win.set_messages(ModelRc::new(VecModel::from(msg_items)));
                        win.set_current_channel_name(SharedString::from(ch_name.as_str()));
                    }).ok();

                    // download images in background and update UI when ready
                    // we do this after showing the messages so the UI isn't blocked
                    // TODO: update individual message images as they load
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

            if content.is_empty() {
                return;
            }

            let channel_id = state_clone.lock().unwrap()
                .current_channel_id.clone();

            if let Some(ch_id) = channel_id {
                let api = api_clone.clone();
                tokio::spawn(async move {
                    if let Err(e) = api.send_message(&ch_id, &content).await {
                        log::error!("failed to send message: {}", e);
                    }
                });
            }
        });

        main_win.on_load_plugins(|| {
            info!("plugin manager not yet implemented");
        });

        main_win.run()?;
        Ok(())
    }
}

impl Default for App {
    fn default() -> Self {
        Self::new()
    }
}
