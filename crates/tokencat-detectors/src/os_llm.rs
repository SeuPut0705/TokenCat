//! Universal OS-level LLM activity detector.
//!
//! Every poll lists the machine's established TCP connections with their owning pids and checks each
//! remote address against [`EndpointRegistry`]: a known cloud LLM API address (from the forward-DNS cache)
//! or a local runtime port on loopback. Any process with such a connection, whether a CLI agent, a Python or
//! Node script, an IDE or an unknown app, is reported as [`OsLlmActivity`] and shown by the hub as
//! `"<process> · AI working"`. Nothing is decrypted or captured: only addresses, ports, pids and executable
//! names are read.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::io;
use std::net::SocketAddr;
use std::sync::{Arc, PoisonError, RwLock};
use std::time::{Duration, Instant};

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use tokencat_core::{
    Collector, CollectorContext, CollectorError, CollectorHealth, HubConfig, IngestEvent,
    OsLlmActivity, ProcessInfo, ProviderKind, SourceKind,
};

use crate::endpoints::{DnsCache, EndpointMatch, EndpointRegistry, HostResolver, SystemResolver};

// ---------------------------------------------------------------------------------------------------------
// Socket inspection contract
// ---------------------------------------------------------------------------------------------------------

/// One established TCP connection and the pid that owns it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TcpConnection {
    pub pid: u32,
    pub local: SocketAddr,
    pub remote: SocketAddr,
}

/// Executable name and (when known) full path of a process.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProcessDetails {
    pub name: String,
    pub exe_path: Option<String>,
}

impl ProcessDetails {
    /// Uses the file name of `exe` as the process name.
    pub fn from_exe_path(exe: String) -> Self {
        let name = exe
            .rsplit(['/', '\\'])
            .next()
            .filter(|n| !n.is_empty())
            .unwrap_or(&exe)
            .to_owned();
        Self {
            name,
            exe_path: Some(exe),
        }
    }
}

/// Lists established TCP connections and names their processes. Implementations are blocking; the
/// detector calls them off the async runtime.
pub trait SocketInspector: Send + Sync {
    fn established_connections(&self) -> io::Result<Vec<TcpConnection>>;

    /// `None` when the process exited or cannot be queried.
    fn process_details(&self, pid: u32) -> Option<ProcessDetails>;
}

/// The real inspector for this OS: Win32 TCP tables on Windows, procfs or `lsof` on Unix.
pub fn system_inspector() -> Arc<dyn SocketInspector> {
    #[cfg(windows)]
    {
        Arc::new(crate::sys::windows::WindowsSocketInspector)
    }
    #[cfg(unix)]
    {
        Arc::new(crate::sys::unix::UnixSocketInspector::default())
    }
    #[cfg(not(any(windows, unix)))]
    {
        Arc::new(UnsupportedInspector)
    }
}

#[cfg(not(any(windows, unix)))]
struct UnsupportedInspector;

#[cfg(not(any(windows, unix)))]
impl SocketInspector for UnsupportedInspector {
    fn established_connections(&self) -> io::Result<Vec<TcpConnection>> {
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "no socket inspector for this OS",
        ))
    }

    fn process_details(&self, _pid: u32) -> Option<ProcessDetails> {
        None
    }
}

// ---------------------------------------------------------------------------------------------------------
// Config
// ---------------------------------------------------------------------------------------------------------

