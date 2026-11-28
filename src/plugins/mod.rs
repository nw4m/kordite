// plugin system - vencord-compatible-ish
// plugins are js files that we run through a tiny js runtime
// we only support the vencord plugin API that makes sense for a native client
// no DOM, no browser APIs, just message hooks and UI tweaks

pub mod loader;
pub mod api;
pub mod runtime;

pub use loader::PluginLoader;
pub use api::PluginApi;
