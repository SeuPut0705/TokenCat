//! Cross-platform environment resolution: home and agent directories on the native OS and in running WSL
//! distros, case-insensitive path keys and stable file identities.
//!
//! The resolver never reads the process environment on its own: callers pass an explicit variable map
//! ([`EnvironmentResolver::new`]) or opt in with [`EnvironmentResolver::from_process`]. Tests therefore never
//! see the host's `%APPDATA%`, `HOME` or agent overrides.

use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

use tokencat_core::{HostEnvironment, ParserEnv};

// ---------------------------------------------------------------------------------------------------------
// Target OS
// ---------------------------------------------------------------------------------------------------------

/// The OS whose path and environment rules the resolver applies.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TargetOs {
    Windows,
    MacOs,
    Linux,
}

impl TargetOs {
    /// The OS this binary was built for (other Unixes are treated like Linux).
    pub fn current() -> Self {
        if cfg!(windows) {
            TargetOs::Windows
        } else if cfg!(target_os = "macos") {
            TargetOs::MacOs
        } else {
            TargetOs::Linux
        }
    }

    /// Windows environment variable names and paths compare case-insensitively.
    pub fn is_case_insensitive(self) -> bool {
        self == TargetOs::Windows
    }
}

// ---------------------------------------------------------------------------------------------------------
// Agent homes
// ---------------------------------------------------------------------------------------------------------

/// Agents whose data directory can be moved with an environment variable.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum AgentHome {
    /// `CLAUDE_CONFIG_DIR`, default `~/.claude`.
    ClaudeCode,
    /// `CODEX_HOME`, default `~/.codex`.
    Codex,
    /// `PI_CODING_AGENT_DIR` (omp / pi coding agent), default `~/.pi/agent`.
    PiCodingAgent,
    /// `OPENCODE_DATA_DIR`, default `$XDG_DATA_HOME/opencode` or `~/.local/share/opencode`.
    OpenCode,
}

impl AgentHome {
    pub const ALL: [AgentHome; 4] = [
        AgentHome::ClaudeCode,
        AgentHome::Codex,
        AgentHome::PiCodingAgent,
        AgentHome::OpenCode,
    ];

    /// The override variable for this agent's directory.
    pub fn env_var(self) -> &'static str {
        match self {
            AgentHome::ClaudeCode => "CLAUDE_CONFIG_DIR",
            AgentHome::Codex => "CODEX_HOME",
            AgentHome::PiCodingAgent => "PI_CODING_AGENT_DIR",
            AgentHome::OpenCode => "OPENCODE_DATA_DIR",
        }
    }

    /// Default location relative to the home directory.
    fn default_under_home(self) -> &'static [&'static str] {
        match self {
            AgentHome::ClaudeCode => &[".claude"],
            AgentHome::Codex => &[".codex"],
            AgentHome::PiCodingAgent => &[".pi", "agent"],
            AgentHome::OpenCode => &[".local", "share", "opencode"],
        }
    }
}

/// A home directory inside a running WSL distro, as seen from Windows (`\\wsl.localhost\<distro>\home\<user>`).
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct WslHome {
    pub distro: String,
    pub user: String,
    pub path: PathBuf,
}

impl WslHome {
    pub fn host_env(&self) -> HostEnvironment {
        HostEnvironment::Wsl {
            distro: self.distro.clone(),
        }
    }
}

/// An agent directory and the host it belongs to.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct AgentRoot {
    pub agent: AgentHome,
    pub host_env: HostEnvironment,
    pub path: PathBuf,
}

// ---------------------------------------------------------------------------------------------------------
// WSL discovery
// ---------------------------------------------------------------------------------------------------------

/// Discovers running WSL distros and their users. Mock it in tests; use [`SystemWslProbe`] in production.
pub trait WslProbe: Send + Sync {
    /// Names of the distros currently running. Must not start a stopped distro.
    fn running_distros(&self) -> Vec<String>;

    /// User directory names under `distro_home` (`\\wsl.localhost\<distro>\home`).
    fn home_users(&self, distro_home: &Path) -> Vec<String>;
}

