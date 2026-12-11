//! Known LLM API endpoints and a forward-DNS cache of their addresses.
//!
//! Detection is metadata-only: TokenCat resolves the well-known API host names itself and compares the
//! remote address of each established TCP connection against the result. There is no packet capture, no
//! TLS interception and no need for admin rights.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::io;
use std::net::{IpAddr, SocketAddr, ToSocketAddrs};
use std::time::{Duration, Instant};

use tokencat_core::ProviderKind;

/// Cloud LLM API hosts recognized out of the box.
pub const KNOWN_LLM_HOSTS: &[&str] = &[
    "api.anthropic.com",
    "api.openai.com",
    "chatgpt.com",
    "generativelanguage.googleapis.com",
    "aiplatform.googleapis.com",
    "openrouter.ai",
    "api.x.ai",
    "api.deepseek.com",
    "api.groq.com",
    "api.mistral.ai",
    "api.together.xyz",
    "api.fireworks.ai",
    "api.cohere.com",
    "api.perplexity.ai",
];

/// A loopback port where a local LLM runtime usually listens.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalLlmPort {
    pub port: u16,
    /// Short runtime name, used only for logs.
    pub name: &'static str,
    pub provider: Option<ProviderKind>,
}

/// Local runtimes recognized out of the box: Ollama, LM Studio and a local OpenAI-compatible server.
pub fn default_local_ports() -> Vec<LocalLlmPort> {
    vec![
        LocalLlmPort {
            port: 11434,
            name: "ollama",
            provider: Some(ProviderKind::Ollama),
        },
        LocalLlmPort {
            port: 1234,
            name: "lm-studio",
            provider: Some(ProviderKind::LmStudio),
        },
        LocalLlmPort {
            port: 11435,
            name: "openai-compatible",
            provider: None,
        },
    ]
}

/// What a remote address was recognized as.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EndpointMatch {
    /// Bare host name (`api.anthropic.com`) or `localhost` for local runtimes.
    pub endpoint: String,
    pub provider_hint: Option<ProviderKind>,
    /// True for a loopback local runtime.
    pub local: bool,
}

/// The set of endpoints the detector looks for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EndpointRegistry {
    cloud_hosts: Vec<String>,
    local_ports: Vec<LocalLlmPort>,
}

impl Default for EndpointRegistry {
    fn default() -> Self {
        Self {
            cloud_hosts: KNOWN_LLM_HOSTS.iter().map(|h| (*h).to_owned()).collect(),
            local_ports: default_local_ports(),
        }
    }
}

impl EndpointRegistry {
    /// A registry with exactly these hosts and ports.
    pub fn new(
        cloud_hosts: impl IntoIterator<Item = String>,
        local_ports: Vec<LocalLlmPort>,
    ) -> Self {
        let mut registry = Self {
            cloud_hosts: Vec::new(),
            local_ports,
        };
        registry.add_hosts(cloud_hosts);
        registry
    }

    /// Adds hosts (sanitized to bare lowercase host names; duplicates and invalid entries are skipped).
    pub fn add_hosts(&mut self, hosts: impl IntoIterator<Item = String>) {
        for host in hosts {
            if let Some(host) = tokencat_core::sanitize_endpoint(&host)
                && !self.cloud_hosts.contains(&host)
            {
                self.cloud_hosts.push(host);
            }
        }
    }

    pub fn cloud_hosts(&self) -> &[String] {
        &self.cloud_hosts
    }

    pub fn local_ports(&self) -> &[LocalLlmPort] {
        &self.local_ports
    }

    /// Recognizes `remote` as a local runtime port on loopback or as an address of a known cloud host.
    pub fn classify(&self, dns: &DnsCache, remote: SocketAddr) -> Option<EndpointMatch> {
        let ip = remote.ip().to_canonical();
        if ip.is_unspecified() || remote.port() == 0 {
            return None;
        }
        if ip.is_loopback() {
            return self
                .local_ports
                .iter()
                .find(|p| p.port == remote.port())
                .map(|p| EndpointMatch {
                    endpoint: "localhost".to_owned(),
                    provider_hint: p.provider.clone(),
                    local: true,
                });
        }
        dns.host_for(ip).map(|host| EndpointMatch {
            endpoint: host.to_owned(),
            provider_hint: None,
            local: false,
        })
    }
}

// ---------------------------------------------------------------------------------------------------------
// DNS
// ---------------------------------------------------------------------------------------------------------

