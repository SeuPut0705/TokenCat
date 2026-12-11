//! Persistent [`HubConfig`] (`v2-config.json`) with a one-time, non-destructive v0.x migration.
//!
//! Standard locations ([`default_config_path`]):
//!
//! | OS | Path |
//! |---|---|
//! | Windows | `%LOCALAPPDATA%\TokenCat\v2-config.json` |
//! | macOS | `~/Library/Application Support/TokenCat/v2-config.json` |
//! | Linux / other | `$XDG_CONFIG_HOME/tokencat/v2-config.json`, else `~/.config/tokencat/v2-config.json` |
//!
//! Every function takes the path explicitly so tests (and the self-test) can point at a temp directory.

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use tokencat_core::HubConfig;
use tokencat_updater::{MigrationOutcome, migrate_config_file};

use crate::DaemonError;

/// File name of the v2 config.
pub const CONFIG_FILE_NAME: &str = "v2-config.json";

/// The standard config path for this OS, `None` when the needed environment variables are missing.
pub fn default_config_path() -> Option<PathBuf> {
    let var = |key: &str| {
        std::env::var_os(key)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    };
    let dir = if cfg!(windows) {
        var("LOCALAPPDATA")?.join("TokenCat")
    } else if cfg!(target_os = "macos") {
        var("HOME")?.join("Library/Application Support/TokenCat")
    } else {
        var("XDG_CONFIG_HOME")
            .or_else(|| var("HOME").map(|home| home.join(".config")))?
            .join("tokencat")
    };
    Some(dir.join(CONFIG_FILE_NAME))
}

/// Where a loaded config came from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConfigOrigin {
    /// An existing v2 config file was read.
    Loaded,
    /// First run: the v2 config was created from v0.x settings (which were left untouched).
    Migrated {
        from: PathBuf,
        applied: Vec<&'static str>,
    },
    /// First run without v0.x settings: defaults were written.
    CreatedDefault,
}

/// Result of [`load_or_init_config`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoadedConfig {
    pub config: HubConfig,
    pub path: PathBuf,
    pub origin: ConfigOrigin,
}

/// Loads the v2 config at `path`, creating it on first run.
///
/// When `path` does not exist, v0.x settings are migrated from the first readable file in `legacy_paths`
/// (usually [`tokencat_updater::legacy_settings_paths`]) via [`migrate_config_file`]; without any, the defaults
/// are written. An existing file that is not valid JSON or fails [`HubConfig::validate`] is an error and is
/// never overwritten, so a hand-edited typo cannot silently reset the user's settings.
pub fn load_or_init_config(
    path: &Path,
    legacy_paths: &[PathBuf],
) -> Result<LoadedConfig, DaemonError> {
    let io_err = |source| DaemonError::ConfigIo {
        path: path.to_owned(),
        source,
    };
    if !path.exists() {
        match migrate_config_file(path, legacy_paths).map_err(io_err)? {
            MigrationOutcome::Migrated {
                from,
                config,
                applied,
            } => {
                config.validate()?;
                return Ok(LoadedConfig {
                    config,
                    path: path.to_owned(),
                    origin: ConfigOrigin::Migrated { from, applied },
                });
            }
            MigrationOutcome::NoLegacySettings => {
                let config = HubConfig::default();
                save_config(path, &config)?;
                return Ok(LoadedConfig {
                    config,
                    path: path.to_owned(),
                    origin: ConfigOrigin::CreatedDefault,
                });
            }
            // Another process created it in between: read theirs.
            MigrationOutcome::AlreadyConfigured => {}
        }
    }
    let bytes = fs::read(path).map_err(io_err)?;
    let config: HubConfig =
        serde_json::from_slice(&bytes).map_err(|source| DaemonError::ConfigParse {
            path: path.to_owned(),
            source,
        })?;
    config.validate()?;
    Ok(LoadedConfig {
        config,
        path: path.to_owned(),
        origin: ConfigOrigin::Loaded,
    })
}

/// Validates and atomically writes `config` to `path` (temporary file in the same directory, flushed, then
/// renamed over the old file), so readers and crashes see either the old or the new config, never a torn one.
pub fn save_config(path: &Path, config: &HubConfig) -> Result<(), DaemonError> {
    config.validate()?;
    let json = serde_json::to_vec_pretty(config).map_err(|e| DaemonError::ConfigIo {
        path: path.to_owned(),
        source: io::Error::other(e),
    })?;
    write_atomic(path, &json).map_err(|source| DaemonError::ConfigIo {
        path: path.to_owned(),
        source,
    })
}

fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(parent)?;
    }
    let mut temp = path.as_os_str().to_owned();
    temp.push(format!(".tmp-{}", std::process::id()));
    let temp = PathBuf::from(temp);
    let written = (|| {
        let mut file = fs::File::create(&temp)?;
        file.write_all(bytes)?;
        file.sync_all()
    })();
    let result = written.and_then(|()| fs::rename(&temp, path));
    if result.is_err() {
        let _ = fs::remove_file(&temp);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokencat_core::Language;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "tokencat-daemon-config-{name}-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn first_run_without_legacy_writes_defaults_then_loads_them() {
        let dir = temp_dir("default");
        let path = dir.join("nested").join(CONFIG_FILE_NAME);
        let first = load_or_init_config(&path, &[dir.join("missing.json")]).unwrap();
        assert_eq!(first.origin, ConfigOrigin::CreatedDefault);
        assert_eq!(first.config, HubConfig::default());
        assert!(path.exists());

        let second = load_or_init_config(&path, &[]).unwrap();
        assert_eq!(second.origin, ConfigOrigin::Loaded);
        assert_eq!(second.config, HubConfig::default());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn first_run_migrates_v0_settings_without_touching_them() {
        let dir = temp_dir("migrate");
        let legacy = dir.join("settings.json");
        let legacy_json = r#"{"autoCheckUpdates": false, "showWidget": true}"#;
        fs::write(&legacy, legacy_json).unwrap();
        let path = dir.join(CONFIG_FILE_NAME);

        let loaded = load_or_init_config(&path, std::slice::from_ref(&legacy)).unwrap();
        assert!(matches!(
            &loaded.origin,
            ConfigOrigin::Migrated { from, applied } if from == &legacy && applied == &["auto_check_updates"]
        ));
        assert!(!loaded.config.auto_check_updates);
        assert_eq!(fs::read_to_string(&legacy).unwrap(), legacy_json);

        // Later runs read the v2 file and ignore the legacy one.
        fs::write(&legacy, r#"{"autoCheckUpdates": true}"#).unwrap();
        let again = load_or_init_config(&path, &[legacy]).unwrap();
        assert_eq!(again.origin, ConfigOrigin::Loaded);
        assert!(!again.config.auto_check_updates);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn save_round_trips_and_leaves_no_temp_file() {
        let dir = temp_dir("save");
        let path = dir.join(CONFIG_FILE_NAME);
        let mut config = HubConfig {
            language: Language::En,
            enable_momo: false,
            ..HubConfig::default()
        };
        config
            .env_overrides
            .insert("CODEX_HOME".into(), "~/codex".into());
        save_config(&path, &config).unwrap();
        config.idle_timeout_secs = 120;
        save_config(&path, &config).unwrap();
        assert_eq!(load_or_init_config(&path, &[]).unwrap().config, config);
        let names: Vec<_> = fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(names, [CONFIG_FILE_NAME]);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn invalid_configs_are_rejected_and_never_overwritten() {
        let dir = temp_dir("invalid");
        let path = dir.join(CONFIG_FILE_NAME);
        fs::write(&path, "{ not json").unwrap();
        assert!(matches!(
            load_or_init_config(&path, &[]),
            Err(DaemonError::ConfigParse { .. })
        ));
        assert_eq!(fs::read_to_string(&path).unwrap(), "{ not json");

        fs::write(&path, r#"{"bind_addr": "0.0.0.0:16493"}"#).unwrap();
        assert!(matches!(
            load_or_init_config(&path, &[]),
            Err(DaemonError::InvalidConfig(_))
        ));
        let public = HubConfig {
            bind_addr: "0.0.0.0:1".into(),
            ..HubConfig::default()
        };
        assert!(save_config(&path, &public).is_err());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn default_path_ends_with_the_v2_file_name() {
        if let Some(path) = default_config_path() {
            assert!(path.ends_with(CONFIG_FILE_NAME));
            let dir = path.parent().unwrap().file_name().unwrap();
            assert!(dir == "TokenCat" || dir == "tokencat");
        }
    }
}
