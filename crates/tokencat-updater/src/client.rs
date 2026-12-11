//! [`GithubUpdateClient`]: the [`UpdateClient`] that reads `/releases/latest` and downloads verified assets.
//!
//! Like the v0.x apps it sends only `User-Agent: TokenCat/<version>`, the GitHub API headers and
//! `Accept-Language: en`: no cookies, credentials or identifiers. HTTP runs on a blocking agent inside
//! [`tokio::task::spawn_blocking`].

use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use async_trait::async_trait;
use chrono::Utc;
use sha2::{Digest, Sha256};
use tokencat_core::{UpdateClient, UpdateError, UpdateInfo};
use ureq::Agent;
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};

use crate::release::{DEFAULT_API_BASE, DEFAULT_REPO, Platform, Release, normalize_sha256};
use crate::version::Version;

/// Largest release JSON accepted.
const MAX_RELEASE_JSON: u64 = 4 * 1024 * 1024;
const MAX_DOWNLOAD_BYTES: u64 = 512 * 1024 * 1024;

/// Settings of a [`GithubUpdateClient`].
#[derive(Debug, Clone)]
pub struct ClientConfig {
    /// REST API root, `https://api.github.com` by default; tests point it at a local server.
    pub api_base: String,
    /// `owner/name`.
    pub repo: String,
    pub platform: Platform,
    /// Offer releases GitHub marks as prerelease, or whose tag is a SemVer prerelease. Off by default, as in v0.x.
    pub allow_prerelease: bool,
    /// Refuse to download an asset the release publishes no SHA-256 for. On by default: every v0.x updater refuses too.
    pub require_checksum: bool,
    /// Timeout of the release check.
    pub check_timeout: Duration,
    /// Timeout of a whole download.
    pub download_timeout: Duration,
}

impl ClientConfig {
    /// Production settings for `platform`.
    pub fn new(platform: Platform) -> Self {
        Self {
            api_base: DEFAULT_API_BASE.to_owned(),
            repo: DEFAULT_REPO.to_owned(),
            platform,
            allow_prerelease: false,
            require_checksum: true,
            check_timeout: Duration::from_secs(15),
            download_timeout: Duration::from_secs(600),
        }
    }

    /// `{api_base}/repos/{repo}/releases/latest`.
    pub fn latest_url(&self) -> String {
        format!(
            "{}/repos/{}/releases/latest",
            self.api_base.trim_end_matches('/'),
            self.repo
        )
    }
}

/// Checks GitHub Releases and downloads the platform asset with SHA-256 verification.
#[derive(Debug, Clone)]
pub struct GithubUpdateClient {
    config: ClientConfig,
    user_agent: String,
}

impl GithubUpdateClient {
    /// `current_version` goes into the `User-Agent` (`TokenCat/<version>`), as in v0.x.
    pub fn new(config: ClientConfig, current_version: &str) -> Self {
        Self {
            config,
            user_agent: format!("TokenCat/{current_version}"),
        }
    }

    /// The production client for the running platform; `None` where TokenCat ships no asset.
    pub fn for_current_platform(current_version: &str) -> Option<Self> {
        Platform::current().map(|p| Self::new(ClientConfig::new(p), current_version))
    }

    pub fn config(&self) -> &ClientConfig {
        &self.config
    }

    fn agent(&self, timeout: Duration) -> Agent {
        Agent::config_builder()
            .https_only(is_https(&self.config.api_base))
            .timeout_global(Some(timeout))
            .http_status_as_error(false)
            .user_agent(self.user_agent.as_str())
            .tls_config(
                TlsConfig::builder()
                    .provider(TlsProvider::NativeTls)
                    .root_certs(RootCerts::PlatformVerifier)
                    .build(),
            )
            .build()
            .into()
    }

