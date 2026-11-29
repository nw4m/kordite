use tauri::State;
use crate::api::ApiClient;
use crate::models::{Channel, Guild, Message, User};
use crate::session;
use crate::state::AppState;

fn make_api(token: &str) -> Result<ApiClient, String> {
    ApiClient::new(token.to_string()).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn check_saved_token() -> Option<String> {
    session::load_token()
}

/// Login with email + password via Discord's auth API
/// Returns the token on success
#[tauri::command]
pub async fn login_email(email: String, password: String) -> Result<String, String> {
    let client = reqwest::Client::builder()
        .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) discord/1.0.9013 Chrome/108.0.5359.215 Electron/22.3.26 Safari/537.36")
        .build()
        .map_err(|e| e.to_string())?;

    let body = serde_json::json!({
        "login": email,
        "password": password,
        "undelete": false,
        "login_source": null,
        "gift_code_sku_id": null
    });

    let res = client
        .post("https://discord.com/api/v10/auth/login")
        .header("Content-Type", "application/json")
        .json(&body)
        .send()
        .await
        .map_err(|e| e.to_string())?;

    let status = res.status();
    let json: serde_json::Value = res.json().await.map_err(|e| e.to_string())?;

    if let Some(token) = json.get("token").and_then(|v| v.as_str()) {
        return Ok(token.to_string());
    }

    // MFA required
    if json.get("mfa").and_then(|v| v.as_bool()).unwrap_or(false) {
        return Err("mfa_required".to_string());
    }

    // Error message from Discord
    let msg = json.get("message")
        .and_then(|v| v.as_str())
        .unwrap_or("Login failed");

    Err(msg.to_string())
}

/// Get MFA ticket from email+password (returns ticket for use with login_mfa)
#[tauri::command]
pub async fn login_email_raw(email: String, password: String) -> Result<serde_json::Value, String> {
    let client = reqwest::Client::builder()
        .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) discord/1.0.9013 Chrome/108.0.5359.215 Electron/22.3.26 Safari/537.36")
        .build()
        .map_err(|e| e.to_string())?;

    let body = serde_json::json!({
        "login": email,
        "password": password,
        "undelete": false,
        "login_source": null,
        "gift_code_sku_id": null
    });

    let res = client
        .post("https://discord.com/api/v10/auth/login")
        .header("Content-Type", "application/json")
        .json(&body)
        .send()
        .await
        .map_err(|e| e.to_string())?;

    res.json().await.map_err(|e| e.to_string())
}
#[tauri::command]
pub async fn login_mfa(ticket: String, code: String) -> Result<String, String> {
    let client = reqwest::Client::builder()
        .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) discord/1.0.9013 Chrome/108.0.5359.215 Electron/22.3.26 Safari/537.36")
        .build()
        .map_err(|e| e.to_string())?;

    let body = serde_json::json!({
        "ticket": ticket,
        "mfa_type": "totp",
        "data": code.trim()
    });

    let res = client
        .post("https://discord.com/api/v10/auth/mfa/totp")
        .header("Content-Type", "application/json")
        .json(&body)
        .send()
        .await
        .map_err(|e| e.to_string())?;

    let json: serde_json::Value = res.json().await.map_err(|e| e.to_string())?;

    if let Some(token) = json.get("token").and_then(|v| v.as_str()) {
        return Ok(token.to_string());
    }

    let msg = json.get("message")
        .and_then(|v| v.as_str())
        .unwrap_or("MFA failed");
    Err(msg.to_string())
}

#[tauri::command]
pub async fn login(
    token: String,
    state: State<'_, AppState>,
) -> Result<User, String> {
    let api = make_api(&token)?;
    let me = api.get_me().await.map_err(|e| e.to_string())?;
    // save token
    session::save_token(&token).map_err(|e| e.to_string())?;
    *state.token.lock().unwrap() = token;
    Ok(me)
}

#[tauri::command]
pub async fn logout(state: State<'_, AppState>) -> Result<(), String> {
    session::delete_token().map_err(|e| e.to_string())?;
    *state.token.lock().unwrap() = String::new();
    Ok(())
}

#[tauri::command]
pub async fn get_me(state: State<'_, AppState>) -> Result<User, String> {
    let token = state.token.lock().unwrap().clone();
    let api = make_api(&token)?;
    api.get_me().await.map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn get_guilds(state: State<'_, AppState>) -> Result<Vec<Guild>, String> {
    let token = state.token.lock().unwrap().clone();
    let api = make_api(&token)?;
    api.get_guilds().await.map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn get_channels(
    guild_id: String,
    state: State<'_, AppState>,
) -> Result<Vec<Channel>, String> {
    let token = state.token.lock().unwrap().clone();
    let api = make_api(&token)?;
    let mut chs = api.get_channels(&guild_id).await.map_err(|e| e.to_string())?;
    chs.sort_by_key(|c| c.position.unwrap_or(0));
    Ok(chs)
}

#[tauri::command]
pub async fn get_dms(state: State<'_, AppState>) -> Result<Vec<Channel>, String> {
    let token = state.token.lock().unwrap().clone();
    let api = make_api(&token)?;
    api.get_dms().await.map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn get_messages(
    channel_id: String,
    state: State<'_, AppState>,
) -> Result<Vec<Message>, String> {
    let token = state.token.lock().unwrap().clone();
    let api = make_api(&token)?;
    api.get_messages(&channel_id, 50).await.map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn send_message(
    channel_id: String,
    content: String,
    state: State<'_, AppState>,
) -> Result<Message, String> {
    let token = state.token.lock().unwrap().clone();
    let api = make_api(&token)?;
    api.send_message(&channel_id, &content).await.map_err(|e| e.to_string())
}
