use std::collections::HashMap;
use serde_json::Value;
use log::info;

// the hooks a plugin can register
// kept minimal so the runtime stays light
#[derive(Default)]
pub struct PluginHooks {
    // called before a message is displayed, can modify or cancel it
    pub before_message: Vec<Box<dyn Fn(&mut MessageContext) + Send + Sync>>,

    // called before we send a message, can modify the content
    pub before_send: Vec<Box<dyn Fn(&mut String) + Send + Sync>>,

    // called when any gateway event comes in
    pub on_event: Vec<Box<dyn Fn(&str, &Value) + Send + Sync>>,
}

// context passed to message hooks
pub struct MessageContext {
    pub author: String,
    pub content: String,
    pub channel_id: String,
    pub cancelled: bool,  // set true to hide the message
}

// what a plugin looks like after loading
pub struct Plugin {
    pub name: String,
    pub description: String,
    pub version: String,
    pub enabled: bool,
}

// the API surface exposed to plugins via JS
// this is the vencord-compatible part
pub struct PluginApi {
    // registered hooks from all loaded plugins
    pub hooks: PluginHooks,
    // plugin metadata
    pub plugins: Vec<Plugin>,
    // simple key-value store plugins can use to persist settings
    pub settings: HashMap<String, Value>,
}

impl PluginApi {
    pub fn new() -> Self {
        Self {
            hooks: PluginHooks::default(),
            plugins: Vec::new(),
            settings: HashMap::new(),
        }
    }

    // run before_message hooks on a message
    // returns false if the message should be hidden
    pub fn process_message(&self, ctx: &mut MessageContext) -> bool {
        for hook in &self.hooks.before_message {
            hook(ctx);
            if ctx.cancelled {
                return false;
            }
        }
        true
    }

    // run before_send hooks, may modify the message
    pub fn process_send(&self, content: &mut String) {
        for hook in &self.hooks.before_send {
            hook(content);
        }
    }

    // fire an event to all listeners
    pub fn emit_event(&self, name: &str, data: &Value) {
        for hook in &self.hooks.on_event {
            hook(name, data);
        }
    }

    pub fn plugin_count(&self) -> usize {
        self.plugins.len()
    }

    pub fn enabled_count(&self) -> usize {
        self.plugins.iter().filter(|p| p.enabled).count()
    }
}

impl Default for PluginApi {
    fn default() -> Self {
        Self::new()
    }
}
