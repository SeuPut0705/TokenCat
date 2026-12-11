//! The GitHub Release contract shared with the v0.x apps and `.github/workflows/release.yml`.
//!
//! - `GET {api}/repos/SeuPut0705/TokenCat/releases/latest`; tag `v<semver>`.
//! - Assets: `TokenCat-Windows.zip` (flat `TokenCat.exe` and optional `LICENSE`) and `TokenCat-macOS.zip`
//!   (`TokenCat.app` at the root). Mac apps up to 0.18.1 read the same bytes as `TokenCat.zip`, which is used only
//!   from a release without the new name.
//! - SHA-256 comes from GitHub's asset `digest` (`sha256:<hex>`), which every v0.x updater requires; the release
//!   notes' `**<asset>** · … · SHA-256 `<hex>`` line or a `shasum` line (`<hex>  <asset>`) is the fallback.

use serde::Deserialize;

use tokencat_core::UpdateError;

use crate::version::Version;

/// GitHub's REST API root.
pub const DEFAULT_API_BASE: &str = "https://api.github.com";
/// `owner/name` of the release repository.
pub const DEFAULT_REPO: &str = "SeuPut0705/TokenCat";

pub const WINDOWS_ASSET: &str = "TokenCat-Windows.zip";
pub const MACOS_ASSET: &str = "TokenCat-macOS.zip";
/// The macOS asset's pre-0.18.2 name (same file).
pub const MACOS_LEGACY_ASSET: &str = "TokenCat.zip";

pub const WINDOWS_EXE: &str = "TokenCat.exe";
pub const MACOS_BUNDLE: &str = "TokenCat.app";
/// `CFBundleIdentifier` every v0.x mac updater checks before swapping the bundle.
pub const MACOS_BUNDLE_ID: &str = "dev.seuput.TokenCat";

/// The platform whose release asset and install layout apply.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Platform {
    Windows,
    MacOs,
}

impl Platform {
    /// The platform this binary was built for; `None` where TokenCat ships no release asset.
    pub fn current() -> Option<Platform> {
        if cfg!(windows) {
            Some(Platform::Windows)
        } else if cfg!(target_os = "macos") {
            Some(Platform::MacOs)
        } else {
            None
        }
    }

    /// Asset names in preference order.
    pub fn asset_names(self) -> &'static [&'static str] {
        match self {
            Platform::Windows => &[WINDOWS_ASSET],
            Platform::MacOs => &[MACOS_ASSET, MACOS_LEGACY_ASSET],
        }
    }

    /// The installed item the update replaces: the exe or the `.app` bundle.
    pub fn install_item(self) -> &'static str {
        match self {
            Platform::Windows => WINDOWS_EXE,
            Platform::MacOs => MACOS_BUNDLE,
        }
    }
}

/// One downloadable file of a release.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleaseAsset {
    pub name: String,
    pub url: String,
    pub size: u64,
    /// Lowercase hex from GitHub's `digest`.
    pub sha256: Option<String>,
}

/// The fields of a GitHub release TokenCat reads; nothing else is kept.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Release {
    pub tag: String,
    pub version: Version,
    pub html_url: String,
    pub draft: bool,
    pub prerelease: bool,
    pub body: Option<String>,
    pub assets: Vec<ReleaseAsset>,
}

#[derive(Deserialize)]
struct Payload {
    tag_name: String,
    html_url: String,
    #[serde(default)]
    draft: Option<bool>,
    #[serde(default)]
    prerelease: Option<bool>,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    assets: Option<Vec<AssetPayload>>,
}

#[derive(Deserialize)]
struct AssetPayload {
    name: String,
    browser_download_url: String,
    size: u64,
    #[serde(default)]
    digest: Option<String>,
}

