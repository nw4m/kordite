use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Emitter, Manager};
use crate::gateway::{GatewayClient, GatewayEvent};
use crate::session;

#[derive(Default)]
pub struct AppState {
    pub token: Mutex<String>,
}

pub async fn start_gateway_listener(handle: AppHandle) {
    // wait for token to be set via login
    loop {
        tokio::time::sleep(tokio::time::Duration::from_millis(500)).await;
        let token = {
            let state = handle.state::<AppState>();
            let guard = state.token.lock().unwrap();
            guard.clone()
        };
        if !token.is_empty() {
            run_gateway(handle.clone(), token).await;
        }
    }
}

async fn run_gateway(handle: AppHandle, token: String) {
    let gw = GatewayClient::new(token);
    let mut rx = match gw.connect().await {
        Ok(r) => r,
        Err(e) => {
            log::error!("gateway connect failed: {e}");
            return;
        }
    };

    while let Some(event) = rx.recv().await {
        match event {
            GatewayEvent::MessageCreate(msg) => {
                handle.emit("message_create", &msg).ok();
            }
            GatewayEvent::MessageDelete { id, channel_id } => {
                handle.emit("message_delete", serde_json::json!({
                    "id": id,
                    "channel_id": channel_id
                })).ok();
            }
            GatewayEvent::Ready { .. } => {
                handle.emit("gateway_ready", ()).ok();
            }
            _ => {}
        }
    }
}
