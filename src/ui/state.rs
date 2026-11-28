use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use crate::models::{Channel, Guild, Message, User};

// everything the UI needs to know about the current state
// wrapped in Arc<Mutex> so we can share it between the async tasks and the UI thread
#[derive(Default)]
pub struct AppState {
    pub current_user: Option<User>,
    pub guilds: Vec<Guild>,
    pub current_guild_id: Option<String>,
    pub current_channel_id: Option<String>,
    pub channels: Vec<Channel>,
    // messages per channel, we keep last 100 per channel
    pub messages: HashMap<String, Vec<Message>>,
    pub token: String,
}

impl AppState {
    pub fn new() -> Arc<Mutex<Self>> {
        Arc::new(Mutex::new(Self::default()))
    }

    // current channel's messages, empty vec if none selected
    pub fn current_messages(&self) -> Vec<Message> {
        self.current_channel_id
            .as_ref()
            .and_then(|id| self.messages.get(id))
            .cloned()
            .unwrap_or_default()
    }

    // add a message, keeps only the last 100 to save memory
    pub fn push_message(&mut self, channel_id: String, msg: Message) {
        let msgs = self.messages.entry(channel_id).or_default();
        msgs.push(msg);
        // drop old messages, 100 is plenty for old hardware
        if msgs.len() > 100 {
            msgs.drain(0..msgs.len() - 100);
        }
    }
}
