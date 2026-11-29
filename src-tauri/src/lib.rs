mod api;
mod gateway;
mod models;
mod session;
mod updater;
mod commands;
mod state;

use tauri::Manager;

// embed entire frontend at compile time
static INDEX_HTML: &[u8] = include_bytes!("../../ui/index.html");

/// Write the embedded HTML to a temp dir so Tauri's frontendDist can find it.
/// Returns the path to the temp dir.
fn extract_ui() -> std::path::PathBuf {
    let dir = std::env::temp_dir().join("kordite-ui");
    std::fs::create_dir_all(&dir).ok();
    std::fs::write(dir.join("index.html"), INDEX_HTML).ok();
    dir
}

pub fn run() {
    let ui_dir = extract_ui();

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
        .setup(move |app| {
            tauri::WebviewWindowBuilder::new(
                app,
                "main",
                tauri::WebviewUrl::App("index.html".into()),
            )
            .title("Kordite")
            .inner_size(1020.0, 660.0)
            .min_inner_size(680.0, 440.0)
            .build()?;

            let handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                state::start_gateway_listener(handle).await;
            });
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