impl Release {
    /// Parses a `/releases/latest` (or `/releases/{id}`) body. Unreadable JSON or a tag that is not a version is
    /// [`UpdateError::InvalidRelease`].
    pub fn parse(json: &[u8]) -> Result<Release, UpdateError> {
        let payload: Payload = serde_json::from_slice(json)
            .map_err(|e| UpdateError::InvalidRelease(format!("release JSON: {e}")))?;
        let version = Version::parse(&payload.tag_name).ok_or_else(|| {
            UpdateError::InvalidRelease(format!("tag `{}` is not a version", payload.tag_name))
        })?;
        Ok(Release {
            tag: payload.tag_name,
            version,
            html_url: payload.html_url,
            draft: payload.draft.unwrap_or(false),
            prerelease: payload.prerelease.unwrap_or(false),
            body: payload.body,
            assets: payload
                .assets
                .unwrap_or_default()
                .into_iter()
                .map(|a| ReleaseAsset {
                    sha256: sha256_from_digest(a.digest.as_deref()),
                    name: a.name,
                    url: a.browser_download_url,
                    size: a.size,
                })
                .collect(),
        })
    }

    /// This platform's asset, the new name first.
    pub fn asset_for(&self, platform: Platform) -> Option<&ReleaseAsset> {
        platform
            .asset_names()
            .iter()
            .find_map(|name| self.assets.iter().find(|a| a.name == *name))
    }

    /// The asset's SHA-256: GitHub's digest, else the one the release notes give for that file name.
    pub fn sha256_for(&self, asset: &ReleaseAsset) -> Option<String> {
        asset.sha256.clone().or_else(|| {
            self.body
                .as_deref()
                .and_then(|body| sha256_from_notes(body, &asset.name))
        })
    }
}

/// `"sha256:<64 hex>"` → lowercase hex; another algorithm or length → `None`.
pub fn sha256_from_digest(digest: Option<&str>) -> Option<String> {
    let digest = digest?.trim();
    let (algorithm, hex) = digest.split_once(':')?;
    if !algorithm.eq_ignore_ascii_case("sha256") {
        return None;
    }
    normalize_sha256(hex)
}

/// Lowercase hex for exactly 64 hex digits.
pub fn normalize_sha256(hex: &str) -> Option<String> {
    let hex = hex.trim();
    (hex.len() == 64 && hex.bytes().all(|b| b.is_ascii_hexdigit()))
        .then(|| hex.to_ascii_lowercase())
}

/// Finds `asset`'s SHA-256 in release notes: a line naming the asset (`**TokenCat-Windows.zip** · … · SHA-256
/// `<hex>``, as release.yml writes) or a checksum line (`<hex>  TokenCat-Windows.zip`, `<hex> *name`). A line
/// naming the asset only as part of a longer file name (`TokenCat.zip` inside `XTokenCat.zip`) does not count.
pub fn sha256_from_notes(notes: &str, asset: &str) -> Option<String> {
    notes.lines().find_map(|line| {
        if !names_file(line, asset) {
            return None;
        }
        // The first 64-hex-digit token on the line.
        line.split(|c: char| !c.is_ascii_hexdigit())
            .find_map(normalize_sha256)
    })
}

