// kordite - lightweight discord client
// built for potato machines running windows 7 and 2gb ram
// uses slint for the gui (no electron, no chromium, none of that)

mod api;
mod gateway;
mod models;
mod plugins;
mod ui;
mod updater;

use anyhow::Result;
use log::error;
use ui::App;

#[tokio::main]
async fn main() -> Result<()> {
    // set up logging, RUST_LOG=debug for verbose output
    env_logger::Builder::from_env(
        env_logger::Env::default().default_filter_or("info")
    ).init();

    let app = App::new();

    // show login screen first
    let token = match app.run_login()? {
        Some(t) if !t.is_empty() => t,
        _ => {
            error!("no token provided, exiting");
            return Ok(());
        }
    };

    // run the main app
    app.run_main(token).await?;

    Ok(())
}