/// Real probe: `wsl.exe -l -q --running` with a timeout, then a directory listing of each distro's `/home`.
/// On non-Windows hosts it reports no distros.
#[derive(Debug, Clone)]
pub struct SystemWslProbe {
    pub timeout: Duration,
}

impl Default for SystemWslProbe {
    fn default() -> Self {
        Self {
            timeout: Duration::from_secs(3),
        }
    }
}

impl WslProbe for SystemWslProbe {
    fn running_distros(&self) -> Vec<String> {
        if !cfg!(windows) {
            return Vec::new();
        }
        let mut cmd = std::process::Command::new("wsl.exe");
        cmd.args(["-l", "-q", "--running"]).env("WSL_UTF8", "1");
        match crate::process_util::run_with_timeout(cmd, self.timeout) {
            Ok(out) if out.success => parse_wsl_distro_list(&out.stdout),
            Ok(_) => Vec::new(),
            Err(err) => {
                tracing::debug!(%err, "wsl.exe distro listing unavailable");
                Vec::new()
            }
        }
    }

    fn home_users(&self, distro_home: &Path) -> Vec<String> {
        let Ok(entries) = std::fs::read_dir(distro_home) else {
            return Vec::new();
        };
        entries
            .filter_map(Result::ok)
            .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
            .filter_map(|e| e.file_name().into_string().ok())
            .collect()
    }
}

/// Decodes `wsl.exe -l -q` output, which is UTF-16LE unless `WSL_UTF8=1` took effect, into valid distro names.
pub fn parse_wsl_distro_list(raw: &[u8]) -> Vec<String> {
    let looks_utf16 = raw.len() >= 2
        && raw.iter().skip(1).step_by(2).filter(|b| **b == 0).count() * 2 >= raw.len() / 2;
    let text = if looks_utf16 {
        let units: Vec<u16> = raw
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| u16::from_le_bytes(*c))
            .collect();
        String::from_utf16_lossy(&units)
    } else {
        String::from_utf8_lossy(raw).into_owned()
    };
    let mut names: Vec<String> = text
        .lines()
        .map(|l| l.trim_matches(|c: char| c.is_whitespace() || c == '\u{feff}' || c == '\0'))
        .filter(|l| is_safe_path_component(l))
        .map(str::to_owned)
        .collect();
    names.sort();
    names.dedup();
    names
}

/// True for a non-empty single path component without separators or Windows-reserved characters.
fn is_safe_path_component(name: &str) -> bool {
    !name.is_empty()
        && name != "."
        && name != ".."
        && name.len() <= 255
        && !name.chars().any(|c| {
            c.is_control() || matches!(c, '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|')
        })
}

/// `\\wsl.localhost\<distro>` for a validated distro name.
pub fn wsl_distro_root(distro: &str) -> Option<PathBuf> {
    is_safe_path_component(distro).then(|| PathBuf::from(format!(r"\\wsl.localhost\{distro}")))
}

// ---------------------------------------------------------------------------------------------------------
// Resolver
// ---------------------------------------------------------------------------------------------------------

/// Resolves home and agent directories from an explicit environment map.
#[derive(Debug, Clone)]
pub struct EnvironmentResolver {
    os: TargetOs,
    vars: BTreeMap<String, String>,
}

impl EnvironmentResolver {
    /// A resolver over exactly `vars` (nothing is read from the process).
    pub fn new(os: TargetOs, vars: BTreeMap<String, String>) -> Self {
        let mut resolver = Self {
            os,
            vars: BTreeMap::new(),
        };
        resolver.apply_overrides(&vars);
        resolver
    }

    /// The current process environment for the current OS, with `overrides` (typically
    /// [`tokencat_core::HubConfig::env_overrides`]) taking precedence.
    pub fn from_process(overrides: &BTreeMap<String, String>) -> Self {
        let vars = std::env::vars_os()
            .filter_map(|(k, v)| Some((k.into_string().ok()?, v.into_string().ok()?)))
            .collect();
        let mut resolver = Self::new(TargetOs::current(), vars);
        resolver.apply_overrides(overrides);
        resolver
    }