/// Background services and browsers whose open connections do not imply an agent task.
/// Compared case-insensitively against the executable name without .exe.
pub const DEFAULT_IGNORED_PROCESSES: &[&str] = &[
    // Browsers (including macOS network helpers)
    "ego",
    "ego-browser",
    "ego helper",
    "ego-browser helper",
    "msedge",
    "microsoft edge",
    "microsoft edge helper",
    "chrome",
    "google chrome",
    "google chrome helper",
    "chromium",
    "chromium helper",
    "firefox",
    "brave",
    "brave browser",
    "brave browser helper",
    "arc",
    "arc helper",
    "safari",
    "com.apple.webkit.networking",
    // Windows
    "system",
    "idle",
    "svchost",
    "lsass",
    "services",
    "wininit",
    "csrss",
    "smss",
    "msmpeng",
    "nissrv",
    "mpdefendercoreservice",
    "searchhost",
    "searchindexer",
    "wlidsvc",
    "backgroundtaskhost",
    "runtimebroker",
    "smartscreen",
    "compattelrunner",
    // Google background clients: Google APIs share front-end addresses, so their ordinary traffic lands on
    // the same IPs as generativelanguage/aiplatform.googleapis.com.
    "googledrivefs",
    "googleupdate",
    "googleupdater",
    "googlecrashhandler",
    "googlecrashhandler64",
    // macOS
    "mdnsresponder",
    "trustd",
    "nsurlsessiond",
    "networkserviceproxy",
    "apsd",
    "syspolicyd",
    "rapportd",
    "cloudd",
    // Linux
    "systemd",
    "systemd-resolved",
    "systemd-timesyncd",
    "dnsmasq",
    "networkmanager",
    "avahi-daemon",
    // TokenCat itself (helpers and other instances)
    "tokencat",
    "tokencat-daemon",
];

/// Detector settings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OsLlmDetectorConfig {
    /// How often the socket table is read.
    pub poll_interval: Duration,
    /// How often the LLM host names are resolved again.
    pub dns_refresh_interval: Duration,
    /// An unchanged active process is re-announced this often so the hub keeps it busy; changes (new
    /// process, new endpoint, closed connection) are reported on the next poll.
    pub reemit_interval: Duration,
    pub heartbeat_interval: Duration,
    /// Lowercase executable names (without `.exe`) never reported.
    pub ignored_processes: BTreeSet<String>,
    /// The detector's own pid, always ignored.
    pub self_pid: u32,
    /// Report processes whose executable name cannot be read (shown as `pid <n>`). Off by default: without
    /// admin rights these are services and other users' processes, not the user's AI tools.
    pub report_unnamed_processes: bool,
}

impl Default for OsLlmDetectorConfig {
    fn default() -> Self {
        Self {
            poll_interval: Duration::from_secs(2),
            dns_refresh_interval: Duration::from_secs(5 * 60),
            reemit_interval: Duration::from_secs(30),
            heartbeat_interval: Duration::from_secs(15),
            ignored_processes: DEFAULT_IGNORED_PROCESSES
                .iter()
                .map(|s| (*s).to_owned())
                .collect(),
            self_pid: std::process::id(),
            report_unnamed_processes: false,
        }
    }
}

impl OsLlmDetectorConfig {
    /// Adds names to the ignore list (normalized like [`ProcessInfo::short_name`], lowercased).
    pub fn ignore_processes<I, S>(mut self, names: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        for name in names {
            let key = process_key(name.as_ref());
            if !key.is_empty() {
                self.ignored_processes.insert(key);
            }
        }
        self
    }

    fn is_ignored(&self, process: &ProcessInfo) -> bool {
        self.ignored_processes
            .contains(&process.short_name().to_lowercase())
    }
}

fn process_key(name: &str) -> String {
    ProcessInfo::native(0, name).short_name().to_lowercase()
}

/// Provider guessed from a well-known agent executable name.
pub fn provider_from_process_name(short_name: &str) -> Option<ProviderKind> {
    ProviderKind::from_process_name(short_name)
}

// ---------------------------------------------------------------------------------------------------------
// Scan state (synchronous core)
// ---------------------------------------------------------------------------------------------------------

#[derive(Debug, Clone)]
struct ActiveProcess {
    process: ProcessInfo,
    endpoint: String,
    provider_hint: Option<ProviderKind>,
    last_emitted: Instant,
}

/// Tracks which processes currently talk to an LLM endpoint and turns each poll into activity changes.
#[derive(Debug, Default)]
pub struct DetectorState {
    active: HashMap<u32, ActiveProcess>,
}

impl DetectorState {
    /// Number of processes currently considered active.
    pub fn active_count(&self) -> usize {
        self.active.len()
    }

