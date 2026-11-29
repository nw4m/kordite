#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    // AMD GPU + WebKitGTK + Wayland = blank screen
    // These MUST be set before Gtk/GDK initializes (before any thread or window)
    // Tested fix: https://github.com/tauri-apps/tauri/issues/9394
    #[cfg(target_os = "linux")]
    {
        // Safety: called before any other thread is spawned
        unsafe {
            // Primary fix: disable DMABUF renderer (AMD amdgpu ACCEL_WORKING issue)
            std::env::set_var("WEBKIT_DISABLE_DMABUF_RENDERER", "1");
            // Secondary fix: disable compositing entirely
            std::env::set_var("WEBKIT_DISABLE_COMPOSITING_MODE", "1");
            // Force X11 backend for GDK so WebKit doesn't try Wayland paths
            std::env::set_var("GDK_BACKEND", "x11");
            // Prevent WebKit GPU process from using Wayland display
            std::env::remove_var("WAYLAND_DISPLAY");
        }
    }

    kordite_lib::run();
}