    /// Sets each variable, replacing an existing one (case-insensitively on Windows).
    pub fn apply_overrides(&mut self, overrides: &BTreeMap<String, String>) {
        for (key, value) in overrides {
            if self.os.is_case_insensitive() {
                self.vars.retain(|k, _| !k.eq_ignore_ascii_case(key));
            }
            self.vars.insert(key.clone(), value.clone());
        }
    }

    pub fn os(&self) -> TargetOs {
        self.os
    }

    pub fn vars(&self) -> &BTreeMap<String, String> {
        &self.vars
    }

    /// A non-blank variable value (name matched case-insensitively on Windows).
    pub fn var(&self, key: &str) -> Option<&str> {
        let value = if self.os.is_case_insensitive() {
            self.vars.get(key).or_else(|| {
                self.vars
                    .iter()
                    .find(|(k, _)| k.eq_ignore_ascii_case(key))
                    .map(|(_, v)| v)
            })
        } else {
            self.vars.get(key)
        }?;
        let value = value.trim();
        (!value.is_empty()).then_some(value)
    }

    /// The user's home: `USERPROFILE`, then `HOMEDRIVE`+`HOMEPATH`, then `HOME` on Windows; `HOME` elsewhere.
    pub fn home_dir(&self) -> Option<PathBuf> {
        if self.os == TargetOs::Windows {
            if let Some(profile) = self.var("USERPROFILE") {
                return Some(PathBuf::from(profile));
            }
            if let (Some(drive), Some(path)) = (self.var("HOMEDRIVE"), self.var("HOMEPATH")) {
                return Some(PathBuf::from(format!("{drive}{path}")));
            }
        }
        self.var("HOME").map(PathBuf::from)
    }

    /// The native directory of `agent`: its override variable when set (a leading `~` expands to the
    /// home), else the default under the home directory.
    pub fn agent_dir(&self, agent: AgentHome) -> Option<PathBuf> {
        if let Some(value) = self.var(agent.env_var()) {
            return Some(self.expand_tilde(value));
        }
        if agent == AgentHome::OpenCode
            && let Some(xdg) = self.var("XDG_DATA_HOME")
        {
            return Some(self.expand_tilde(xdg).join("opencode"));
        }
        let mut path = self.home_dir()?;
        path.extend(agent.default_under_home());
        Some(path)
    }

    fn expand_tilde(&self, value: &str) -> PathBuf {
        let rest = value
            .strip_prefix("~/")
            .or_else(|| value.strip_prefix("~\\"))
            .or_else(|| (value == "~").then_some(""));
        match (rest, self.home_dir()) {
            (Some(""), Some(home)) => home,
            (Some(rest), Some(home)) => home.join(rest),
            _ => PathBuf::from(value),
        }
    }

    /// Home directories in running WSL distros. Empty unless the target OS is Windows.
    pub fn wsl_homes(&self, probe: &dyn WslProbe) -> Vec<WslHome> {
        if self.os != TargetOs::Windows {
            return Vec::new();
        }
        let mut homes = Vec::new();
        for distro in probe.running_distros() {
            let Some(root) = wsl_distro_root(&distro) else {
                continue;
            };
            let distro_home = root.join("home");
            for user in probe.home_users(&distro_home) {
                if is_safe_path_component(&user) {
                    homes.push(WslHome {
                        distro: distro.clone(),
                        path: distro_home.join(&user),
                        user,
                    });
                }
            }
        }
        homes.sort();
        homes.dedup();
        homes
    }

    /// Every location of `agent`: the native directory first, then the default directory in each WSL home.
    /// (WSL-side overrides live in the distro's own environment, which Windows cannot see.)
    pub fn agent_roots(&self, agent: AgentHome, wsl_homes: &[WslHome]) -> Vec<AgentRoot> {
        let native = self.agent_dir(agent).map(|path| AgentRoot {
            agent,
            host_env: HostEnvironment::Native,
            path,
        });
        let wsl = wsl_homes.iter().map(|home| {
            let mut path = home.path.clone();
            path.extend(agent.default_under_home());
            AgentRoot {
                agent,
                host_env: home.host_env(),
                path,
            }
        });
        native.into_iter().chain(wsl).collect()
    }

