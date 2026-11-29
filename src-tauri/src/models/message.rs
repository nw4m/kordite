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
    pub proxy_url: Option<String>,
    pub content_type: Option<String>,
    pub width: Option<u32>,
    pub height: Option<u32>,
}

impl Message {
    // check if a user is mentioned in this message
    pub fn mentions_user(&self, user_id: &str) -> bool {
        self.mention_everyone.unwrap_or(false)
            || self.mentions.iter().any(|u| u.id == user_id)
    }

    // format the timestamp to something readable
    pub fn formatted_time(&self) -> String {
        self.timestamp
            .split('T')
            .nth(1)
            .and_then(|t| t.split('.').next())
            .unwrap_or("??:??")
            .to_string()
    }

    // image attachments only - skip files, videos, etc
    pub fn image_attachments(&self) -> Vec<&Attachment> {
        self.attachments.iter().filter(|a| a.is_image()).collect()
    }

    pub fn has_images(&self) -> bool {
        self.attachments.iter().any(|a| a.is_image())
    }
}

impl Attachment {
    pub fn is_image(&self) -> bool {
        match &self.content_type {
            Some(ct) => ct.starts_with("image/"),
            // fallback: check extension
            None => {
                let name = self.filename.to_lowercase();
                name.ends_with(".png")
                    || name.ends_with(".jpg")
                    || name.ends_with(".jpeg")
                    || name.ends_with(".gif")
                    || name.ends_with(".webp")
            }
        }
    }

    // discord gives us a proxy_url for resized versions, prefer that
    pub fn display_url(&self) -> &str {
        &self.url
    }
}