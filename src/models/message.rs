use serde::{Deserialize, Serialize};
use super::User;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Message {
    pub id: String,
    pub channel_id: String,
    pub author: User,
    pub content: String,
    pub timestamp: String,
    pub edited_timestamp: Option<String>,
    pub attachments: Vec<Attachment>,
    pub mentions: Vec<User>,
    pub mention_everyone: Option<bool>,
    #[serde(rename = "type")]
    pub message_type: Option<u8>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Attachment {
    pub id: String,
    pub filename: String,
    pub size: u64,
    pub url: String,
    pub content_type: Option<String>,
}

impl Message {
    // check if a user is mentioned in this message
    pub fn mentions_user(&self, user_id: &str) -> bool {
        self.mention_everyone.unwrap_or(false)
            || self.mentions.iter().any(|u| u.id == user_id)
    }

    // format the timestamp to something readable
    pub fn formatted_time(&self) -> String {
        // just take the time part from ISO 8601, good enough
        // format: 2024-01-15T14:30:00.000000+00:00
        self.timestamp
            .split('T')
            .nth(1)
            .and_then(|t| t.split('.').next())
            .unwrap_or("??:??")
            .to_string()
    }
}