    /// Compares one poll's connections with the previous poll and returns the activity to report:
    /// `active: true` for new processes, changed endpoints and due re-announcements; `active: false` for
    /// processes whose LLM connections closed (or whose pid now belongs to another executable).
    #[allow(clippy::too_many_arguments)]
    pub fn scan(
        &mut self,
        connections: &[TcpConnection],
        registry: &EndpointRegistry,
        dns: &DnsCache,
        inspector: &dyn SocketInspector,
        config: &OsLlmDetectorConfig,
        now: Instant,
        observed_at: DateTime<Utc>,
    ) -> Vec<OsLlmActivity> {
        // Best match per pid; BTreeMap keeps the output order deterministic.
        let mut matches: BTreeMap<u32, EndpointMatch> = BTreeMap::new();
        for conn in connections {
            if conn.pid == 0 || conn.pid == config.self_pid {
                continue;
            }
            let Some(m) = registry.classify(dns, conn.remote) else {
                continue;
            };
            matches
                .entry(conn.pid)
                .and_modify(|best| {
                    // Prefer cloud hosts over local ports, then the alphabetically first host.
                    if (m.local, &m.endpoint) < (best.local, &best.endpoint) {
                        *best = m.clone();
                    }
                })
                .or_insert(m);
        }

        let mut events = Vec::new();
        let mut seen = BTreeSet::new();
        for (pid, m) in matches {
            let details = inspector.process_details(pid);
            if details.is_none() && !config.report_unnamed_processes {
                continue;
            }
            let process = ProcessInfo {
                pid: Some(pid),
                name: details
                    .as_ref()
                    .map_or_else(|| format!("pid {pid}"), |d| d.name.clone()),
                exe_path: details.and_then(|d| d.exe_path),
                host_env: Default::default(),
            };
            if config.is_ignored(&process) {
                continue;
            }
            seen.insert(pid);
            let provider_hint = m
                .provider_hint
                .clone()
                .or_else(|| provider_from_process_name(&process.short_name()));

            if let Some(prev) = self.active.get(&pid) {
                if prev.process.name != process.name {
                    // The pid was reused by another executable: close the old one first.
                    events.push(activity(
                        &prev.process,
                        &prev.endpoint,
                        prev.provider_hint.clone(),
                        false,
                        observed_at,
                    ));
                } else if prev.endpoint == m.endpoint
                    && now.saturating_duration_since(prev.last_emitted) < config.reemit_interval
                {
                    continue;
                }
            }
            events.push(activity(
                &process,
                &m.endpoint,
                provider_hint.clone(),
                true,
                observed_at,
            ));
            self.active.insert(
                pid,
                ActiveProcess {
                    process,
                    endpoint: m.endpoint,
                    provider_hint,
                    last_emitted: now,
                },
            );
        }

        let closed: Vec<u32> = self
            .active
            .keys()
            .filter(|pid| !seen.contains(pid))
            .copied()
            .collect();
        for pid in closed {
            if let Some(prev) = self.active.remove(&pid) {
                events.push(activity(
                    &prev.process,
                    &prev.endpoint,
                    prev.provider_hint,
                    false,
                    observed_at,
                ));
            }
        }
        events
    }
}

fn activity(
    process: &ProcessInfo,
    endpoint: &str,
    provider_hint: Option<ProviderKind>,
    active: bool,
    observed_at: DateTime<Utc>,
) -> OsLlmActivity {
    OsLlmActivity {
        process: process.clone(),
        remote_endpoint: Some(endpoint.to_owned()),
        provider_hint,
        active,
        observed_at,
    }
}

// ---------------------------------------------------------------------------------------------------------
// Collector
// ---------------------------------------------------------------------------------------------------------

/// The OS-level LLM connection detector, run by the daemon as a [`Collector`].
pub struct OsLlmDetector {
    config: OsLlmDetectorConfig,
    registry: Arc<EndpointRegistry>,
    inspector: Arc<dyn SocketInspector>,
    resolver: Arc<dyn HostResolver>,
}

impl std::fmt::Debug for OsLlmDetector {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("OsLlmDetector")
            .field("config", &self.config)
            .field("registry", &self.registry)
            .finish_non_exhaustive()
    }
}

impl Default for OsLlmDetector {
    fn default() -> Self {
        Self::new(OsLlmDetectorConfig::default())
    }
}

