#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    // Fix blank window on Linux with NVIDIA/AMD GPUs and WebKitGTK
    // Must be set before ANY thread is spawned (Rust 2024 requires unsafe for set_var)
    #[cfg(target_os = "linux")]
    unsafe {
        // disable DMABUF renderer - fixes blank screen on most Linux setups
        std::env::set_var("WEBKIT_DISABLE_DMABUF_RENDERER", "1");
        // also disable compositing as a fallback
        std::env::set_var("WEBKIT_DISABLE_COMPOSITING_MODE", "1");
    }

    kordite_lib::run();
}
