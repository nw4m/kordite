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
        // serve embedded HTML via "kordite://" protocol
        .register_uri_scheme_protocol("kordite", |_ctx, _req| {
            tauri::http::Response::builder()
                .status(200)
                .header("Content-Type", "text/html; charset=utf-8")
                .header("Access-Control-Allow-Origin", "*")
                .body(INDEX_HTML.to_vec())
                .unwrap()
        })
        .setup(|app| {
            tauri::WebviewWindowBuilder::new(
                app,
                "main",
                tauri::WebviewUrl::CustomProtocol(
                    "kordite://localhost".parse().unwrap()
                ),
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
