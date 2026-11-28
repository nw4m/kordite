use anyhow::{anyhow, Result};
use reqwest::{Client, StatusCode};
use serde_json::{json, Value};

use crate::models::{Channel, Guild, Message, User};

const BASE_URL: &str = "https://discord.com/api/v10";

// the main api client, holds the token and http client
pub struct ApiClient {
    token: String,
    http: Client,
}

impl ApiClient {
    pub fn new(token: String) -> Result<Self> {
        let http = Client::builder()
            // pretend to be a browser, discord doesn't like raw bots on user accounts
            .user_agent("Mozilla/5.0 (Windows NT 6.1; WOW64) AppleWebKit/537.36 (KHTML, like Gecko) discord/1.0.9013 Chrome/108.0.5359.215 Electron/22.3.26 Safari/537.36")
            .build()?;

        Ok(Self { token, http })
    }

    // builds a request with auth header already set
    fn get(&self, path: &str) -> reqwest::RequestBuilder {
        self.http
            .get(format!("{}{}", BASE_URL, path))
            .header("Authorization", &self.token)
            .header("Content-Type", "application/json")
    }

    fn post(&self, path: &str) -> reqwest::RequestBuilder {
        self.http
            .post(format!("{}{}", BASE_URL, path))
            .header("Authorization", &self.token)
            .header("Content-Type", "application/json")
    }

    // handle rate limits properly instead of hammering the api
    async fn handle_response(&self, res: reqwest::Response) -> Result<Value> {
        match res.status() {
            StatusCode::OK | StatusCode::CREATED | StatusCode::NO_CONTENT => {
                // 204 no content returns empty body
                if res.status() == StatusCode::NO_CONTENT {
                    return Ok(Value::Null);
                }
                Ok(res.json().await?)
            }
            StatusCode::TOO_MANY_REQUESTS => {
                // we got rate limited, wait and retry would be nice but for now just error
                let body: Value = res.json().await.unwrap_or(Value::Null);
                let retry_after = body["retry_after"].as_f64().unwrap_or(1.0);
                Err(anyhow!("rate limited, retry after {}s", retry_after))
            }
            StatusCode::UNAUTHORIZED => Err(anyhow!("invalid token, check your credentials")),
            StatusCode::FORBIDDEN => Err(anyhow!("no permission for that")),
            StatusCode::NOT_FOUND => Err(anyhow!("not found")),
            other => {
                let body = res.text().await.unwrap_or_default();
                Err(anyhow!("api error {}: {}", other, body))
            }
        }
    }

    // get current user info
    pub async fn get_me(&self) -> Result<User> {
        let res = self.get("/users/@me").send().await?;
        let data = self.handle_response(res).await?;
        Ok(serde_json::from_value(data)?)
    }

    // get list of guilds (servers)
    pub async fn get_guilds(&self) -> Result<Vec<Guild>> {
        let res = self.get("/users/@me/guilds").send().await?;
        let data = self.handle_response(res).await?;
        Ok(serde_json::from_value(data)?)
    }

    // get full guild with channels
    pub async fn get_guild(&self, guild_id: &str) -> Result<Guild> {
        let res = self.get(&format!("/guilds/{}", guild_id)).send().await?;
        let data = self.handle_response(res).await?;
        Ok(serde_json::from_value(data)?)
    }

    // get channels in a guild
    pub async fn get_channels(&self, guild_id: &str) -> Result<Vec<Channel>> {
        let res = self
            .get(&format!("/guilds/{}/channels", guild_id))
            .send()
            .await?;
        let data = self.handle_response(res).await?;
        Ok(serde_json::from_value(data)?)
    }

    // get messages in a channel, limit 50 by default
    pub async fn get_messages(&self, channel_id: &str, limit: u8) -> Result<Vec<Message>> {
        let res = self
            .get(&format!(
                "/channels/{}/messages?limit={}",
                channel_id, limit
            ))
            .send()
            .await?;
        let data = self.handle_response(res).await?;
        let mut messages: Vec<Message> = serde_json::from_value(data)?;
        // discord returns newest first, we want oldest first
        messages.reverse();
        Ok(messages)
    }

    // send a message
    pub async fn send_message(&self, channel_id: &str, content: &str) -> Result<Message> {
        let body = json!({ "content": content });
        let res = self
            .post(&format!("/channels/{}/messages", channel_id))
            .json(&body)
            .send()
            .await?;
        let data = self.handle_response(res).await?;
        Ok(serde_json::from_value(data)?)
    }

    // get dm channels
    pub async fn get_dms(&self) -> Result<Vec<Channel>> {
        let res = self.get("/users/@me/channels").send().await?;
        let data = self.handle_response(res).await?;
        Ok(serde_json::from_value(data)?)
    }
}