    /// Blocking release lookup; `Ok(None)` when nothing is published (404) or only a withheld release is.
    pub fn fetch_latest_blocking(&self) -> Result<Option<Release>, UpdateError> {
        let mut response = self
            .agent(self.config.check_timeout)
            .get(&self.config.latest_url())
            .header("Accept", "application/vnd.github+json")
            .header("X-GitHub-Api-Version", "2022-11-28")
            .header("Accept-Language", "en")
            .call()
            .map_err(|e| UpdateError::Network(e.to_string()))?;
        let status = response.status().as_u16();
        match status {
            200 => {}
            404 => return Ok(None),
            403 | 429 => {
                let header = |name: &str| {
                    response
                        .headers()
                        .get(name)
                        .and_then(|v| v.to_str().ok())
                        .map(str::to_owned)
                };
                let detail = header("retry-after")
                    .map(|s| format!("retry after {s}s"))
                    .or_else(|| header("x-ratelimit-reset").map(|s| format!("resets at {s}")))
                    .unwrap_or_else(|| format!("HTTP {status}"));
                return Err(UpdateError::Network(format!("GitHub rate limit: {detail}")));
            }
            _ => {
                return Err(UpdateError::Network(format!(
                    "GitHub responded with HTTP {status}"
                )));
            }
        }
        let body = response
            .body_mut()
            .with_config()
            .limit(MAX_RELEASE_JSON)
            .read_to_vec()
            .map_err(|e| UpdateError::Network(e.to_string()))?;
        let release = Release::parse(&body)?;
        let withheld = release.draft
            || (!self.config.allow_prerelease
                && (release.prerelease || release.version.is_prerelease()));
        Ok((!withheld).then_some(release))
    }

    /// Blocking form of [`UpdateClient::check`].
    pub fn check_blocking(&self, current_version: &str) -> Result<UpdateInfo, UpdateError> {
        let current = Version::parse(current_version).ok_or_else(|| {
            UpdateError::InvalidRelease(format!(
                "current version `{current_version}` is not a version"
            ))
        })?;
        let release = self.fetch_latest_blocking()?;
        Ok(update_info(
            release.as_ref(),
            &current,
            current_version,
            self.config.platform,
        ))
    }

    /// Blocking form of [`UpdateClient::download`].
    pub fn download_blocking(
        &self,
        info: &UpdateInfo,
        dest_dir: &Path,
    ) -> Result<PathBuf, UpdateError> {
        self.download_with_limit(info, dest_dir, MAX_DOWNLOAD_BYTES)
    }

    fn download_with_limit(
        &self,
        info: &UpdateInfo,
        dest_dir: &Path,
        max_bytes: u64,
    ) -> Result<PathBuf, UpdateError> {
        let (Some(name), Some(url)) = (info.asset_name.as_deref(), info.download_url.as_deref())
        else {
            return Err(UpdateError::NoAsset);
        };
        if is_https(&self.config.api_base) && !is_https(url) {
            return Err(UpdateError::InvalidRelease(
                "the download URL must use HTTPS".into(),
            ));
        }
        // The file name comes from the network: only this platform's known asset names are written.
        if !self.config.platform.asset_names().contains(&name) {
            return Err(UpdateError::InvalidRelease(format!(
                "unexpected asset name `{name}`"
            )));
        }
        let expected = match info.sha256.as_deref() {
            Some(hex) => Some(normalize_sha256(hex).ok_or_else(|| {
                UpdateError::InvalidRelease(format!("malformed SHA-256 `{hex}`"))
            })?),
            None if self.config.require_checksum => {
                return Err(UpdateError::InvalidRelease(format!(
                    "the release publishes no SHA-256 for {name}"
                )));
            }
            None => None,
        };
        let mut response = self
            .agent(self.config.download_timeout)
            .get(url)
            .header("Accept", "application/octet-stream")
            .header("Accept-Language", "en")
            .call()
            .map_err(|e| UpdateError::Network(e.to_string()))?;
        let status = response.status().as_u16();
        if status != 200 {
            return Err(UpdateError::Network(format!(
                "download responded with HTTP {status}"
            )));
        }
        fs::create_dir_all(dest_dir)?;
        let target = dest_dir.join(name);
        let partial = dest_dir.join(format!("{name}.part"));
        let result = (|| {
            let mut reader = response.body_mut().with_config().limit(max_bytes).reader();
            let actual = write_hashed(&mut reader, &partial)?;
            verify_digest(expected.as_deref(), &actual)?;
            fs::rename(&partial, &target)?;
            Ok(target.clone())
        })();
        if result.is_err() {
            let _ = fs::remove_file(&partial);
        }
        result
    }
}

