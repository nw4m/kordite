mod api;
mod gateway;
mod models;
mod plugins;
mod session;
mod ui;
mod updater;

fn main() {
    env_logger::Builder::from_env(
        env_logger::Env::default().default_filter_or("info")
    ).init();

    if let Err(e) = ui::app::run() {
        eprintln!("fatal: {}", e);
        std::process::exit(1);
    }
}
