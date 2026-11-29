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