    /// The native [`ParserEnv`] for `tokencat-parsers`.
    pub fn parser_env(&self) -> ParserEnv {
        ParserEnv {
            home_dir: self.home_dir(),
            host_env: HostEnvironment::Native,
            vars: self.vars.clone(),
        }
    }
}

// ---------------------------------------------------------------------------------------------------------
// Path keys and file identity
// ---------------------------------------------------------------------------------------------------------

/// A comparison key for `path` under the current OS rules (see [`normalize_path_key_for`]).
pub fn normalize_path_key(path: &Path) -> String {
    normalize_path_key_for(&path.to_string_lossy(), TargetOs::current())
}

/// A comparison key for a path string.
///
/// - Windows: `/` becomes `\`, `\\?\` and `\\?\UNC\` prefixes are dropped, `\\wsl$\` becomes
///   `\\wsl.localhost\`, repeated and trailing separators are removed and the result is lowercased.
/// - Unix: repeated and trailing `/` are removed; case is kept.
pub fn normalize_path_key_for(raw: &str, os: TargetOs) -> String {
    if os == TargetOs::Windows {
        let mut s = raw.replace('/', "\\");
        if let Some(rest) = s.strip_prefix(r"\\?\UNC\") {
            s = format!(r"\\{rest}");
        } else if let Some(rest) = s.strip_prefix(r"\\?\") {
            s = rest.to_owned();
        }
        let unc = s.starts_with(r"\\");
        let mut key = String::with_capacity(s.len());
        if unc {
            key.push_str(r"\\");
        }
        let body = s.trim_start_matches('\\');
        key.push_str(
            &body
                .split('\\')
                .filter(|p| !p.is_empty())
                .collect::<Vec<_>>()
                .join("\\"),
        );
        let mut key = key.to_lowercase();
        if let Some(rest) = key.strip_prefix(r"\\wsl$\") {
            key = format!(r"\\wsl.localhost\{rest}");
        }
        // Keep `c:\` for a bare drive so it does not turn into the drive-relative `c:`.
        if key.len() == 2 && key.ends_with(':') {
            key.push('\\');
        }
        key
    } else {
        let absolute = raw.starts_with('/');
        let joined = raw
            .split('/')
            .filter(|p| !p.is_empty())
            .collect::<Vec<_>>()
            .join("/");
        if absolute {
            format!("/{joined}")
        } else {
            joined
        }
    }
}

/// A file's identity that survives renames: NTFS volume serial + file index on Windows, `(dev, ino)` on Unix.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct FileIdentity {
    /// Volume serial number (Windows) or device id (Unix).
    pub volume: u64,
    /// File index (Windows) or inode (Unix).
    pub index: u64,
}

impl FileIdentity {
    /// The identity of the file or directory at `path` (symlinks followed).
    pub fn of(path: &Path) -> io::Result<Self> {
        #[cfg(windows)]
        {
            crate::sys::windows::file_identity(path)
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            let meta = std::fs::metadata(path)?;
            Ok(Self {
                volume: meta.dev(),
                index: meta.ino(),
            })
        }
        #[cfg(not(any(windows, unix)))]
        {
            let _ = path;
            Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "file identity is not supported on this platform",
            ))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vars(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
        pairs
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect()
    }

    struct MockWsl {
        distros: Vec<String>,
    }

    impl WslProbe for MockWsl {
        fn running_distros(&self) -> Vec<String> {
            self.distros.clone()
        }

        fn home_users(&self, distro_home: &Path) -> Vec<String> {
            if distro_home.to_string_lossy().contains("Ubuntu") {
                vec!["dev".to_owned(), "..".to_owned()]
            } else {
                Vec::new()
            }
        }
    }