/// Forward DNS lookup. Mock it in tests; use [`SystemResolver`] in production.
pub trait HostResolver: Send + Sync {
    fn resolve(&self, host: &str) -> io::Result<Vec<IpAddr>>;
}

/// The OS resolver (`getaddrinfo`). Blocking: call it off the async runtime.
#[derive(Debug, Clone, Copy, Default)]
pub struct SystemResolver;

impl HostResolver for SystemResolver {
    fn resolve(&self, host: &str) -> io::Result<Vec<IpAddr>> {
        Ok((host, 443).to_socket_addrs()?.map(|a| a.ip()).collect())
    }
}

/// Outcome of one [`DnsCache::refresh`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct RefreshStats {
    pub resolved_hosts: usize,
    pub failed_hosts: usize,
    pub addresses: usize,
}

/// Known cloud host → addresses, plus the reverse index the detector uses.
///
/// CDN-fronted APIs rotate addresses, and clients keep connections to older ones open, so an address stays
/// cached for `retention` after it was last returned by DNS instead of being dropped on the next refresh.
#[derive(Debug, Clone)]
pub struct DnsCache {
    retention: Duration,
    hosts: BTreeMap<String, HashMap<IpAddr, Instant>>,
    by_ip: HashMap<IpAddr, String>,
}

impl Default for DnsCache {
    fn default() -> Self {
        Self::new(Duration::from_secs(30 * 60))
    }
}

impl DnsCache {
    pub fn new(retention: Duration) -> Self {
        Self {
            retention,
            hosts: BTreeMap::new(),
            by_ip: HashMap::new(),
        }
    }

    /// Resolves every cloud host of `registry`. A failed lookup keeps that host's previous addresses until
    /// they age out.
    pub fn refresh(
        &mut self,
        registry: &EndpointRegistry,
        resolver: &dyn HostResolver,
        now: Instant,
    ) -> RefreshStats {
        let mut stats = RefreshStats::default();
        for host in registry.cloud_hosts() {
            match resolver.resolve(host) {
                Ok(ips) if !ips.is_empty() => {
                    stats.resolved_hosts += 1;
                    let entry = self.hosts.entry(host.clone()).or_default();
                    for ip in ips {
                        entry.insert(ip.to_canonical(), now);
                    }
                }
                Ok(_) => stats.failed_hosts += 1,
                Err(err) => {
                    stats.failed_hosts += 1;
                    tracing::debug!(%host, %err, "LLM host lookup failed");
                }
            }
        }
        let retention = self.retention;
        self.hosts.retain(|host, ips| {
            ips.retain(|_, seen| now.saturating_duration_since(*seen) <= retention);
            !ips.is_empty() && registry.cloud_hosts().contains(host)
        });
        self.rebuild_index();
        stats.addresses = self.by_ip.len();
        stats
    }

    /// Inserts addresses directly (for tests and for hosts learned elsewhere).
    pub fn insert(&mut self, host: &str, ips: impl IntoIterator<Item = IpAddr>, now: Instant) {
        let entry = self.hosts.entry(host.to_owned()).or_default();
        for ip in ips {
            entry.insert(ip.to_canonical(), now);
        }
        self.rebuild_index();
    }

    fn rebuild_index(&mut self) {
        self.by_ip.clear();
        // BTreeMap order makes the winner deterministic when hosts share an address.
        for (host, ips) in &self.hosts {
            for ip in ips.keys() {
                self.by_ip.entry(*ip).or_insert_with(|| host.clone());
            }
        }
    }

    /// The known host behind `ip`, if any.
    pub fn host_for(&self, ip: IpAddr) -> Option<&str> {
        self.by_ip.get(&ip.to_canonical()).map(String::as_str)
    }

    /// Current addresses of `host`.
    pub fn ips_for(&self, host: &str) -> HashSet<IpAddr> {
        self.hosts
            .get(host)
            .map(|ips| ips.keys().copied().collect())
            .unwrap_or_default()
    }

    /// Host → addresses snapshot.
    pub fn snapshot(&self) -> BTreeMap<String, HashSet<IpAddr>> {
        self.hosts
            .iter()
            .map(|(h, ips)| (h.clone(), ips.keys().copied().collect()))
            .collect()
    }

    pub fn is_empty(&self) -> bool {
        self.by_ip.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use std::net::{Ipv4Addr, Ipv6Addr};

    use super::*;

    struct FakeDns(BTreeMap<&'static str, Vec<IpAddr>>);

    impl HostResolver for FakeDns {
        fn resolve(&self, host: &str) -> io::Result<Vec<IpAddr>> {
            self.0
                .get(host)
                .cloned()
                .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "nx"))
        }
    }

