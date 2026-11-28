use anyhow::{anyhow, Result};
use log::{debug, warn};
use super::api::PluginApi;

// runs a plugin's JS code
// we use a simple eval approach - plugins can register hooks by calling
// kordite.onMessage(), kordite.onSend(), kordite.onEvent()
// no full JS engine, just pattern matching on common vencord patterns for now
// TODO: add boa (pure rust JS engine) later if people want more complex plugins

pub fn execute_plugin(source: &str, name: &str, _api: &mut PluginApi) -> Result<()> {
    debug!("executing plugin: {}", name);

    // check for incompatible browser APIs that we can't support
    let browser_only = [
        "document.querySelector",
        "window.location",
        "XMLHttpRequest",
        "localStorage",
        "sessionStorage",
    ];

    for api in browser_only {
        if source.contains(api) {
            warn!("plugin '{}' uses browser API '{}' which isn't available", name, api);
            // don't fail, just warn - maybe the plugin has a fallback
        }
    }

    // check if it's a vencord plugin format
    if source.contains("definePlugin") {
        debug!("plugin '{}' uses vencord definePlugin format", name);
        // in a full implementation we'd parse this and extract the hooks
        // for now we just acknowledge it loaded
    }

    // placeholder - real execution needs boa or similar
    // but loading still works for metadata and basic hooks
    debug!("plugin '{}' registered (hook execution pending js runtime)", name);

    Ok(())
}

// placeholder for when we add a real JS engine
// boa is a pure-rust JS engine that works on 32bit and old OSes
pub fn create_runtime() -> Result<()> {
    // TODO: initialize boa engine
    // TODO: inject kordite global object with:
    //   kordite.onMessage(fn) - register message hook
    //   kordite.onSend(fn) - register send hook  
    //   kordite.onEvent(name, fn) - register gateway event hook
    //   kordite.settings.get/set - persistent settings
    Err(anyhow!("js runtime not yet implemented, plugins will load metadata only"))
}