fn is_https(url: &str) -> bool {
    url.split_once("://")
        .is_some_and(|(scheme, _)| scheme.eq_ignore_ascii_case("https"))
}

/// Builds the [`UpdateInfo`] for `release` (or for no published release) against `current`.
pub fn update_info(
    release: Option<&Release>,
    current: &Version,
    current_version: &str,
    platform: Platform,
) -> UpdateInfo {
    let asset = release.and_then(|r| r.asset_for(platform));
    UpdateInfo {
        current_version: current_version.to_owned(),
        latest_version: release.map(|r| r.version.to_string()),
        update_available: release.is_some_and(|r| r.version > *current) && asset.is_some(),
        release_url: release.map(|r| r.html_url.clone()),
        asset_name: asset.map(|a| a.name.clone()),
        download_url: asset.map(|a| a.url.clone()),
        sha256: release.zip(asset).and_then(|(r, a)| r.sha256_for(a)),
        release_notes: release.and_then(|r| r.body.clone()),
        checked_at: Utc::now(),
    }
}

/// Streams `reader` into a new file at `path` and returns the lowercase hex SHA-256 of what was written.
fn write_hashed(reader: &mut impl Read, path: &Path) -> Result<String, UpdateError> {
    let mut file = File::create(path)?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; 1 << 16];
    loop {
        let read = match reader.read(&mut buffer) {
            Ok(0) => break,
            Ok(n) => n,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(UpdateError::Network(e.to_string())),
        };
        hasher.update(&buffer[..read]);
        file.write_all(&buffer[..read])?;
    }
    file.sync_all()?;
    Ok(hex(&hasher.finalize()))
}

/// Lowercase hex SHA-256 of a file.
pub fn sha256_file(path: &Path) -> Result<String, UpdateError> {
    let mut file = File::open(path)?;
    let mut hasher = Sha256::new();
    std::io::copy(&mut file, &mut hasher)?;
    Ok(hex(&hasher.finalize()))
}

/// Checks a computed digest against the expected one (if any).
pub fn verify_digest(expected: Option<&str>, actual: &str) -> Result<(), UpdateError> {
    match expected {
        Some(expected) if !expected.eq_ignore_ascii_case(actual) => {
            Err(UpdateError::ChecksumMismatch {
                expected: expected.to_owned(),
                actual: actual.to_owned(),
            })
        }
        _ => Ok(()),
    }
}

/// Verifies an already downloaded file against `expected` SHA-256.
pub fn verify_file(path: &Path, expected: &str) -> Result<(), UpdateError> {
    verify_digest(Some(expected), &sha256_file(path)?)
}

fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    bytes
        .iter()
        .fold(String::with_capacity(bytes.len() * 2), |mut s, b| {
            let _ = write!(s, "{b:02x}");
            s
        })
}

#[async_trait]
impl UpdateClient for GithubUpdateClient {
    async fn check(&self, current_version: &str) -> Result<UpdateInfo, UpdateError> {
        let this = self.clone();
        let current = current_version.to_owned();
        tokio::task::spawn_blocking(move || this.check_blocking(&current))
            .await
            .map_err(|e| UpdateError::Network(format!("check task failed: {e}")))?
    }

