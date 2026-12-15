//! Updates from the app itself: the newest GitHub release (`v*` tags of this public repo) against
//! the running version. On Android its APK is downloaded, checked against the SHA-256 digest
//! GitHub publishes for it, and handed to the system installer (`LoserUpdate.kt`), which asks to
//! confirm. Android only: elsewhere [`check`] finds nothing.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::Deserialize;
use sha2::{Digest, Sha256};

const RELEASES: &str = "https://api.github.com/repos/fpanizza1/loser/releases?per_page=30";
const TAG_PREFIX: &str = "v";
pub const CURRENT: &str = env!("CARGO_PKG_VERSION");

/// How often a running app looks again.
pub const EVERY: Duration = Duration::from_secs(6 * 60 * 60);

#[derive(Clone, Debug)]
pub struct Release {
    pub version: String,
    pub asset: Asset,
}

#[derive(Clone, Debug)]
pub struct Asset {
    pub name: String,
    pub url: String,
    pub size: u64,
    /// Lowercase hex.
    pub sha256: String,
}

/// Where the home screen's update card is at.
#[derive(Clone, Debug, Default)]
pub enum Update {
    #[default]
    None,
    Available(Release),
    /// Percent done.
    Downloading(Release, u8),
    /// Handed to the installer, waiting for the person to confirm.
    Installing(Release),
    Failed(Release, String),
}

impl Update {
    pub fn release(&self) -> Option<&Release> {
        match self {
            Update::None => None,
            Update::Available(r) | Update::Downloading(r, _) | Update::Installing(r) | Update::Failed(r, _) => Some(r),
        }
    }

    pub fn busy(&self) -> bool {
        matches!(self, Update::Downloading(..) | Update::Installing(_))
    }
}

#[derive(Deserialize)]
struct GhRelease {
    tag_name: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    assets: Vec<GhAsset>,
}

#[derive(Deserialize)]
struct GhAsset {
    name: String,
    browser_download_url: String,
    #[serde(default)]
    size: u64,
    #[serde(default)]
    digest: Option<String>,
}

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(15)))
        .timeout_recv_response(Some(Duration::from_secs(30)))
        .timeout_per_read(Some(Duration::from_secs(30)))
        .user_agent("loser-updater")
        .build()
        .into()
}

/// `"0.4.1"` → `[0, 4, 1]`; `None` for anything else.
fn parse(v: &str) -> Option<Vec<u64>> {
    v.split('.').map(|p| p.parse().ok()).collect()
}

/// The newest release, if it is newer than this build and has an APK for it.
pub fn check() -> Result<Option<Release>, String> {
    if !cfg!(target_os = "android") {
        return Ok(None);
    }
    newer_than(CURRENT)
}

fn newer_than(current: &str) -> Result<Option<Release>, String> {
    let mut resp = agent().get(RELEASES).header("Accept", "application/vnd.github+json").call().map_err(|e| e.to_string())?;
    let list: Vec<GhRelease> = resp.body_mut().read_json().map_err(|e| e.to_string())?;
    let current = parse(current).unwrap_or_default();
    let newest = list
        .into_iter()
        .filter(|r| !r.draft && !r.prerelease)
        .filter_map(|r| {
            let v = r.tag_name.strip_prefix(TAG_PREFIX)?.to_owned();
            Some((parse(&v)?, v, r))
        })
        .max_by(|a, b| a.0.cmp(&b.0));
    let Some((n, version, r)) = newest else { return Ok(None) };
    if n <= current {
        return Ok(None);
    }
    // Only an APK with a published digest: nothing unchecked goes to the installer.
    let asset = r.assets.into_iter().find(|a| wanted(&a.name)).and_then(|a| {
        Some(Asset { sha256: a.digest?.strip_prefix("sha256:")?.to_lowercase(), name: a.name, url: a.browser_download_url, size: a.size })
    });
    Ok(asset.map(|asset| Release { version, asset }))
}

/// Whether this build installs from an asset named `name`.
fn wanted(name: &str) -> bool {
    let abi = if cfg!(target_arch = "x86_64") { "x86_64" } else { "arm64" };
    name.ends_with(".apk") && name.contains(abi)
}

/// Where downloads go.
fn download_dir() -> PathBuf {
    if cfg!(target_os = "android") {
        PathBuf::from(format!("/data/data/{}/cache/update", crate::ANDROID_PACKAGE))
    } else {
        std::env::temp_dir().join("loser-update")
    }
}

fn sha256_of(path: &Path) -> Option<String> {
    let mut f = std::fs::File::open(path).ok()?;
    let mut h = Sha256::new();
    let mut buf = vec![0; 64 * 1024];
    loop {
        let n = f.read(&mut buf).ok()?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Some(h.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

/// Downloads `asset` (unless an earlier download of it is already there), reporting percent done.
pub fn download(asset: &Asset, mut progress: impl FnMut(u8)) -> Result<PathBuf, String> {
    let dir = download_dir();
    std::fs::create_dir_all(&dir).map_err(|e| format!("Can't save the update: {e}"))?;
    let path = dir.join(&asset.name);
    if sha256_of(&path).as_deref() == Some(asset.sha256.as_str()) {
        return Ok(path);
    }
    let part = dir.join(format!("{}.part", asset.name));
    let resp = agent().get(&asset.url).call().map_err(|e| format!("Download failed: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("Download failed: HTTP {}", resp.status().as_u16()));
    }
    let total = asset.size.max(1);
    let mut body = resp.into_body().into_reader();
    let mut out = std::fs::File::create(&part).map_err(|e| format!("Can't save the update: {e}"))?;
    let mut h = Sha256::new();
    let (mut done, mut shown) = (0u64, 0u8);
    let mut buf = vec![0; 64 * 1024];
    loop {
        let n = body.read(&mut buf).map_err(|e| format!("Download failed: {e}"))?;
        if n == 0 {
            break;
        }
        out.write_all(&buf[..n]).map_err(|e| format!("Can't save the update: {e}"))?;
        h.update(&buf[..n]);
        done += n as u64;
        let pct = (done * 100 / total).min(99) as u8;
        if pct != shown {
            shown = pct;
            progress(pct);
        }
    }
    drop(out);
    let got: String = h.finalize().iter().map(|b| format!("{b:02x}")).collect();
    if got != asset.sha256 || (asset.size > 0 && done != asset.size) {
        let _ = std::fs::remove_file(&part);
        return Err("The download was damaged; try again".to_owned());
    }
    let _ = std::fs::remove_file(&path);
    std::fs::rename(&part, &path).map_err(|e| format!("Can't save the update: {e}"))?;
    progress(100);
    Ok(path)
}

/// Hands the downloaded APK to the system installer, which replaces the running app.
pub fn install(path: &Path) {
    #[cfg(target_os = "android")]
    crate::android::install(&path.to_string_lossy());
    #[cfg(not(target_os = "android"))]
    let _ = path;
}

/// At start: removes old downloads.
pub fn cleanup() {
    let _ = std::fs::remove_dir_all(download_dir());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_compare_numerically() {
        assert!(parse("0.10.0") > parse("0.9.3"));
        assert!(parse("1.0.0") > parse("0.99.99"));
        assert_eq!(parse("0.4.1"), Some(vec![0, 4, 1]));
        assert_eq!(parse("0.4.1-rc1"), None);
    }

    #[test]
    fn picks_this_builds_apk() {
        assert_eq!(wanted("loser-0.2.0-arm64.apk"), !cfg!(target_arch = "x86_64"));
        assert!(!wanted("loser-0.2.0-arm64.apk.sha256"));
    }
}