impl OsLlmDetector {
    /// Collector name in [`CollectorHealth::name`].
    pub const NAME: &'static str = "os-llm-detector";

    /// The production detector: real socket inspector, system DNS and the built-in endpoint list.
    pub fn new(config: OsLlmDetectorConfig) -> Self {
        Self::with_parts(
            config,
            EndpointRegistry::default(),
            system_inspector(),
            Arc::new(SystemResolver),
        )
    }

    /// A detector with injected parts (tests, extra endpoints).
    pub fn with_parts(
        config: OsLlmDetectorConfig,
        registry: EndpointRegistry,
        inspector: Arc<dyn SocketInspector>,
        resolver: Arc<dyn HostResolver>,
    ) -> Self {
        Self {
            config,
            registry: Arc::new(registry),
            inspector,
            resolver,
        }
    }

    pub fn config(&self) -> &OsLlmDetectorConfig {
        &self.config
    }

    pub fn registry(&self) -> &EndpointRegistry {
        &self.registry
    }

    /// Resolves the LLM hosts every `dns_refresh_interval` until `stop` fires.
    async fn dns_loop(
        registry: Arc<EndpointRegistry>,
        resolver: Arc<dyn HostResolver>,
        dns: Arc<RwLock<DnsCache>>,
        interval: Duration,
        stop: tokio_util::sync::CancellationToken,
    ) {
        loop {
            let mut cache = dns.read().unwrap_or_else(PoisonError::into_inner).clone();
            let (registry2, resolver2) = (registry.clone(), resolver.clone());
            let job = tokio::task::spawn_blocking(move || {
                let stats = cache.refresh(&registry2, resolver2.as_ref(), Instant::now());
                (cache, stats)
            });
            tokio::select! {
                _ = stop.cancelled() => return,
                joined = job => match joined {
                    Ok((cache, stats)) => {
                        tracing::debug!(?stats, "LLM endpoint DNS cache refreshed");
                        *dns.write().unwrap_or_else(PoisonError::into_inner) = cache;
                    }
                    Err(err) => tracing::warn!(%err, "LLM endpoint DNS refresh panicked"),
                },
            }
            tokio::select! {
                _ = stop.cancelled() => return,
                _ = tokio::time::sleep(interval) => {}
            }
        }
    }
}

#[async_trait]
impl Collector for OsLlmDetector {
    fn name(&self) -> &str {
        Self::NAME
    }

    fn source_kind(&self) -> SourceKind {
        SourceKind::OsNetworkDetector
    }

    fn enabled(&self, config: &HubConfig) -> bool {
        config.enable_os_detector
    }

    async fn run(&self, ctx: CollectorContext) -> Result<(), CollectorError> {
        let dns = Arc::new(RwLock::new(DnsCache::default()));
        let dns_stop = ctx.shutdown.child_token();
        let dns_task = tokio::spawn(Self::dns_loop(
            self.registry.clone(),
            self.resolver.clone(),
            dns.clone(),
            self.config.dns_refresh_interval,
            dns_stop.clone(),
        ));
        let result = self.poll_loop(&ctx, &dns).await;
        dns_stop.cancel();
        let _ = dns_task.await;
        result
    }
}

impl OsLlmDetector {
    async fn poll_loop(
        &self,
        ctx: &CollectorContext,
        dns: &Arc<RwLock<DnsCache>>,
    ) -> Result<(), CollectorError> {
        let mut state = DetectorState::default();
        let mut events_ingested: u64 = 0;
        let mut last_heartbeat: Option<(Instant, bool)> = None;
        let mut ticker = tokio::time::interval(self.config.poll_interval);
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);

