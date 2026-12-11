//! Extends the agent log parsers to the homes of running WSL distros.
//!
//! The parsers resolve their roots from one [`ParserEnv`]. On Windows the same agents may also run inside
//! WSL (`\\wsl.localhost\<distro>\home\<user>\.claude\...`), so each parser is wrapped to add its default
//! roots under every WSL home. WSL-side override variables live in the distro's own environment, which
//! Windows cannot see, so the WSL envs carry no variables (the native `env_overrides` must not leak there).

use std::path::{Path, PathBuf};
use std::sync::Arc;

use tokencat_core::{AgentParser, FileParser, ParserEnv, ProviderKind};
use tokencat_detectors::WslHome;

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
        self.inner.open(path, env)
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
            path: PathBuf::from(r"\\wsl.localhost\Ubuntu\home\cat"),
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
        assert!(
            roots.contains(
                &PathBuf::from(r"\\wsl.localhost\Ubuntu\home\cat")
                    .join(".claude")
                    .join("projects")
            )
        );
        // Native override + native default + the WSL default; the override is not applied inside WSL.
        assert_eq!(roots.len(), 3, "{roots:?}");
        assert!(claude.matches_path(Path::new("x.jsonl")));
    }

    #[test]
    fn no_wsl_homes_keeps_parsers_as_is() {
        let parsers = with_wsl_roots(tokencat_parsers::default_parsers(), Vec::new());
        assert_eq!(parsers.len(), tokencat_parsers::default_parsers().len());
    }
}
