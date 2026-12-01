use anyhow::{anyhow, Result};
use reqwest::{Client, StatusCode};
use serde_json::{json, Value};

use crate::models::{Channel, Guild, Message, User};

const BASE_URL: &str = "https://discord.com/api/v10";

pub struct ApiClient {
    token: String,
    http: Client,
}

impl ApiClient {
    pub fn new(token: String) -> Result<Self> {
        let http = Client::builder()
            .user_agent("Mozilla/5.0 (Windows NT 6.1; WOW64) AppleWebKit/537.36 (KHTML, like Gecko) discord/1.0.9013 Chrome/108.0.5359.215 Electron/22.3.26 Safari/537.36")
            .build()?;
        Ok(Self { token, http })
    }

    fn get(&self, path: &str) -> reqwest::RequestBuilder {
        self.http.get(format!("{}{}", BASE_URL, path))
            .header("Authorization", &self.token)
            .header("Content-Type", "application/json")
    }

    fn post(&self, path: &str) -> reqwest::RequestBuilder {
        self.http.post(format!("{}{}", BASE_URL, path))
            .header("Authorization", &self.token)
            .header("Content-Type", "application/json")
    }

    fn put(&self, path: &str) -> reqwest::RequestBuilder {
        self.http.put(format!("{}{}", BASE_URL, path))
            .header("Authorization", &self.token)
            .header("Content-Type", "application/json")
    }

    fn delete(&self, path: &str) -> reqwest::RequestBuilder {
        self.http.delete(format!("{}{}", BASE_URL, path))
            .header("Authorization", &self.token)
    }

    async fn handle_response(&self, res: reqwest::Response) -> Result<Value> {
        match res.status() {
            StatusCode::OK | StatusCode::CREATED => Ok(res.json().await?),
            StatusCode::NO_CONTENT => Ok(Value::Null),
            StatusCode::TOO_MANY_REQUESTS => {
                let body: Value = res.json().await.unwrap_or(Value::Null);
                let retry_after = body["retry_after"].as_f64().unwrap_or(1.0);
                Err(anyhow!("rate limited, retry after {}s", retry_after))
            }
            StatusCode::UNAUTHORIZED => Err(anyhow!("invalid token")),
            StatusCode::FORBIDDEN  => Err(anyhow!("no permission")),
            StatusCode::NOT_FOUND  => Err(anyhow!("not found")),
            other => {
                let body = res.text().await.unwrap_or_default();
                Err(anyhow!("api error {}: {}", other, body))
            }
        }
    }

    pub async fn get_me(&self) -> Result<User> {
        let res = self.get("/users/@me").send().await?;
        Ok(serde_json::from_value(self.handle_response(res).await?)?)
    }

    pub async fn get_guilds(&self) -> Result<Vec<Guild>> {
        let res = self.get("/users/@me/guilds").send().await?;
        Ok(serde_json::from_value(self.handle_response(res).await?)?)
    }

    pub async fn get_guild(&self, guild_id: &str) -> Result<Guild> {
        let res = self.get(&format!("/guilds/{}", guild_id)).send().await?;
        Ok(serde_json::from_value(self.handle_response(res).await?)?)
    }

    pub async fn get_channels(&self, guild_id: &str) -> Result<Vec<Channel>> {
        let res = self.get(&format!("/guilds/{}/channels", guild_id)).send().await?;
        Ok(serde_json::from_value(self.handle_response(res).await?)?)
    }

    pub async fn get_messages(&self, channel_id: &str, limit: u8) -> Result<Vec<Message>> {
        let res = self.get(&format!("/channels/{}/messages?limit={}", channel_id, limit)).send().await?;
        let mut messages: Vec<Message> = serde_json::from_value(self.handle_response(res).await?)?;
        messages.reverse();
        Ok(messages)
    }

