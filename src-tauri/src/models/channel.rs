use serde::{Deserialize, Serialize};
use super::User;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Channel {
    pub id: String,
    pub name: Option<String>,
    #[serde(rename = "type")]
    pub channel_type: u8,
    pub guild_id: Option<String>,
    pub position: Option<i32>,
    pub topic: Option<String>,
    pub last_message_id: Option<String>,
    // DM/GroupDM: list of the other participants
    #[serde(default)]
    pub recipients: Vec<User>,
    // GroupDM icon hash
    pub icon: Option<String>,
}

impl Channel {
    pub fn display_name(&self) -> String {
        // named channel
        if let Some(n) = &self.name {
            if !n.is_empty() { return n.clone(); }
        }
        // DM: use the other person's name
        match self.channel_type {
            1 => self.recipients.first()
                    .map(|u| u.display_name())
                    .unwrap_or_else(|| "Direct Message".into()),
            3 => {
                // group DM
                if self.recipients.is_empty() {
                    "Group DM".into()
                } else {
                    self.recipients.iter()
                        .map(|u| u.username.as_str())
                        .collect::<Vec<_>>()
                        .join(", ")
                }
            }
            _ => "unknown".into(),
        }
    }

    pub fn is_text(&self) -> bool {
        matches!(self.channel_type, 0 | 1 | 3 | 5)
    }

    pub fn is_dm(&self) -> bool {
        matches!(self.channel_type, 1 | 3)
    }

    pub fn is_voice(&self) -> bool {
        self.channel_type == 2
    }

    /// For DM channels, returns the avatar URL of the other person
    pub fn dm_avatar_url(&self) -> Option<String> {
        if self.channel_type == 1 {
            return self.recipients.first().map(|u| u.avatar_url());
        }
        // group DM icon
        if self.channel_type == 3 {
            if let Some(hash) = &self.icon {
                return Some(format!(
                    "https://cdn.discordapp.com/channel-icons/{}/{}.png?size=32",
                    self.id, hash
                ));
            }
        }
        None
    }
}
