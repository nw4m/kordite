use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use crate::models::{Channel, Guild, Message, User};

#[derive(Default)]
pub struct AppState {
    pub current_user: Option<User>,
    pub guilds: Vec<Guild>,
    pub current_guild_id: Option<String>,
    pub current_channel_id: Option<String>,
    pub channels: Vec<Channel>,
    pub messages: HashMap<String, Vec<Message>>,
    pub token: String,
}

impl AppState {
    pub fn new() -> Arc<Mutex<Self>> {
        Arc::new(Mutex::new(Self::default()))
    }

    pub fn push_message(&mut self, channel_id: String, msg: Message) {
        let msgs = self.messages.entry(channel_id).or_default();
        msgs.push(msg);
        if msgs.len() > 100 {
            msgs.drain(0..msgs.len() - 100);
        }
    }
}