    #[test]
    fn isolated_env_has_no_home() {
        let r = EnvironmentResolver::new(TargetOs::Linux, BTreeMap::new());
        assert_eq!(r.home_dir(), None);
        assert_eq!(r.agent_dir(AgentHome::ClaudeCode), None);
        assert!(r.parser_env().vars.is_empty());
    }

    #[test]
    fn defaults_follow_home() {
        let r = EnvironmentResolver::new(TargetOs::Linux, vars(&[("HOME", "/home/u")]));
        assert_eq!(
            r.agent_dir(AgentHome::ClaudeCode),
            Some(PathBuf::from("/home/u/.claude"))
        );
        assert_eq!(
            r.agent_dir(AgentHome::Codex),
            Some(PathBuf::from("/home/u/.codex"))
        );
        assert_eq!(
            r.agent_dir(AgentHome::PiCodingAgent),
            Some(PathBuf::from("/home/u/.pi/agent"))
        );
        assert_eq!(
            r.agent_dir(AgentHome::OpenCode),
            Some(PathBuf::from("/home/u/.local/share/opencode"))
        );
    }

    #[test]
    fn custom_overrides_win() {
        let mut r = EnvironmentResolver::new(
            TargetOs::Linux,
            vars(&[
                ("HOME", "/home/u"),
                ("CODEX_HOME", "/old"),
                ("XDG_DATA_HOME", "/xdg"),
            ]),
        );
        r.apply_overrides(&vars(&[
            ("CODEX_HOME", "/srv/codex"),
            ("CLAUDE_CONFIG_DIR", "~/alt-claude"),
            ("PI_CODING_AGENT_DIR", "  "),
        ]));
        assert_eq!(
            r.agent_dir(AgentHome::Codex),
            Some(PathBuf::from("/srv/codex"))
        );
        assert_eq!(
            r.agent_dir(AgentHome::ClaudeCode),
            Some(PathBuf::from("/home/u/alt-claude"))
        );
        // Blank override falls back to the default.
        assert_eq!(
            r.agent_dir(AgentHome::PiCodingAgent),
            Some(PathBuf::from("/home/u/.pi/agent"))
        );
        assert_eq!(
            r.agent_dir(AgentHome::OpenCode),
            Some(PathBuf::from("/xdg/opencode"))
        );
        let r = r.clone();
        let mut with_dir = r;
        with_dir.apply_overrides(&vars(&[("OPENCODE_DATA_DIR", "/oc")]));
        assert_eq!(
            with_dir.agent_dir(AgentHome::OpenCode),
            Some(PathBuf::from("/oc"))
        );
    }

    #[test]
    fn windows_keys_are_case_insensitive() {
        let mut r = EnvironmentResolver::new(
            TargetOs::Windows,
            vars(&[("UserProfile", r"C:\Users\me"), ("codex_home", r"D:\old")]),
        );
        assert_eq!(r.home_dir(), Some(PathBuf::from(r"C:\Users\me")));
        assert_eq!(r.var("CODEX_HOME"), Some(r"D:\old"));
        r.apply_overrides(&vars(&[("CODEX_HOME", r"E:\codex")]));
        assert_eq!(r.var("Codex_Home"), Some(r"E:\codex"));
        assert_eq!(
            r.vars().len(),
            2,
            "override replaced the differently-cased key"
        );

        let linux = EnvironmentResolver::new(TargetOs::Linux, vars(&[("home", "/x")]));
        assert_eq!(linux.home_dir(), None, "Unix names are case-sensitive");
    }

    #[test]
    fn windows_home_falls_back_to_homedrive() {
        let r = EnvironmentResolver::new(
            TargetOs::Windows,
            vars(&[("HOMEDRIVE", "C:"), ("HOMEPATH", r"\Users\x")]),
        );
        assert_eq!(r.home_dir(), Some(PathBuf::from(r"C:\Users\x")));
    }

