use std::time::Duration;

use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const GITHUB_RELEASES_LATEST_URL: &str =
    "https://api.github.com/repos/yudhaislamisulistya/sitasia/releases/latest";
pub const GITHUB_RELEASES_LIST_URL: &str =
    "https://api.github.com/repos/yudhaislamisulistya/sitasia/releases?per_page=1";
pub const ALLOWED_DOWNLOAD_PREFIX: &str =
    "https://github.com/yudhaislamisulistya/sitasia/releases/download/";

/// Update check result returned to the Desktop UI.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateInfo {
    pub current_version: String,
    pub latest_version: String,
    pub update_available: bool,
    pub release_url: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub download_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub asset_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub release_notes: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub published_at: Option<String>,
}

/// Parse a `major.minor.patch` version string (stripping optional leading `v` or prerelease suffix).
pub fn parse_semver(raw: &str) -> Option<(u64, u64, u64)> {
    let trimmed = raw.trim().trim_start_matches(['v', 'V']);
    let core = trimmed.split(['-', '+']).next()?.trim();
    let mut parts = core.split('.');
    let major = parts.next()?.parse::<u64>().ok()?;
    let minor = parts.next()?.parse::<u64>().ok()?;
    let patch = parts.next()?.parse::<u64>().ok()?;
    Some((major, minor, patch))
}

/// Return `true` when `latest` represents a strictly newer SemVer than `current`.
pub fn is_newer_version(current: &str, latest: &str) -> bool {
    match (parse_semver(current), parse_semver(latest)) {
        (Some(cur), Some(lat)) => lat > cur,
        _ => false,
    }
}

/// Pick the best installer asset `(name, browser_download_url)` for the current OS & CPU arch,
/// rejecting any URL outside `ALLOWED_DOWNLOAD_PREFIX`.
pub fn select_platform_asset(assets: &[Value], os: &str, arch: &str) -> Option<(String, String)> {
    let suffixes: &[&str] = match (os, arch) {
        ("macos", "aarch64") => &["aarch64.dmg", "arm64.dmg", ".dmg"],
        ("macos", _) => &["x64.dmg", "x86_64.dmg", ".dmg"],
        ("windows", _) => &["-setup.exe", ".msi", ".exe"],
        ("linux", _) => &[".AppImage", ".deb"],
        _ => &[],
    };

    for suffix in suffixes {
        let suffix_lower = suffix.to_ascii_lowercase();
        for asset in assets {
            let name = asset.get("name").and_then(Value::as_str).unwrap_or("");
            let url = asset
                .get("browser_download_url")
                .and_then(Value::as_str)
                .unwrap_or("");
            if name.to_ascii_lowercase().ends_with(&suffix_lower)
                && url.starts_with(ALLOWED_DOWNLOAD_PREFIX)
            {
                return Some((name.to_string(), url.to_string()));
            }
        }
    }

    None
}

/// Parse a GitHub `/releases/latest` JSON payload into an `UpdateInfo` snapshot.
pub fn parse_github_release_json(
    body: &str,
    current_version: &str,
    os: &str,
    arch: &str,
) -> Result<UpdateInfo, String> {
    let root: Value =
        serde_json::from_str(body).map_err(|e| format!("Invalid GitHub release JSON: {e}"))?;

    let tag_name = root
        .get("tag_name")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "GitHub release payload missing tag_name".to_string())?;
    let latest_version = tag_name.trim_start_matches(['v', 'V']).to_string();
    let release_url = root
        .get("html_url")
        .and_then(Value::as_str)
        .filter(|u| u.starts_with("https://github.com/"))
        .unwrap_or("https://github.com/yudhaislamisulistya/sitasia/releases")
        .to_string();

    let (asset_name, download_url) = root
        .get("assets")
        .and_then(Value::as_array)
        .and_then(|assets| select_platform_asset(assets, os, arch))
        .map(|(n, u)| (Some(n), Some(u)))
        .unwrap_or((None, None));

    let release_notes = root
        .get("body")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| {
            let chars: Vec<char> = s.chars().collect();
            if chars.len() <= 500 {
                s.to_string()
            } else {
                format!("{}…", chars[..499].iter().collect::<String>())
            }
        });

    let published_at = root
        .get("published_at")
        .and_then(Value::as_str)
        .map(str::to_string);

    Ok(UpdateInfo {
        current_version: current_version.to_string(),
        update_available: is_newer_version(current_version, &latest_version),
        latest_version,
        release_url,
        download_url,
        asset_name,
        release_notes,
        published_at,
    })
}

/// Check GitHub Releases for a newer Sitasia Desktop installer matching this OS & arch.
pub async fn check_github_updates() -> Result<UpdateInfo, String> {
    let current = env!("CARGO_PKG_VERSION");
    let client = Client::builder()
        .user_agent(format!("Sitasia-Desktop/{current}"))
        .timeout(Duration::from_secs(12))
        .build()
        .map_err(|e| format!("HTTP client error: {e}"))?;

    let resp = client
        .get(GITHUB_RELEASES_LATEST_URL)
        .header(reqwest::header::ACCEPT, "application/vnd.github+json")
        .header(reqwest::header::CACHE_CONTROL, "no-cache")
        .send()
        .await
        .map_err(|e| format!("Failed contacting GitHub Releases: {e}"))?;

    let body = if resp.status().is_success() {
        resp.text()
            .await
            .map_err(|e| format!("Failed reading GitHub release response: {e}"))?
    } else {
        let latest_status = resp.status();
        let fallback = client
            .get(GITHUB_RELEASES_LIST_URL)
            .header(reqwest::header::ACCEPT, "application/vnd.github+json")
            .header(reqwest::header::CACHE_CONTROL, "no-cache")
            .send()
            .await
            .map_err(|e| {
                format!("GitHub Releases returned HTTP {latest_status} and fallback failed: {e}")
            })?;
        if !fallback.status().is_success() {
            return Err(format!(
                "GitHub Releases returned HTTP {latest_status} (fallback HTTP {})",
                fallback.status()
            ));
        }
        let list_body = fallback
            .text()
            .await
            .map_err(|e| format!("Failed reading GitHub releases list: {e}"))?;
        let arr: Vec<Value> = serde_json::from_str(&list_body)
            .map_err(|e| format!("Invalid GitHub releases list JSON: {e}"))?;
        let first = arr
            .into_iter()
            .next()
            .ok_or_else(|| "No published GitHub releases found yet".to_string())?;
        serde_json::to_string(&first)
            .map_err(|e| format!("Failed serializing GitHub release entry: {e}"))?
    };

    parse_github_release_json(&body, current, std::env::consts::OS, std::env::consts::ARCH)
}
