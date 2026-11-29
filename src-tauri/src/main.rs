#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    // AMD GPU + WebKitGTK on Wayland/Linux = blank screen
    // These env vars must be set before Gtk initializes (before any thread)
    #[cfg(target_os = "linux")]
    unsafe {
        use std::env::{set_var, remove_var};

        // Disable DMABUF renderer - main fix for AMD amdgpu blank screen
        set_var("WEBKIT_DISABLE_DMABUF_RENDERER", "1");

        // Disable GPU compositing entirely
        set_var("WEBKIT_DISABLE_COMPOSITING_MODE", "1");

        // Disable WebKit sandbox - prevents GPU process crashes on some AMD setups
        set_var("WEBKIT_FORCE_SANDBOX", "0");

        // Force software rendering for WebKit GPU process
        set_var("MESA_GL_VERSION_OVERRIDE", "3.3");
        set_var("GALLIUM_DRIVER", "softpipe");

        // Force X11 so WebKit doesn't try to use Wayland's EGL paths
        set_var("GDK_BACKEND", "x11");

        // Remove Wayland display so WebKit subprocess uses X11
        remove_var("WAYLAND_DISPLAY");
    }

    kordite_lib::run();
}