        loop {
            tokio::select! {
                _ = ctx.shutdown.cancelled() => return Ok(()),
                _ = ticker.tick() => {}
            }

            let inspector = self.inspector.clone();
            let registry = self.registry.clone();
            let dns = dns.clone();
            let config = self.config.clone();
            let job = tokio::task::spawn_blocking(move || {
                let scan = inspector.established_connections().map(|conns| {
                    let dns = dns.read().unwrap_or_else(PoisonError::into_inner);
                    let events = state.scan(
                        &conns,
                        &registry,
                        &dns,
                        inspector.as_ref(),
                        &config,
                        Instant::now(),
                        Utc::now(),
                    );
                    (
                        events,
                        dns.snapshot().values().map(|ips| ips.len()).sum::<usize>(),
                    )
                });
                (state, scan)
            });
            let joined = tokio::select! {
                _ = ctx.shutdown.cancelled() => return Ok(()),
                joined = job => joined,
            };
            let (returned_state, scan) = joined
                .map_err(|e| CollectorError::Other(format!("socket scan task failed: {e}")))?;
            state = returned_state;

            let (healthy, detail) = match scan {
                Ok((events, known_addresses)) => {
                    for event in events {
                        ctx.emit(IngestEvent::OsLlmActivity(event)).await?;
                        events_ingested += 1;
                    }
                    (
                        true,
                        format!(
                            "{} active process(es), {known_addresses} LLM address(es) known",
                            state.active_count()
                        ),
                    )
                }
                Err(err) => {
                    tracing::debug!(%err, "socket table unavailable");
                    (
                        false,
                        format!("socket table unavailable ({:?})", err.kind()),
                    )
                }
            };

            let now = Instant::now();
            let due = last_heartbeat.is_none_or(|(at, was_healthy)| {
                was_healthy != healthy
                    || now.saturating_duration_since(at) >= self.config.heartbeat_interval
            });
            if due {
                last_heartbeat = Some((now, healthy));
                ctx.emit(IngestEvent::CollectorHeartbeat(CollectorHealth {
                    name: Self::NAME.to_owned(),
                    enabled: true,
                    healthy,
                    last_heartbeat: Some(Utc::now()),
                    detail: Some(detail),
                    events_ingested,
                }))
                .await?;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::net::{IpAddr, Ipv4Addr};
    use std::sync::Mutex;

    use tokio::sync::mpsc;
    use tokio_util::sync::CancellationToken;

    use super::*;

    const ANTHROPIC_IP: IpAddr = IpAddr::V4(Ipv4Addr::new(160, 79, 104, 10));
    const GITHUB_IP: IpAddr = IpAddr::V4(Ipv4Addr::new(140, 82, 112, 3));
    const SELF_PID: u32 = 999;

    #[derive(Default)]
    struct MockInspector {
        conns: Mutex<Vec<TcpConnection>>,
        names: BTreeMap<u32, &'static str>,
    }

    impl MockInspector {
        fn set(&self, conns: Vec<TcpConnection>) {
            *self.conns.lock().unwrap() = conns;
        }
    }

    impl SocketInspector for MockInspector {
        fn established_connections(&self) -> io::Result<Vec<TcpConnection>> {
            Ok(self.conns.lock().unwrap().clone())
        }

        fn process_details(&self, pid: u32) -> Option<ProcessDetails> {
            self.names
                .get(&pid)
                .map(|n| ProcessDetails::from_exe_path((*n).to_owned()))
        }
    }

    struct MockDns;

    impl HostResolver for MockDns {
        fn resolve(&self, host: &str) -> io::Result<Vec<IpAddr>> {
            match host {
                "api.anthropic.com" => Ok(vec![ANTHROPIC_IP]),
                _ => Err(io::Error::new(io::ErrorKind::NotFound, "nx")),
            }
        }
    }

    fn conn(pid: u32, remote: IpAddr, port: u16) -> TcpConnection {
        TcpConnection {
            pid,
            local: SocketAddr::new(IpAddr::V4(Ipv4Addr::new(10, 0, 0, 2)), 50_000),
            remote: SocketAddr::new(remote, port),
        }
    }

    fn loopback(pid: u32, port: u16) -> TcpConnection {
        conn(pid, IpAddr::V4(Ipv4Addr::LOCALHOST), port)
    }

    fn inspector() -> MockInspector {
        MockInspector {
            conns: Mutex::new(Vec::new()),
            names: BTreeMap::from([
                (10, r"C:\Users\me\AppData\Local\Programs\Python\python.exe"),
                (11, "/usr/local/bin/node"),
                (12, r"C:\Program Files\Svc\svchost.exe"),
                (13, "/opt/my-ai-app/my-ai-app"),
                (14, "/usr/bin/claude"),
                (SELF_PID, "/opt/tokencat/tokencat-daemon"),
            ]),
        }
    }

    fn config() -> OsLlmDetectorConfig {
        OsLlmDetectorConfig {
            self_pid: SELF_PID,
            ..OsLlmDetectorConfig::default()
        }
    }

    fn dns() -> DnsCache {
        let mut dns = DnsCache::default();
        dns.insert("api.anthropic.com", [ANTHROPIC_IP], Instant::now());
        dns
    }

    #[test]
    fn web_browsers_do_not_become_agent_sessions() {
        let names = [
            "Ego.Exe",
            "ego-browser.exe",
            "msedge.exe",
            "chrome.EXE",
            "firefox",
            "Brave",
            "Arc",
            "Safari",
            "Google Chrome Helper",
            "Brave Browser Helper",
            "/Applications/Microsoft Edge",
            "com.apple.WebKit.Networking",
            "cursor",
            "python",
            "node",
            "agy",
            "pi",
            "custom-client",
        ];
        let insp = MockInspector {
            names: (1..).zip(names).collect(),
            ..MockInspector::default()
        };
        let conns: Vec<_> = insp
            .names
            .keys()
            .map(|pid| conn(*pid, ANTHROPIC_IP, 443))
            .collect();
        let events = DetectorState::default().scan(
            &conns,
            &EndpointRegistry::default(),
            &dns(),
            &insp,
            &config(),
            Instant::now(),
            Utc::now(),
        );
        assert_eq!(
            events
                .iter()
                .map(|e| e.process.name.as_str())
                .collect::<Vec<_>>(),
            ["cursor", "python", "node", "agy", "pi", "custom-client"]
        );
        assert_eq!(events[4].provider_hint, Some(ProviderKind::Omp));
    }

    #[test]
    fn scan_reports_llm_clients_only() {
        let insp = inspector();
        let registry = EndpointRegistry::default();
        let dns = dns();
        let cfg = config();
        let mut state = DetectorState::default();
        let conns = vec![
            conn(10, ANTHROPIC_IP, 443),       // python script -> Anthropic
            conn(10, GITHUB_IP, 443),          // same script, non-LLM traffic
            loopback(11, 11434),               // node -> Ollama
            conn(12, ANTHROPIC_IP, 443),       // ignored system daemon
            conn(13, GITHUB_IP, 443),          // non-LLM only
            conn(SELF_PID, ANTHROPIC_IP, 443), // TokenCat itself
            loopback(14, 8080),                // loopback, non-LLM port
            conn(0, ANTHROPIC_IP, 443),        // kernel / idle
        ];
        let t0 = Instant::now();
        let events = state.scan(&conns, &registry, &dns, &insp, &cfg, t0, Utc::now());
        assert_eq!(events.len(), 2, "{events:#?}");

        assert_eq!(events[0].process.pid, Some(10));
        assert_eq!(events[0].process.short_name(), "python");
        assert_eq!(
            events[0].remote_endpoint.as_deref(),
            Some("api.anthropic.com")
        );
        assert_eq!(events[0].provider_hint, None);
        assert!(events[0].active);

        assert_eq!(events[1].process.short_name(), "node");
        assert_eq!(events[1].remote_endpoint.as_deref(), Some("localhost"));
        assert_eq!(events[1].provider_hint, Some(ProviderKind::Ollama));

        // Unchanged within the re-emit interval: nothing new.
        let again = state.scan(
            &conns,
            &registry,
            &dns,
            &insp,
            &cfg,
            t0 + Duration::from_secs(2),
            Utc::now(),
        );
        assert!(again.is_empty());
        // After the interval: re-announced.
        let later = state.scan(
            &conns,
            &registry,
            &dns,
            &insp,
            &cfg,
            t0 + Duration::from_secs(31),
            Utc::now(),
        );
        assert_eq!(later.len(), 2);
        assert!(later.iter().all(|e| e.active));

        // Python closes its Anthropic connection: reported inactive once.
        let conns2 = vec![loopback(11, 11434)];
        let closed = state.scan(
            &conns2,
            &registry,
            &dns,
            &insp,
            &cfg,
            t0 + Duration::from_secs(33),
            Utc::now(),
        );
        assert_eq!(closed.len(), 1);
        assert_eq!(closed[0].process.pid, Some(10));
        assert!(!closed[0].active);
        assert_eq!(state.active_count(), 1);
    }

    #[test]
    fn known_agent_names_hint_provider_and_unnamed_pids_are_opt_in() {
        let insp = inspector();
        let conns = [conn(14, ANTHROPIC_IP, 443), conn(4242, ANTHROPIC_IP, 443)];
        let scan = |cfg: &OsLlmDetectorConfig| {
            DetectorState::default().scan(
                &conns,
                &EndpointRegistry::default(),
                &dns(),
                &insp,
                cfg,
                Instant::now(),
                Utc::now(),
            )
        };
        let events = scan(&config());
        assert_eq!(events.len(), 1, "unnamed pid skipped by default");
        assert_eq!(events[0].provider_hint, Some(ProviderKind::ClaudeCode));

        let events = scan(&OsLlmDetectorConfig {
            report_unnamed_processes: true,
            ..config()
        });
        assert_eq!(events[1].process.short_name(), "pid 4242");
    }

    #[test]
    fn custom_ignore_list_and_self_pid() {
        let insp = inspector();
        let cfg = config().ignore_processes(["My-AI-App.exe"]);
        let mut state = DetectorState::default();
        let events = state.scan(
            &[
                conn(13, ANTHROPIC_IP, 443),
                conn(SELF_PID, ANTHROPIC_IP, 443),
            ],
            &EndpointRegistry::default(),
            &dns(),
            &insp,
            &cfg,
            Instant::now(),
            Utc::now(),
        );
        assert!(events.is_empty());
    }

    #[test]
    fn pid_reuse_closes_previous_process() {
        let mut insp = inspector();
        let registry = EndpointRegistry::default();
        let dns = dns();
        let cfg = config();
        let mut state = DetectorState::default();
        let t0 = Instant::now();
        state.scan(
            &[conn(10, ANTHROPIC_IP, 443)],
            &registry,
            &dns,
            &insp,
            &cfg,
            t0,
            Utc::now(),
        );
        insp.names.insert(10, "/usr/bin/codex");
        let events = state.scan(
            &[conn(10, ANTHROPIC_IP, 443)],
            &registry,
            &dns,
            &insp,
            &cfg,
            t0,
            Utc::now(),
        );
        assert_eq!(events.len(), 2);
        assert!(!events[0].active && events[0].process.short_name() == "python");
        assert!(events[1].active && events[1].provider_hint == Some(ProviderKind::Codex));
    }

    #[tokio::test]
    async fn collector_emits_activity_and_heartbeat() {
        let insp = Arc::new(inspector());
        insp.set(vec![conn(13, ANTHROPIC_IP, 443), loopback(11, 1234)]);
        let detector = OsLlmDetector::with_parts(
            OsLlmDetectorConfig {
                poll_interval: Duration::from_millis(20),
                heartbeat_interval: Duration::from_secs(60),
                ..config()
            },
            EndpointRegistry::default(),
            insp.clone(),
            Arc::new(MockDns),
        );
        assert_eq!(detector.name(), OsLlmDetector::NAME);
        assert_eq!(detector.source_kind(), SourceKind::OsNetworkDetector);
        assert!(detector.enabled(&HubConfig::default()));
        assert!(!detector.enabled(&HubConfig {
            enable_os_detector: false,
            ..HubConfig::default()
        }));

        let (tx, mut rx) = mpsc::channel(64);
        let shutdown = CancellationToken::new();
        let ctx = CollectorContext {
            events: tx,
            shutdown: shutdown.clone(),
            config: Arc::new(HubConfig::default()),
        };
        let task = tokio::spawn(async move { detector.run(ctx).await });

        let mut heartbeat = None;
        let mut cloud = None;
        let mut local = None;
        let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
        while heartbeat.is_none() || cloud.is_none() || local.is_none() {
            let event = tokio::time::timeout_at(deadline, rx.recv())
                .await
                .expect("detector events within 5s")
                .expect("channel open");
            match event {
                IngestEvent::CollectorHeartbeat(h) => heartbeat = Some(h),
                IngestEvent::OsLlmActivity(a)
                    if a.remote_endpoint.as_deref() == Some("localhost") =>
                {
                    local = Some(a)
                }
                IngestEvent::OsLlmActivity(a) => cloud = Some(a),
                other => panic!("unexpected event {other:?}"),
            }
        }
        let cloud = cloud.unwrap();
        assert_eq!(cloud.process.short_name(), "my-ai-app");
        assert_eq!(cloud.remote_endpoint.as_deref(), Some("api.anthropic.com"));
        assert!(cloud.active);
        assert_eq!(local.unwrap().provider_hint, Some(ProviderKind::LmStudio));
        let heartbeat = heartbeat.unwrap();
        assert_eq!(heartbeat.name, OsLlmDetector::NAME);
        assert!(heartbeat.healthy);

        // Connections close: inactive events follow.
        insp.set(Vec::new());
        let mut closed = 0;
        while closed < 2 {
            let event = tokio::time::timeout_at(deadline, rx.recv())
                .await
                .unwrap()
                .unwrap();
            if let IngestEvent::OsLlmActivity(a) = event {
                assert!(!a.active);
                closed += 1;
            }
        }

        shutdown.cancel();
        task.await.unwrap().unwrap();
    }

    #[tokio::test]
    async fn collector_survives_inspector_errors() {
        struct Failing;
        impl SocketInspector for Failing {
            fn established_connections(&self) -> io::Result<Vec<TcpConnection>> {
                Err(io::Error::new(io::ErrorKind::PermissionDenied, "nope"))
            }
            fn process_details(&self, _pid: u32) -> Option<ProcessDetails> {
                None
            }
        }
        let detector = OsLlmDetector::with_parts(
            OsLlmDetectorConfig {
                poll_interval: Duration::from_millis(10),
                ..config()
            },
            EndpointRegistry::default(),
            Arc::new(Failing),
            Arc::new(MockDns),
        );
        let (tx, mut rx) = mpsc::channel(8);
        let shutdown = CancellationToken::new();
        let ctx = CollectorContext {
            events: tx,
            shutdown: shutdown.clone(),
            config: Arc::new(HubConfig::default()),
        };
        let task = tokio::spawn(async move { detector.run(ctx).await });
        match tokio::time::timeout(Duration::from_secs(5), rx.recv())
            .await
            .unwrap()
            .unwrap()
        {
            IngestEvent::CollectorHeartbeat(h) => {
                assert!(!h.healthy);
                assert!(h.detail.unwrap().contains("PermissionDenied"));
            }
            other => panic!("unexpected {other:?}"),
        }
        // Keeps polling after the failure instead of returning an error.
        tokio::time::sleep(Duration::from_millis(50)).await;
        assert!(!task.is_finished());
        shutdown.cancel();
        task.await.unwrap().unwrap();
    }
}

/// Live smoke check against the real socket table and DNS: `cargo test -p tokencat-detectors -- --ignored
/// --nocapture live_scan`. Prints which local processes currently talk to an LLM endpoint.
#[cfg(test)]
mod live {
    use super::*;

    #[test]
    #[ignore = "reads the host's real connections and DNS"]
    fn live_scan() {
        let registry = EndpointRegistry::default();
        let mut dns = DnsCache::default();
        let stats = dns.refresh(&registry, &SystemResolver, Instant::now());
        println!("dns: {stats:?}");
        let inspector = system_inspector();
        let conns = inspector.established_connections().expect("socket table");
        println!("established connections: {}", conns.len());
        let mut state = DetectorState::default();
        let events = state.scan(
            &conns,
            &registry,
            &dns,
            inspector.as_ref(),
            &OsLlmDetectorConfig::default(),
            Instant::now(),
            Utc::now(),
        );
        for e in &events {
            println!(
                "{} · AI working  pid={:?} endpoint={:?} hint={:?}",
                e.process.short_name(),
                e.process.pid,
                e.remote_endpoint,
                e.provider_hint
            );
        }
    }
}
