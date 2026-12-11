//! OS-level detectors for TokenCat.
//!
//! - [`env`]: [`EnvironmentResolver`] for home and agent directories on the native OS and in running WSL
//!   distros, case-insensitive path keys ([`normalize_path_key`]) and rename-stable [`FileIdentity`].
//! - [`endpoints`]: the known LLM API hosts and local runtime ports, plus a forward-DNS [`DnsCache`].
//! - [`os_llm`]: [`OsLlmDetector`], a [`tokencat_core::Collector`] that reports any process with an
//!   established connection to an LLM endpoint as [`tokencat_core::OsLlmActivity`], without packet capture,
//!   TLS interception, content inspection or admin rights.

pub mod endpoints;
pub mod env;
pub mod os_llm;
mod process_util;
pub mod sys;

pub use endpoints::{
    DnsCache, EndpointMatch, EndpointRegistry, HostResolver, KNOWN_LLM_HOSTS, LocalLlmPort,
    RefreshStats, SystemResolver, default_local_ports,
};
pub use env::{
    AgentHome, AgentRoot, EnvironmentResolver, FileIdentity, SystemWslProbe, TargetOs, WslHome,
    WslProbe, normalize_path_key, normalize_path_key_for, parse_wsl_distro_list, wsl_distro_root,
};
pub use os_llm::{
    DEFAULT_IGNORED_PROCESSES, DetectorState, OsLlmDetector, OsLlmDetectorConfig, ProcessDetails,
    SocketInspector, TcpConnection, provider_from_process_name, system_inspector,
};
pub use tokencat_core;
