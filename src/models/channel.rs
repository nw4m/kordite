use serde::{Deserialize, Serialize};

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
}

// discord channel types
pub enum ChannelType {
    GuildText = 0,
    Dm = 1,
    GuildVoice = 2,  // we show it but can't join
    GroupDm = 3,
    GuildCategory = 4,
    GuildNews = 5,
}

impl Channel {
    pub fn display_name(&self) -> String {
        self.name.clone().unwrap_or_else(|| "unknown".to_string())
    }

    pub fn is_text(&self) -> bool {
        matches!(self.channel_type, 0 | 1 | 3 | 5)
    }

    pub fn is_voice(&self) -> bool {
        self.channel_type == 2
    }
}