    /// Send a plain text message
    pub async fn send_message(&self, channel_id: &str, content: &str) -> Result<Message> {
        let body = json!({ "content": content });
        let res = self.post(&format!("/channels/{}/messages", channel_id))
            .json(&body).send().await?;
        Ok(serde_json::from_value(self.handle_response(res).await?)?)
    }

    /// Send a message with file attachment (multipart)
    pub async fn send_message_with_file(
        &self,
        channel_id: &str,
        content: &str,
        filename: &str,
        file_bytes: Vec<u8>,
        mime: &str,
    ) -> Result<Message> {
        use reqwest::multipart;

        let part = multipart::Part::bytes(file_bytes)
            .file_name(filename.to_string())
            .mime_str(mime)?;

        let payload = json!({ "content": content });
        let form = multipart::Form::new()
            .text("payload_json", payload.to_string())
            .part("files[0]", part);

        let res = self.http
            .post(format!("{}/channels/{}/messages", BASE_URL, channel_id))
            .header("Authorization", &self.token)
            .multipart(form)
            .send().await?;

        Ok(serde_json::from_value(self.handle_response(res).await?)?)
    }

    pub async fn get_dms(&self) -> Result<Vec<Channel>> {
        let res = self.get("/users/@me/channels").send().await?;
        Ok(serde_json::from_value(self.handle_response(res).await?)?)
    }

    /// Get guild members for @ mention autocomplete
    pub async fn get_members(&self, guild_id: &str, query: &str, limit: u8) -> Result<Value> {
        let res = self.get(&format!(
            "/guilds/{}/members/search?query={}&limit={}",
            guild_id, urlencoding::encode(query), limit
        )).send().await?;
        self.handle_response(res).await
    }

    /// Get guild emoji list
    pub async fn get_emojis(&self, guild_id: &str) -> Result<Value> {
        let res = self.get(&format!("/guilds/{}/emojis", guild_id)).send().await?;
        self.handle_response(res).await
    }

    /// Add reaction to a message
    pub async fn add_reaction(&self, channel_id: &str, message_id: &str, emoji: &str) -> Result<()> {
        let res = self.put(&format!(
            "/channels/{}/messages/{}/reactions/{}/@me",
            channel_id, message_id, urlencoding::encode(emoji)
        )).send().await?;
        self.handle_response(res).await?;
        Ok(())
    }

    /// Remove own reaction from a message
    pub async fn remove_reaction(&self, channel_id: &str, message_id: &str, emoji: &str) -> Result<()> {
        let res = self.delete(&format!(
            "/channels/{}/messages/{}/reactions/{}/@me",
            channel_id, message_id, urlencoding::encode(emoji)
        )).send().await?;
        self.handle_response(res).await?;
        Ok(())
    }

    /// Edit a message
    pub async fn edit_message(&self, channel_id: &str, message_id: &str, content: &str) -> Result<Message> {
        let body = serde_json::json!({ "content": content });
        let res = self.http
            .patch(format!("{}/channels/{}/messages/{}", BASE_URL, channel_id, message_id))
            .header("Authorization", &self.token)
            .header("Content-Type", "application/json")
            .json(&body)
            .send().await?;
        Ok(serde_json::from_value(self.handle_response(res).await?)?)
    }

    /// Delete a message
    pub async fn delete_message(&self, channel_id: &str, message_id: &str) -> Result<()> {
        let res = self.delete(&format!(
            "/channels/{}/messages/{}", channel_id, message_id
        )).send().await?;
        self.handle_response(res).await?;
        Ok(())
    }

    /// Reply to a message
    pub async fn send_reply(&self, channel_id: &str, content: &str, reply_to_id: &str) -> Result<Message> {
        let body = serde_json::json!({
            "content": content,
            "message_reference": {
                "message_id": reply_to_id,
                "channel_id": channel_id,
                "fail_if_not_exists": false
            }
        });
        let res = self.post(&format!("/channels/{}/messages", channel_id))
            .json(&body).send().await?;
        Ok(serde_json::from_value(self.handle_response(res).await?)?)
    }
}
