// checks github releases for a newer version on startup
// single http request, nothing running in background, no overhead
// if offline or github is down just skips silently

use anyhow::Result;
use log::info;
use serde::Deserialize;

// bump this every release, matches the git tag
pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");

const RELEASES_API: &str = "https://api.github.com/repos/nw4m/kordite/releases/latest";

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    html_url: String,
    body: Option<String>,
}

pub struct UpdateInfo {
    pub new_version: String,
    pub url: String,
    pub notes: String,
}

// returns Some(info) if there's a newer version, None if up to date or failed
pub async fn check_for_update() -> Option<UpdateInfo> {
    match fetch_latest().await {
        Ok(release) => {
            let latest = release.tag_name.trim_start_matches('v');
            let current = CURRENT_VERSION.trim_start_matches('v');

            if is_newer(latest, current) {
                info!("update available: v{} -> {}", current, latest);
                Some(UpdateInfo {
                    new_version: release.tag_name.clone(),
                    url: release.html_url,
                    notes: release.body.unwrap_or_default(),
                })
            } else {
                info!("kordite is up to date (v{})", current);
                None
            }
        }
        // if the check fails for any reason (offline, rate limited, etc) just ignore it
        Err(e) => {
            log::debug!("update check failed (probably offline): {}", e);
            None
        }
    }
}

async fn fetch_latest() -> Result<Release> {
    let client = reqwest::Client::builder()
        .user_agent(format!("kordite/{}", CURRENT_VERSION))
        .timeout(std::time::Duration::from_secs(5)) // 5s max, don't block startup
        .build()?;

    let release = client
        .get(RELEASES_API)
        .send()
        .await?
        .json::<Release>()
        .await?;

    Ok(release)
}

// simple semver comparison, handles v0.6.0 style tags
// not perfect but works for major.minor.patch
fn is_newer(latest: &str, current: &str) -> bool {
    let parse = |s: &str| -> (u32, u32, u32) {
        let parts: Vec<u32> = s.split('.')
            .map(|p| p.parse().unwrap_or(0))
            .collect();
        (
            parts.first().copied().unwrap_or(0),
            parts.get(1).copied().unwrap_or(0),
            parts.get(2).copied().unwrap_or(0),
        )
    };

    parse(latest) > parse(current)
}
