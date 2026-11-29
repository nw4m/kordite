mod api;
mod gateway;
mod models;
mod session;
mod updater;
mod commands;
mod state;

use tauri::Manager;

pub fn run() {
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
            // start gateway listener after window loads
            tauri::async_runtime::spawn(async move {
                state::start_gateway_listener(handle).await;
            });
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
