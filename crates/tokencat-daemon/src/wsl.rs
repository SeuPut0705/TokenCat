//! Extends the agent log parsers to the homes of running WSL distros.
//!
//! The parsers resolve their roots from one [`ParserEnv`]. On Windows the same agents may also run inside
//! WSL (`\\wsl.localhost\<distro>\home\<user>\.claude\...`), so each parser is wrapped to add its default
//! roots under every WSL home. WSL-side override variables live in the distro's own environment, which
//! Windows cannot see, so the WSL envs carry no variables (the native `env_overrides` must not leak there).

use std::path::{Path, PathBuf};
use std::sync::Arc;

use chrono::{DateTime, Utc};
use tokencat_core::{
    AgentParser, FileParser, IngestEvent, ParseError, ParserEnv, ProcessInfo, ProviderKind,
};
use tokencat_detectors::{WslHome, normalize_path_key};

/// [`ParserEnv`]s for WSL homes: the home only, no variables.
pub(crate) fn wsl_parser_envs(homes: &[WslHome]) -> Vec<ParserEnv> {
    homes
        .iter()
        .map(|home| ParserEnv {
            home_dir: Some(home.path.clone()),
            host_env: home.host_env(),
            vars: Default::default(),
        })
        .collect()
}

/// Wraps `parsers` so their log roots include every WSL env. Returns them unchanged without WSL homes.
pub(crate) fn with_wsl_roots(
    parsers: Vec<Box<dyn AgentParser>>,
    wsl_envs: Vec<ParserEnv>,
) -> Vec<Box<dyn AgentParser>> {
    if wsl_envs.is_empty() {
        return parsers;
    }
    let wsl_envs = Arc::new(wsl_envs);
    parsers
        .into_iter()
        .map(|inner| {
            Box::new(WslAwareParser {
                inner,
                wsl_envs: wsl_envs.clone(),
            }) as Box<dyn AgentParser>
        })
        .collect()
}

struct WslAwareParser {
    inner: Box<dyn AgentParser>,
    wsl_envs: Arc<Vec<ParserEnv>>,
}

impl AgentParser for WslAwareParser {
    fn name(&self) -> &'static str {
        self.inner.name()
    }

    fn provider(&self) -> ProviderKind {
        self.inner.provider()
    }

    fn log_roots(&self, env: &ParserEnv) -> Vec<PathBuf> {
        let mut roots = self.inner.log_roots(env);
        for wsl in self.wsl_envs.iter() {
            for root in self.inner.log_roots(wsl) {
                if !roots.contains(&root) {
                    roots.push(root);
                }
            }
        }
        roots
    }

    fn matches_path(&self, path: &Path) -> bool {
        self.inner.matches_path(path)
    }

    fn open(&self, path: &Path, env: &ParserEnv) -> Box<dyn FileParser> {
        // Canonical Windows paths may carry a verbatim UNC prefix. Match on
        // path components so "cat" and "cat2" stay separate.
        let key = PathBuf::from(normalize_path_key(path));
        let Some(wsl) = self.wsl_envs.iter().find(|wsl| {
            wsl.home_dir
                .as_deref()
                .is_some_and(|home| key.starts_with(normalize_path_key(home)))
        }) else {
            return self.inner.open(path, env);
        };
        Box::new(WslFile {
            inner: self.inner.open(path, wsl),
            agent: ProcessInfo {
                host_env: wsl.host_env.clone(),
                name: self.name().to_owned(),
                pid: None,
                exe_path: None,
            },
        })
    }
}

// A WSL log with no pid must never hide an unrelated native process.
struct WslFile {
    inner: Box<dyn FileParser>,
    agent: ProcessInfo,
}

impl FileParser for WslFile {
    fn feed_line(
        &mut self,
        line: &str,
        observed_at: DateTime<Utc>,
    ) -> Result<Vec<IngestEvent>, ParseError> {
        let mut events = self.inner.feed_line(line, observed_at)?;
        for event in &mut events {
            if let IngestEvent::SessionUpsert(session) = event {
                session.process.get_or_insert_with(|| self.agent.clone());
            }
        }
        Ok(events)
    }

    fn finish(&mut self, observed_at: DateTime<Utc>) -> Vec<IngestEvent> {
        self.inner.finish(observed_at)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokencat_core::HostEnvironment;

    #[test]
    fn wsl_roots_are_appended_without_native_overrides() {
        let homes = vec![WslHome {
            distro: "Ubuntu".into(),
            user: "cat".into(),
            // Resolving managed log directories checks the file system. Keep this
            // fixture local so tests never wake a real distro on a developer PC.
            path: PathBuf::from("wsl-fixture/home/cat"),
        }];
        let envs = wsl_parser_envs(&homes);
        assert_eq!(
            envs[0].host_env,
            HostEnvironment::Wsl {
                distro: "Ubuntu".into()
            }
        );
        let parsers = with_wsl_roots(tokencat_parsers::default_parsers(), envs);
        let claude = parsers.iter().find(|p| p.name() == "claude-code").unwrap();

        let mut native = ParserEnv {
            home_dir: Some(PathBuf::from("/native/home")),
            ..ParserEnv::default()
        };
        native
            .vars
            .insert("CLAUDE_CONFIG_DIR".into(), "/custom/claude".into());
        let roots = claude.log_roots(&native);
        assert!(roots.contains(&PathBuf::from("/custom/claude").join("projects")));
        assert!(roots.contains(&homes[0].path.join(".claude").join("projects")));
        // Native override + native default + the WSL default; the override is not applied inside WSL.
        assert_eq!(roots.len(), 3, "{roots:?}");
        assert!(claude.matches_path(Path::new("x.jsonl")));
        let mut file = claude.open(
            &homes[0]
                .path
                .join(".config/momo/accounts/claude_code/acc_1/projects/x.jsonl"),
            &native,
        );
        let events = file
            .feed_line(
                r#"{"timestamp":"2026-01-02T03:04:05Z","type":"user"}"#,
                Utc::now(),
            )
            .unwrap();
        let IngestEvent::SessionUpsert(session) = &events[0] else {
            panic!("expected a session")
        };
        let agent = session.process.as_ref().unwrap();
        assert_eq!(agent.host_env, homes[0].host_env());
        assert_eq!(agent.pid, None);
    }

    #[test]
    fn no_wsl_homes_keeps_parsers_as_is() {
        let parsers = with_wsl_roots(tokencat_parsers::default_parsers(), Vec::new());
        assert_eq!(parsers.len(), tokencat_parsers::default_parsers().len());
    }
}
