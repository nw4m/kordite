use serde::{Deserialize, Serialize};
use serde_json::Value;
use super::User;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Message {
    pub id: String,
    pub channel_id: String,
    pub author: User,
    #[serde(default)]
    pub content: String,
    pub timestamp: String,
    pub edited_timestamp: Option<String>,
    #[serde(default)]
    pub attachments: Vec<Attachment>,
    #[serde(default)]
    pub mentions: Vec<User>,
    pub mention_everyone: Option<bool>,
    #[serde(rename = "type")]
    pub message_type: Option<u8>,
    // embeds (bot rich embeds)
    #[serde(default)]
    pub embeds: Vec<Value>,
    // reactions
    #[serde(default)]
    pub reactions: Vec<Reaction>,
    // components (buttons, selects - v1 and v2)
    #[serde(default)]
    pub components: Vec<Value>,
    // referenced message (reply)
    pub referenced_message: Option<Box<Message>>,
    // sticker items
    #[serde(default)]
    pub sticker_items: Vec<Value>,
    // guild member info (for nickname/role color)
    pub member: Option<Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Reaction {
    pub count: u32,
    pub me: bool,
    pub emoji: ReactionEmoji,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReactionEmoji {
    pub id: Option<String>,
    pub name: Option<String>,
    pub animated: Option<bool>,
}

impl ReactionEmoji {
    /// Returns the string to use in API calls
    pub fn api_string(&self) -> String {
        match &self.id {
            Some(id) => format!("{}:{}", self.name.as_deref().unwrap_or(""), id),
            None => self.name.clone().unwrap_or_default(),
        }
    }

    /// Returns display string for the UI
    pub fn display(&self) -> String {
        match &self.id {
            Some(id) => {
                let ext = if self.animated.unwrap_or(false) { "gif" } else { "png" };
                format!("<img class='reaction-emoji' src='https://cdn.discordapp.com/emojis/{id}.{ext}?size=16'>")
            }
            None => self.name.clone().unwrap_or_default(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Attachment {
    pub id: String,
    pub filename: String,
    pub size: u64,
    pub url: String,
    pub proxy_url: Option<String>,
    pub content_type: Option<String>,
    pub width: Option<u32>,
    pub height: Option<u32>,
}

impl Message {
    pub fn mentions_user(&self, user_id: &str) -> bool {
        self.mention_everyone.unwrap_or(false)
            || self.mentions.iter().any(|u| u.id == user_id)
    }

    pub fn formatted_time(&self) -> String {
        self.timestamp
            .split('T').nth(1)
            .and_then(|t| t.split('.').next())
            .unwrap_or("??:??")
            .to_string()
    }
}

impl Attachment {
    pub fn is_image(&self) -> bool {
        match &self.content_type {
            Some(ct) => ct.starts_with("image/"),
            None => {
                let name = self.filename.to_lowercase();
                name.ends_with(".png") || name.ends_with(".jpg")
                    || name.ends_with(".jpeg") || name.ends_with(".gif")
                    || name.ends_with(".webp")
            }
        }
    }
}
