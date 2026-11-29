mod api;
mod gateway;
mod models;
mod session;
mod updater;
mod commands;
mod state;

use tauri::Manager;

// embed entire frontend at compile time - single self-contained binary
static INDEX_HTML: &[u8] = include_bytes!("../../ui/index.html");

/// Spin up a tiny HTTP server on a random port and return that port.
/// This is the only reliable way to serve embedded HTML in Tauri v2
/// with cargo build (tauri build would use asset embedding differently).
async fn start_http_server() -> u16 {
    use tokio::net::TcpListener;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    let listener = TcpListener::bind("127.0.0.1:0").await
        .expect("bind http server");
    let port = listener.local_addr().unwrap().port();

    tokio::spawn(async move {
        loop {
            if let Ok((mut stream, _)) = listener.accept().await {
                tokio::spawn(async move {
                    let mut buf = [0u8; 1024];
                    let _ = stream.read(&mut buf).await;

                    let body = INDEX_HTML;
                    let response = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nAccess-Control-Allow-Origin: *\r\nConnection: close\r\n\r\n",
                        body.len()
                    );
                    let _ = stream.write_all(response.as_bytes()).await;
                    let _ = stream.write_all(body).await;
                });
            }
        }
    });

    port
}

pub fn run() {
    // start the HTTP server before the Tauri event loop
    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .unwrap();

    let port = rt.block_on(start_http_server());
    let url = format!("http://127.0.0.1:{}", port);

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
                tauri::WebviewUrl::External(url.parse().unwrap()),
            )
            .title("Kordite")
            .inner_size(1020.0, 660.0)
            .min_inner_size(680.0, 440.0)
            .build()?;

            // gateway listener runs on the same runtime
            let handle = app.handle().clone();
            rt.spawn(async move {
                state::start_gateway_listener(handle).await;
            });

            // keep the runtime alive
            app.manage(rt);
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