/// True when `line` mentions `name` as a whole file name.
fn names_file(line: &str, name: &str) -> bool {
    let is_name_char = |c: char| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.');
    line.match_indices(name).any(|(at, _)| {
        let before = line[..at].chars().next_back();
        let after = line[at + name.len()..].chars().next();
        !before.is_some_and(is_name_char) && !after.is_some_and(is_name_char)
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) const HEX_A: &str =
        "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    pub(crate) const HEX_B: &str =
        "BBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBB";

    pub(crate) fn release_json(
        tag: &str,
        assets: &[(&str, &str, u64, Option<&str>)],
        body: &str,
    ) -> String {
        let assets: Vec<_> = assets
            .iter()
            .map(|(name, url, size, digest)| {
                serde_json::json!({
                    "name": name, "browser_download_url": url, "size": size,
                    "digest": digest, "content_type": "application/zip", "uploader": {"login": "x"}
                })
            })
            .collect();
        serde_json::json!({
            "tag_name": tag,
            "html_url": format!("https://github.com/SeuPut0705/TokenCat/releases/tag/{tag}"),
            "draft": false, "prerelease": false, "body": body, "assets": assets,
            "author": {"login": "x"}, "id": 1
        })
        .to_string()
    }

    #[test]
    fn parses_github_release_and_digest() {
        let json = release_json(
            "v2.0.0",
            &[
                (
                    "TokenCat-macOS.zip",
                    "https://dl/mac",
                    10,
                    Some(&format!("sha256:{HEX_A}")),
                ),
                (
                    "TokenCat.zip",
                    "https://dl/legacy",
                    10,
                    Some(&format!("sha256:{HEX_A}")),
                ),
                (
                    "TokenCat-Windows.zip",
                    "https://dl/win",
                    20,
                    Some(&format!("SHA256:{HEX_B}")),
                ),
            ],
            "",
        );
        let release = Release::parse(json.as_bytes()).unwrap();
        assert_eq!(release.tag, "v2.0.0");
        assert_eq!(release.version.to_string(), "2.0.0");
        assert!(!release.draft && !release.prerelease);
        let win = release.asset_for(Platform::Windows).unwrap();
        assert_eq!((win.url.as_str(), win.size), ("https://dl/win", 20));
        assert_eq!(
            win.sha256.as_deref(),
            Some(HEX_B.to_ascii_lowercase().as_str())
        );
        assert_eq!(
            release.asset_for(Platform::MacOs).unwrap().url,
            "https://dl/mac"
        );
    }

    #[test]
    fn macos_falls_back_to_the_legacy_asset_name() {
        let json = release_json(
            "v0.18.1",
            &[("TokenCat.zip", "https://dl/legacy", 1, None)],
            "",
        );
        let release = Release::parse(json.as_bytes()).unwrap();
        assert_eq!(
            release.asset_for(Platform::MacOs).unwrap().name,
            "TokenCat.zip"
        );
        assert!(release.asset_for(Platform::Windows).is_none());
    }

    #[test]
    fn digest_rules_match_v0() {
        assert_eq!(
            sha256_from_digest(Some(&format!("sha256:{HEX_A}"))).as_deref(),
            Some(HEX_A)
        );
        assert_eq!(sha256_from_digest(Some(&format!("sha512:{HEX_A}"))), None);
        assert_eq!(sha256_from_digest(Some("sha256:abc")), None);
        assert_eq!(
            sha256_from_digest(Some(&format!("sha256:{}", &HEX_A[..63]))),
            None
        );
        assert_eq!(sha256_from_digest(None), None);
    }

    #[test]
    fn sha256_falls_back_to_release_notes() {
        // The exact shape release.yml writes, plus a shasum line.
        let notes = format!(
            "## Changes\n\n**TokenCat-macOS.zip** · universal (arm64 · x86_64) · ad-hoc signed · SHA-256 `{HEX_A}` · **TokenCat.zip** is the same file\n\
             **TokenCat-Windows.zip** · Windows x64 · not code-signed · SHA-256 `{HEX_B}`\n"
        );
        let json = release_json(
            "v2.0.0",
            &[
                ("TokenCat-Windows.zip", "https://dl/win", 20, None),
                ("TokenCat-macOS.zip", "https://dl/mac", 1, None),
            ],
            &notes,
        );
        let release = Release::parse(json.as_bytes()).unwrap();
        let win = release.asset_for(Platform::Windows).unwrap();
        assert_eq!(release.sha256_for(win), Some(HEX_B.to_ascii_lowercase()));
        let mac = release.asset_for(Platform::MacOs).unwrap();
        assert_eq!(release.sha256_for(mac).as_deref(), Some(HEX_A));

        let shasum = format!("{HEX_A}  XTokenCat.zip\n{HEX_B} *TokenCat.zip\n");
        assert_eq!(
            sha256_from_notes(&shasum, "TokenCat.zip"),
            Some(HEX_B.to_ascii_lowercase()),
            "a longer file name containing the asset name does not match"
        );
        assert_eq!(
            sha256_from_notes("TokenCat-Windows.zip · no checksum", "TokenCat-Windows.zip"),
            None
        );
    }

    #[test]
    fn invalid_releases_are_rejected() {
        assert!(matches!(
            Release::parse(b"{"),
            Err(UpdateError::InvalidRelease(_))
        ));
        let json = release_json("nightly", &[], "");
        assert!(matches!(
            Release::parse(json.as_bytes()),
            Err(UpdateError::InvalidRelease(_))
        ));
    }
}