    fn v4(a: u8, b: u8, c: u8, d: u8) -> IpAddr {
        IpAddr::V4(Ipv4Addr::new(a, b, c, d))
    }

    #[test]
    fn cloud_ip_matches_known_host() {
        let registry = EndpointRegistry::default();
        let mut dns = DnsCache::default();
        let now = Instant::now();
        let stats = dns.refresh(
            &registry,
            &FakeDns(BTreeMap::from([
                ("api.anthropic.com", vec![v4(160, 79, 104, 10)]),
                ("api.openai.com", vec![v4(162, 159, 140, 245)]),
            ])),
            now,
        );
        assert_eq!(stats.resolved_hosts, 2);
        assert_eq!(stats.failed_hosts, KNOWN_LLM_HOSTS.len() - 2);
        assert!(
            dns.ips_for("api.anthropic.com")
                .contains(&v4(160, 79, 104, 10))
        );

        let m = registry
            .classify(&dns, SocketAddr::new(v4(160, 79, 104, 10), 443))
            .unwrap();
        assert_eq!(m.endpoint, "api.anthropic.com");
        assert!(!m.local);

        // IPv4-mapped IPv6 (dual-stack sockets) matches too.
        let mapped = IpAddr::V6(Ipv4Addr::new(162, 159, 140, 245).to_ipv6_mapped());
        assert_eq!(
            registry
                .classify(&dns, SocketAddr::new(mapped, 443))
                .unwrap()
                .endpoint,
            "api.openai.com"
        );
    }

    #[test]
    fn non_llm_traffic_is_ignored() {
        let registry = EndpointRegistry::default();
        let mut dns = DnsCache::default();
        dns.insert("api.anthropic.com", [v4(160, 79, 104, 10)], Instant::now());
        assert_eq!(
            registry.classify(&dns, SocketAddr::new(v4(140, 82, 112, 3), 443)),
            None
        );
        // Loopback on a non-LLM port.
        assert_eq!(
            registry.classify(&dns, SocketAddr::new(v4(127, 0, 0, 1), 8080)),
            None
        );
        assert_eq!(
            registry.classify(&dns, SocketAddr::new(v4(0, 0, 0, 0), 11434)),
            None
        );
    }

    #[test]
    fn local_runtime_ports_match_on_loopback_only() {
        let registry = EndpointRegistry::default();
        let dns = DnsCache::default();
        let ollama = registry
            .classify(&dns, SocketAddr::new(v4(127, 0, 0, 1), 11434))
            .unwrap();
        assert!(ollama.local);
        assert_eq!(ollama.provider_hint, Some(ProviderKind::Ollama));
        let lms = registry
            .classify(&dns, SocketAddr::new(IpAddr::V6(Ipv6Addr::LOCALHOST), 1234))
            .unwrap();
        assert_eq!(lms.provider_hint, Some(ProviderKind::LmStudio));
        assert!(
            registry
                .classify(&dns, SocketAddr::new(v4(127, 0, 0, 1), 11435))
                .is_some()
        );
        // Port 1234 on a LAN host is not a local runtime.
        assert_eq!(
            registry.classify(&dns, SocketAddr::new(v4(192, 168, 0, 5), 1234)),
            None
        );
    }

    #[test]
    fn addresses_survive_failed_refresh_until_retention() {
        let registry = EndpointRegistry::default();
        let mut dns = DnsCache::new(Duration::from_secs(60));
        let t0 = Instant::now();
        dns.refresh(
            &registry,
            &FakeDns(BTreeMap::from([("api.x.ai", vec![v4(1, 2, 3, 4)])])),
            t0,
        );
        let none = FakeDns(BTreeMap::new());
        dns.refresh(&registry, &none, t0 + Duration::from_secs(30));
        assert_eq!(dns.host_for(v4(1, 2, 3, 4)), Some("api.x.ai"));
        dns.refresh(&registry, &none, t0 + Duration::from_secs(120));
        assert!(dns.is_empty());
    }

    #[test]
    fn extra_hosts_are_sanitized() {
        let mut registry = EndpointRegistry::new(Vec::new(), Vec::new());
        registry.add_hosts([
            "https://user:pw@LLM.Corp.example:8443/v1?q=1".to_owned(),
            "llm.corp.example".to_owned(),
            "   ".to_owned(),
        ]);
        assert_eq!(registry.cloud_hosts(), ["llm.corp.example"]);
    }
}
