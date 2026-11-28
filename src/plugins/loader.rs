use std::fs;
use std::path::{Path, PathBuf};
use anyhow::Result;
use log::{info, warn};

use super::api::{Plugin, PluginApi};

// looks for plugins in the plugins folder next to the binary
// also checks ~/.config/kordite/plugins on linux and %APPDATA%\kordite\plugins on windows
pub struct PluginLoader {
    plugin_dirs: Vec<PathBuf>,
}

impl PluginLoader {
    pub fn new() -> Self {
        let mut dirs = Vec::new();

        // local plugins folder (portable, good for testing)
        dirs.push(PathBuf::from("plugins"));

        // platform config dir
        if let Some(config_dir) = Self::config_dir() {
            dirs.push(config_dir.join("plugins"));
        }

        Self { plugin_dirs: dirs }
    }

    fn config_dir() -> Option<PathBuf> {
        #[cfg(target_os = "windows")]
        {
            std::env::var("APPDATA").ok().map(|p| PathBuf::from(p).join("kordite"))
        }
        #[cfg(target_os = "macos")]
        {
            std::env::var("HOME").ok().map(|p| PathBuf::from(p).join("Library/Application Support/kordite"))
        }
        #[cfg(not(any(target_os = "windows", target_os = "macos")))]
        {
            // linux and bsd
            std::env::var("XDG_CONFIG_HOME")
                .ok()
                .map(PathBuf::from)
                .or_else(|| std::env::var("HOME").ok().map(|p| PathBuf::from(p).join(".config")))
                .map(|p| p.join("kordite"))
        }
    }

    // scan plugin dirs and load whatever we find
    pub fn load_all(&self, api: &mut PluginApi) -> Result<()> {
        for dir in &self.plugin_dirs {
            if !dir.exists() {
                continue;
            }

            info!("scanning plugins in {:?}", dir);

            match fs::read_dir(dir) {
                Ok(entries) => {
                    for entry in entries.flatten() {
                        let path = entry.path();
                        if path.extension().and_then(|e| e.to_str()) == Some("js") {
                            if let Err(e) = self.load_plugin(&path, api) {
                                warn!("failed to load plugin {:?}: {}", path, e);
                            }
                        }
                    }
                }
                Err(e) => warn!("can't read plugin dir {:?}: {}", dir, e),
            }
        }

        info!("loaded {}/{} plugins", api.enabled_count(), api.plugin_count());
        Ok(())
    }

    fn load_plugin(&self, path: &Path, api: &mut PluginApi) -> Result<()> {
        let source = fs::read_to_string(path)?;

        // pull metadata from the plugin header comment
        // vencord plugins look like:
        // /** @name My Plugin @description does stuff @version 1.0 */
        let name = Self::extract_meta(&source, "name")
            .unwrap_or_else(|| path.file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("unknown")
                .to_string());

        let description = Self::extract_meta(&source, "description")
            .unwrap_or_else(|| "no description".to_string());

        let version = Self::extract_meta(&source, "version")
            .unwrap_or_else(|| "0.0.0".to_string());

        info!("loading plugin: {} v{}", name, version);

        // actually run the plugin JS
        super::runtime::execute_plugin(&source, &name, api)?;

        api.plugins.push(Plugin {
            name,
            description,
            version,
            enabled: true,
        });

        Ok(())
    }

    fn extract_meta(source: &str, key: &str) -> Option<String> {
        // looks for @key value in the first comment block
        let pattern = format!("@{}", key);
        let pos = source.find(&pattern)?;
        let after = &source[pos + pattern.len()..];
        let value = after
            .trim_start()
            .lines()
            .next()?
            .split_once(|c: char| c == '@' || c == '*' || c == '/')
            .map(|(v, _)| v)
            .unwrap_or_else(|| after.trim_start().lines().next().unwrap_or(""))
            .trim()
            .to_string();

        if value.is_empty() { None } else { Some(value) }
    }
}

impl Default for PluginLoader {
    fn default() -> Self {
        Self::new()
    }
}