    #[test]
    fn wsl_homes_build_unc_roots() {
        let r =
            EnvironmentResolver::new(TargetOs::Windows, vars(&[("USERPROFILE", r"C:\Users\me")]));
        let probe = MockWsl {
            distros: vec![
                "Ubuntu-24.04".to_owned(),
                "bad\\name".to_owned(),
                "Debian".to_owned(),
            ],
        };
        let homes = r.wsl_homes(&probe);
        assert_eq!(homes.len(), 1);
        assert_eq!(homes[0].distro, "Ubuntu-24.04");
        // `PathBuf::join` uses the host separator, so compare the Windows-normalized key on every host.
        assert_eq!(
            normalize_path_key_for(&homes[0].path.to_string_lossy(), TargetOs::Windows),
            r"\\wsl.localhost\ubuntu-24.04\home\dev"
        );

        let roots = r.agent_roots(AgentHome::Codex, &homes);
        assert_eq!(roots.len(), 2);
        assert_eq!(roots[0].host_env, HostEnvironment::Native);
        assert_eq!(
            roots[1].host_env,
            HostEnvironment::Wsl {
                distro: "Ubuntu-24.04".to_owned()
            }
        );
        assert_eq!(
            normalize_path_key_for(&roots[1].path.to_string_lossy(), TargetOs::Windows),
            r"\\wsl.localhost\ubuntu-24.04\home\dev\.codex"
        );

        let mac = EnvironmentResolver::new(TargetOs::MacOs, BTreeMap::new());
        assert!(mac.wsl_homes(&probe).is_empty());
    }

    #[test]
    fn parses_wsl_output_in_utf16_and_utf8() {
        let utf16: Vec<u8> = "\u{feff}Ubuntu\r\ndocker-desktop\r\n\r\n"
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect();
        assert_eq!(
            parse_wsl_distro_list(&utf16),
            vec!["Ubuntu", "docker-desktop"]
        );
        assert_eq!(
            parse_wsl_distro_list(b"Debian\nUbuntu\n"),
            vec!["Debian", "Ubuntu"]
        );
        assert!(parse_wsl_distro_list(b"").is_empty());
    }

    #[test]
    fn path_keys() {
        let w = TargetOs::Windows;
        assert_eq!(
            normalize_path_key_for(r"C:/Users/Me//.Claude\", w),
            normalize_path_key_for(r"c:\users\me\.claude", w)
        );
        assert_eq!(normalize_path_key_for(r"\\?\C:\X", w), r"c:\x");
        assert_eq!(
            normalize_path_key_for(r"\\?\UNC\srv\Share\a", w),
            r"\\srv\share\a"
        );
        assert_eq!(
            normalize_path_key_for(r"\\wsl$\Ubuntu\home", w),
            r"\\wsl.localhost\ubuntu\home"
        );
        assert_eq!(normalize_path_key_for("C:/", w), r"c:\");
        let l = TargetOs::Linux;
        assert_eq!(normalize_path_key_for("/Home//u/", l), "/Home/u");
        assert_ne!(
            normalize_path_key_for("/a/B", l),
            normalize_path_key_for("/a/b", l)
        );
        assert_eq!(normalize_path_key_for("/", l), "/");
    }

    #[test]
    fn file_identity_is_stable_across_rename() {
        let dir =
            std::env::temp_dir().join(format!("tokencat-detectors-fid-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let a = dir.join("a.log");
        let b = dir.join("b.log");
        let other = dir.join("other.log");
        std::fs::write(&a, b"x").unwrap();
        std::fs::write(&other, b"y").unwrap();

        let id_a = FileIdentity::of(&a).unwrap();
        assert_eq!(id_a, FileIdentity::of(&a).unwrap());
        assert_ne!(id_a, FileIdentity::of(&other).unwrap());
        std::fs::rename(&a, &b).unwrap();
        assert_eq!(id_a, FileIdentity::of(&b).unwrap());
        assert!(
            FileIdentity::of(&dir).is_ok(),
            "directories have identities too"
        );
        assert!(FileIdentity::of(&dir.join("missing")).is_err());

        std::fs::remove_dir_all(&dir).unwrap();
    }
}
