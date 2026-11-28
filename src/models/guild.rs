use serde::{Deserialize, Serialize};
use super::Channel;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Guild {
    pub id: String,
    pub name: String,
    pub icon: Option<String>,
    pub channels: Option<Vec<Channel>>,
    pub owner_id: Option<String>,
}

impl Guild {
    pub fn icon_url(&self) -> Option<String> {
        self.icon.as_ref().map(|hash| {
            format!(
                "https://cdn.discordapp.com/icons/{}/{}.png?size=64",
                self.id, hash
            )
        })
    }

    // text channels sorted by position
    pub fn text_channels(&self) -> Vec<&Channel> {
        let mut channels: Vec<&Channel> = self
            .channels
            .as_ref()
            .map(|c| c.iter().filter(|ch| ch.is_text()).collect())
            .unwrap_or_default();

        channels.sort_by_key(|c| c.position.unwrap_or(0));
        channels
    }
}