    async fn download(&self, info: &UpdateInfo, dest_dir: &Path) -> Result<PathBuf, UpdateError> {
        let this = self.clone();
        let info = info.clone();
        let dest = dest_dir.to_owned();
        tokio::task::spawn_blocking(move || this.download_blocking(&info, &dest))
            .await
            .map_err(|e| UpdateError::Network(format!("download task failed: {e}")))?
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::release::tests::release_json;
    use std::io::BufRead;
    use std::net::TcpListener;
    use std::sync::{Arc, Mutex};

    /// A minimal HTTP/1.1 server on 127.0.0.1. `routes` gets the server's base URL and returns
    /// `(path, status, body)` triples; unknown paths answer 404. The thread ends with the test process.
    pub(crate) struct TestServer {
        pub base: String,
        pub requests: Arc<Mutex<Vec<String>>>,
    }

    impl TestServer {
        pub(crate) fn start(
            routes: impl FnOnce(&str) -> Vec<(String, u16, Vec<u8>)>,
        ) -> TestServer {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let base = format!("http://{}", listener.local_addr().unwrap());
            let routes = routes(&base);
            let requests = Arc::new(Mutex::new(Vec::new()));
            let log = requests.clone();
            std::thread::spawn(move || {
                for stream in listener.incoming() {
                    let Ok(mut stream) = stream else { break };
                    let mut reader = std::io::BufReader::new(stream.try_clone().unwrap());
                    let mut head = String::new();
                    loop {
                        let mut line = String::new();
                        if reader.read_line(&mut line).unwrap_or(0) == 0 || line == "\r\n" {
                            break;
                        }
                        head.push_str(&line);
                    }
                    let path = head.split_whitespace().nth(1).unwrap_or("").to_owned();
                    log.lock().unwrap().push(head);
                    let (status, body) = routes
                        .iter()
                        .find(|(p, _, _)| *p == path)
                        .map(|(_, s, b)| (*s, b.clone()))
                        .unwrap_or((404, b"{}".to_vec()));
                    let _ = write!(
                        stream,
                        "HTTP/1.1 {status} X\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        body.len()
                    );
                    let _ = stream.write_all(&body);
                }
            });
            TestServer { base, requests }
        }
    }

    pub(crate) const LATEST: &str = "/repos/seuput-inc/TokenCat/releases/latest";

    pub(crate) fn sha256_hex(data: &[u8]) -> String {
        hex(&Sha256::digest(data))
    }

    /// Serves a release `tag` whose Windows asset is `payload`, with GitHub `digest` as given.
    pub(crate) fn serve_release(tag: &str, payload: &[u8], digest: Option<String>) -> TestServer {
        TestServer::start(|base| {
            let json = release_json(
                tag,
                &[(
                    "TokenCat-Windows.zip",
                    &format!("{base}/dl/TokenCat-Windows.zip"),
                    payload.len() as u64,
                    digest.as_deref(),
                )],
                "notes",
            );
            vec![
                (LATEST.to_owned(), 200, json.into_bytes()),
                ("/dl/TokenCat-Windows.zip".to_owned(), 200, payload.to_vec()),
            ]
        })
    }

    pub(crate) fn client(server: &TestServer, current: &str) -> GithubUpdateClient {
        let mut config = ClientConfig::new(Platform::Windows);
        config.api_base = server.base.clone();
        GithubUpdateClient::new(config, current)
    }

    fn temp_dir(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("tokencat-updater-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    #[tokio::test]
    async fn check_finds_a_newer_release_and_sends_v0_headers() {
        let payload = b"zip bytes";
        let server = serve_release(
            "v2.0.0",
            payload,
            Some(format!("sha256:{}", sha256_hex(payload))),
        );
        let info = client(&server, "0.26.0").check("0.26.0").await.unwrap();
        assert!(info.update_available);
        assert_eq!(info.latest_version.as_deref(), Some("2.0.0"));
        assert_eq!(info.asset_name.as_deref(), Some("TokenCat-Windows.zip"));
        assert_eq!(info.sha256, Some(sha256_hex(payload)));
        let head = server.requests.lock().unwrap()[0].to_ascii_lowercase();
        assert!(
            head.starts_with(&format!("get {LATEST} ").to_ascii_lowercase()),
            "{head}"
        );
        assert!(head.contains("user-agent: tokencat/0.26.0"), "{head}");
        assert!(head.contains("x-github-api-version: 2022-11-28"), "{head}");
        assert!(
            !head.contains("cookie") && !head.contains("authorization"),
            "{head}"
        );
    }

    #[tokio::test]
    async fn same_or_older_release_is_not_offered() {
        let server = serve_release("v2.0.0", b"x", None);
        let info = client(&server, "2.0.0").check("2.0.0").await.unwrap();
        assert!(!info.update_available);
        assert_eq!(info.latest_version.as_deref(), Some("2.0.0"));
        let info = client(&server, "2.1.0").check("2.1.0").await.unwrap();
        assert!(!info.update_available);
    }

    #[tokio::test]
    async fn prerelease_tags_need_opt_in() {
        let server = serve_release("v2.0.0-alpha.1", b"x", None);
        let info = client(&server, "0.26.0").check("0.26.0").await.unwrap();
        assert!(
            !info.update_available && info.latest_version.is_none(),
            "withheld by default"
        );
        let mut opted = client(&server, "0.26.0");
        opted.config.allow_prerelease = true;
        assert!(opted.check("0.26.0").await.unwrap().update_available);
    }

    #[tokio::test]
    async fn missing_release_and_server_errors() {
        let server = TestServer::start(|_| vec![("/other".to_owned(), 500, Vec::new())]);
        let info = client(&server, "0.26.0").check("0.26.0").await.unwrap();
        assert!(
            !info.update_available && info.latest_version.is_none(),
            "404 means nothing published"
        );
        let server = TestServer::start(|_| vec![(LATEST.to_owned(), 500, Vec::new())]);
        assert!(matches!(
            client(&server, "0.26.0").check("0.26.0").await,
            Err(UpdateError::Network(_))
        ));
        let server = TestServer::start(|_| vec![(LATEST.to_owned(), 200, b"not json".to_vec())]);
        assert!(matches!(
            client(&server, "0.26.0").check("0.26.0").await,
            Err(UpdateError::InvalidRelease(_))
        ));
    }

    #[tokio::test]
    async fn download_verifies_sha256() {
        let payload = b"the real release zip";
        let server = serve_release(
            "v2.0.0",
            payload,
            Some(format!("sha256:{}", sha256_hex(payload))),
        );
        let client = client(&server, "0.26.0");
        let info = client.check("0.26.0").await.unwrap();
        let dir = temp_dir("download-ok");
        let file = client.download(&info, &dir).await.unwrap();
        assert_eq!(file, dir.join("TokenCat-Windows.zip"));
        assert_eq!(fs::read(&file).unwrap(), payload);
        verify_file(&file, &sha256_hex(payload)).unwrap();
        fs::remove_dir_all(&dir).unwrap();
    }

    #[tokio::test]
    async fn download_rejects_a_checksum_mismatch_and_leaves_nothing() {
        let payload = b"tampered bytes";
        let wrong = sha256_hex(b"what the release promised");
        let server = serve_release("v2.0.0", payload, Some(format!("sha256:{wrong}")));
        let client = client(&server, "0.26.0");
        let info = client.check("0.26.0").await.unwrap();
        let dir = temp_dir("download-bad");
        match client.download(&info, &dir).await {
            Err(UpdateError::ChecksumMismatch { expected, actual }) => {
                assert_eq!(expected, wrong);
                assert_eq!(actual, sha256_hex(payload));
            }
            other => panic!("expected mismatch, got {other:?}"),
        }
        assert_eq!(
            fs::read_dir(&dir).unwrap().count(),
            0,
            "partial file removed"
        );
        fs::remove_dir_all(&dir).unwrap();
    }

    #[tokio::test]
    async fn download_without_checksum_is_refused_unless_allowed() {
        let server = serve_release("v2.0.0", b"payload", None);
        let mut client = client(&server, "0.26.0");
        let info = client.check("0.26.0").await.unwrap();
        let dir = temp_dir("download-nosum");
        assert!(matches!(
            client.download(&info, &dir).await,
            Err(UpdateError::InvalidRelease(_))
        ));
        client.config.require_checksum = false;
        assert!(client.download(&info, &dir).await.is_ok());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[tokio::test]
    async fn https_release_api_requires_an_https_asset() {
        let server = serve_release("v2.0.0", b"payload", None);
        let mut client = client(&server, "0.26.0");
        let info = client.check("0.26.0").await.unwrap();
        client.config.api_base = DEFAULT_API_BASE.into();
        client.config.require_checksum = false;
        let dir = temp_dir("download-scheme");
        assert!(matches!(
            client.download(&info, &dir).await,
            Err(UpdateError::InvalidRelease(_))
        ));
        assert_eq!(server.requests.lock().unwrap().len(), 1);
        assert!(!dir.exists());
    }

    #[test]
    fn oversized_download_removes_partial_and_preserves_previous_file() {
        let server = serve_release("v2.0.0", b"12345", None);
        let mut client = client(&server, "0.26.0");
        client.config.require_checksum = false;
        let info = client.check_blocking("0.26.0").unwrap();
        let dir = temp_dir("download-limit");
        let target = client.download_with_limit(&info, &dir, 5).unwrap();
        fs::write(&target, b"previous").unwrap();
        assert!(client.download_with_limit(&info, &dir, 4).is_err());
        assert_eq!(fs::read(target).unwrap(), b"previous");
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
        fs::remove_dir_all(dir).unwrap();
    }

    #[tokio::test]
    async fn download_refuses_unknown_asset_names() {
        let server = serve_release("v2.0.0", b"payload", None);
        let client = client(&server, "0.26.0");
        let mut info = client.check("0.26.0").await.unwrap();
        info.asset_name = Some("..\\..\\evil.exe".to_owned());
        let dir = temp_dir("download-name");
        assert!(matches!(
            client.download(&info, &dir).await,
            Err(UpdateError::InvalidRelease(_))
        ));
        info.asset_name = None;
        assert!(matches!(
            client.download(&info, &dir).await,
            Err(UpdateError::NoAsset)
        ));
    }

    /// Hits the real `/releases/latest` over native TLS. Network-dependent: `cargo test -- --ignored`.
    #[tokio::test]
    #[ignore = "talks to api.github.com"]
    async fn live_github_check() {
        let client = GithubUpdateClient::new(ClientConfig::new(Platform::Windows), "0.0.1");
        let info = client.check("0.0.1").await.unwrap();
        assert!(info.update_available, "{info:?}");
        assert_eq!(info.asset_name.as_deref(), Some("TokenCat-Windows.zip"));
        assert!(
            info.sha256.is_some(),
            "release.yml publishes a digest: {info:?}"
        );

        // The real asset: verified download, then the v0.x layout and a PE image.
        let dir = temp_dir("live");
        let archive = client.download(&info, &dir).await.unwrap();
        let payload =
            crate::apply::extract_release_zip(&archive, &dir.join("extracted"), Platform::Windows)
                .unwrap();
        crate::apply::validate_payload(&payload, info.latest_version.as_deref()).unwrap();
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn verify_digest_rules() {
        assert!(verify_digest(None, "ab").is_ok());
        assert!(verify_digest(Some("AB"), "ab").is_ok());
        assert!(matches!(
            verify_digest(Some("ab"), "cd"),
            Err(UpdateError::ChecksumMismatch { .. })
        ));
    }
}
