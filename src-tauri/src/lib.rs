mod api;
mod gateway;
mod models;
mod session;
mod updater;
mod commands;
mod state;

use tauri::Manager;

// whole frontend embedded at compile time
static INDEX_HTML: &[u8] = include_bytes!("../../ui/index.html");
static APP_JS:    &[u8] = include_bytes!("../../ui/app.js");
static STYLE_CSS: &[u8] = include_bytes!("../../ui/style.css");

/// Write embedded UI files to /tmp/kordite-ui so Tauri's frontendDist can serve them.
/// This runs before Tauri starts, so the files are always there.
fn extract_ui() {
    let dir = std::path::Path::new("/tmp/kordite-ui");
    std::fs::create_dir_all(dir).ok();
    std::fs::write(dir.join("index.html"), INDEX_HTML).ok();
    std::fs::write(dir.join("app.js"),     APP_JS).ok();
    std::fs::write(dir.join("style.css"),  STYLE_CSS).ok();
}

pub fn run() {
    extract_ui();

    tauri::Builder::default()
        .plugin(tauri_plugin_shell::init())
        .manage(state::AppState::default())
        .invoke_handler(tauri::generate_handler![
            commands::login,
            commands::login_email,
            commands::login_email_raw,
            commands::login_mfa,
            commands::logout,
            commands::get_guilds,
            commands::get_channels,
            commands::get_dms,
            commands::get_messages,
            commands::send_message,
            commands::get_me,
            commands::check_saved_token,
        ])
        .setup(|app| {
            let handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                state::start_gateway_listener(handle).await;
            });
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("tauri error");
}
