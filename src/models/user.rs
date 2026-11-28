use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct User {
    pub id: String,
    pub username: String,
    pub discriminator: Option<String>,  // some accounts still have #0000
    pub avatar: Option<String>,
    pub bot: Option<bool>,
}

impl User {
    // display name with discriminator if it exists
    pub fn display_name(&self) -> String {
        match &self.discriminator {
            Some(d) if d != "0" => format!("{}#{}", self.username, d),
            _ => self.username.clone(),
        }
    }

    // avatar url, falls back to default if no avatar
    pub fn avatar_url(&self) -> String {
        match &self.avatar {
            Some(hash) => format!(
                "https://cdn.discordapp.com/avatars/{}/{}.png?size=32",
                self.id, hash
            ),
            None => {
                // discord's default avatars based on id
                let index = self.id.parse::<u64>().unwrap_or(0) % 5;
                format!("https://cdn.discordapp.com/embed/avatars/{}.png", index)
            }
        }
    }
}
