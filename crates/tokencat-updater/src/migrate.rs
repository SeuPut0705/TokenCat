//! One-time, read-only migration of v0.x settings into the v2 [`HubConfig`].
//!
//! Where v0.x keeps its settings (the legacy files are only ever read):
//!
//! - Windows: `%LOCALAPPDATA%\TokenCat\settings.json`, one JSON object with the Swift `UserDefaults` key names.
//! - macOS: `~/Library/Preferences/dev.seuput.TokenCat.plist` (`UserDefaults`, usually a binary plist).
//!
//! What maps onto [`HubConfig`]:
//!
//! - `autoCheckUpdates` (bool) → `auto_check_updates`.
//! - The language: v0.x has no language setting of its own; it follows the system, or on macOS the per-app
//!   language chosen in System Settings, which macOS stores as `AppleLanguages` in the app's defaults. The first
//!   Korean or English entry of that list → `language`.
//! - Custom overrides: v0.x keeps no environment overrides (it reads agent homes such as `CLAUDE_CONFIG_DIR`
//!   from the process and login environment), so [`HubConfig::env_overrides`] starts empty and an existing v2
//!   config is never changed. Everything else v0.x stores (widget layout, notification switches, update caches)
//!   has no v2 counterpart and is left alone.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use tokencat_core::{HubConfig, Language};

/// The v0.x settings file name on Windows, inside `%LOCALAPPDATA%\TokenCat`.
pub const WINDOWS_SETTINGS_FILE: &str = "settings.json";
/// The v0.x defaults domain on macOS.
pub const MACOS_DEFAULTS_DOMAIN: &str = "dev.seuput.TokenCat";

/// Settings read from a v0.x install. `None` means the key was absent or had another type.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LegacySettings {
    pub source: Option<PathBuf>,
    pub auto_check_updates: Option<bool>,
    pub language: Option<Language>,
}

/// Where v0.x settings may live on this machine, most likely first. Missing environment → empty list.
pub fn legacy_settings_paths() -> Vec<PathBuf> {
    let mut paths = Vec::new();
    if cfg!(windows) {
        if let Some(local) = std::env::var_os("LOCALAPPDATA") {
            paths.push(
                PathBuf::from(local)
                    .join("TokenCat")
                    .join(WINDOWS_SETTINGS_FILE),
            );
        }
    } else if cfg!(target_os = "macos")
        && let Some(home) = std::env::var_os("HOME")
    {
        paths.push(
            PathBuf::from(home)
                .join("Library/Preferences")
                .join(format!("{MACOS_DEFAULTS_DOMAIN}.plist")),
        );
    }
    paths
}

/// `"ko"`, `"ko-KR"`, `"en_GB"` → the language; anything else → `None` (the v0.x `AppLanguage(code:)` rule).
fn language_from_code(code: &str) -> Option<Language> {
    match code.split(['-', '_']).next()?.to_ascii_lowercase().as_str() {
        "ko" => Some(Language::Ko),
        "en" => Some(Language::En),
        _ => None,
    }
}

impl LegacySettings {
    /// Reads one v0.x settings file (JSON or plist, by extension). `Ok(None)` when it does not exist; an
    /// unreadable file is an error and nothing is migrated from it.
    pub fn load(path: &Path) -> io::Result<Option<LegacySettings>> {
        let bytes = match fs::read(path) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e),
        };
        let is_plist = path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("plist"));
        let mut settings = if is_plist {
            Self::from_plist(&bytes)?
        } else {
            Self::from_json(&bytes)?
        };
        settings.source = Some(path.to_owned());
        Ok(Some(settings))
    }

    /// The first existing file of [`legacy_settings_paths`].
    pub fn discover() -> io::Result<Option<LegacySettings>> {
        for path in legacy_settings_paths() {
            if let Some(settings) = Self::load(&path)? {
                return Ok(Some(settings));
            }
        }
        Ok(None)
    }

    /// The Windows `settings.json` shape.
    pub fn from_json(bytes: &[u8]) -> io::Result<LegacySettings> {
        let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
        let root: serde_json::Value = serde_json::from_slice(bytes)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
        let root = root.as_object().ok_or_else(|| {
            io::Error::new(io::ErrorKind::InvalidData, "settings.json is not an object")
        })?;
        Ok(LegacySettings {
            source: None,
            auto_check_updates: root
                .get("autoCheckUpdates")
                .and_then(serde_json::Value::as_bool),
            // v0.x Windows follows the display language and stores none.
            language: None,
        })
    }

    /// The macOS `UserDefaults` plist (binary or XML).
    pub fn from_plist(bytes: &[u8]) -> io::Result<LegacySettings> {
        let root = plist::Value::from_reader(io::Cursor::new(bytes))
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
        let root = root.as_dictionary().ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                "preferences are not a dictionary",
            )
        })?;
        Ok(LegacySettings {
            source: None,
            auto_check_updates: root
                .get("autoCheckUpdates")
                .and_then(plist::Value::as_boolean),
            language: root
                .get("AppleLanguages")
                .and_then(plist::Value::as_array)
                .and_then(|list| {
                    list.iter()
                        .filter_map(|v| v.as_string())
                        .find_map(language_from_code)
                }),
        })
    }

    /// `base` with every setting v0.x had applied; also returns the names of the fields that came from v0.x.
    pub fn apply_to(&self, base: &HubConfig) -> (HubConfig, Vec<&'static str>) {
        let mut config = base.clone();
        let mut applied = Vec::new();
        if let Some(on) = self.auto_check_updates {
            config.auto_check_updates = on;
            applied.push("auto_check_updates");
        }
        if let Some(language) = self.language {
            config.language = language;
            applied.push("language");
        }
        (config, applied)
    }
}

/// Result of [`migrate_config_file`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MigrationOutcome {
    /// A v2 config already exists; nothing was read or written.
    AlreadyConfigured,
    /// No v0.x settings were found; nothing was written.
    NoLegacySettings,
    /// The v2 config was written from v0.x settings.
    Migrated {
        from: PathBuf,
        config: HubConfig,
        applied: Vec<&'static str>,
    },
}

/// Creates the v2 config at `v2_config` from the first readable file in `legacy_paths`, only if `v2_config` does
/// not exist yet. The legacy files are never modified or removed. The new file is written to a temporary name and
/// renamed into place, so a crash leaves either no config or a complete one.
pub fn migrate_config_file(
    v2_config: &Path,
    legacy_paths: &[PathBuf],
) -> io::Result<MigrationOutcome> {
    if v2_config.exists() {
        return Ok(MigrationOutcome::AlreadyConfigured);
    }
    let mut legacy = None;
    for path in legacy_paths {
        if let Some(settings) = LegacySettings::load(path)? {
            legacy = Some(settings);
            break;
        }
    }
    let Some(legacy) = legacy else {
        return Ok(MigrationOutcome::NoLegacySettings);
    };
    let (config, applied) = legacy.apply_to(&HubConfig::default());
    if let Some(parent) = v2_config.parent() {
        fs::create_dir_all(parent)?;
    }
    let json = serde_json::to_vec_pretty(&config).map_err(io::Error::other)?;
    let mut temp = v2_config.as_os_str().to_owned();
    temp.push(".migrating");
    let temp = PathBuf::from(temp);
    fs::write(&temp, json)?;
    if let Err(e) = fs::rename(&temp, v2_config) {
        let _ = fs::remove_file(&temp);
        return Err(e);
    }
    Ok(MigrationOutcome::Migrated {
        from: legacy.source.unwrap_or_default(),
        config,
        applied,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("tokencat-migrate-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// The shape v0.x Windows writes (`SettingsStore`), including keys v2 does not use.
    const WINDOWS_SETTINGS: &str = r#"{
  "autoCheckUpdates": false,
  "showWidget": true,
  "widgetScale": 1.5,
  "visibleMetrics": ["tokens", "cpu"],
  "updateETag": "W/\"abc\"",
  "dismissedUpdateVersion": "0.25.0"
}"#;

    #[test]
    fn windows_settings_json_migrates_non_destructively() {
        let dir = temp_dir("win");
        let legacy = dir.join("TokenCat").join("settings.json");
        fs::create_dir_all(legacy.parent().unwrap()).unwrap();
        fs::write(&legacy, WINDOWS_SETTINGS).unwrap();
        let v2 = dir.join("v2").join("config.json");

        let outcome =
            migrate_config_file(&v2, &[dir.join("missing.json"), legacy.clone()]).unwrap();
        let MigrationOutcome::Migrated {
            from,
            config,
            applied,
        } = outcome
        else {
            panic!("expected a migration, got {outcome:?}")
        };
        assert_eq!(from, legacy);
        assert_eq!(applied, ["auto_check_updates"]);
        assert!(!config.auto_check_updates);
        assert_eq!(
            config.language,
            HubConfig::default().language,
            "v0.x Windows stores no language"
        );
        assert!(config.env_overrides.is_empty());
        config.validate().unwrap();

        let written: HubConfig = serde_json::from_slice(&fs::read(&v2).unwrap()).unwrap();
        assert_eq!(written, config);
        assert_eq!(
            fs::read_to_string(&legacy).unwrap(),
            WINDOWS_SETTINGS,
            "legacy file untouched"
        );
        assert!(!dir.join("v2/config.json.migrating").exists());

        // Never overwrites an existing v2 config, even after the user changed it.
        fs::write(
            &v2,
            r#"{"auto_check_updates":true,"env_overrides":{"CODEX_HOME":"D:/codex"}}"#,
        )
        .unwrap();
        assert_eq!(
            migrate_config_file(&v2, &[legacy]).unwrap(),
            MigrationOutcome::AlreadyConfigured
        );
        assert!(fs::read_to_string(&v2).unwrap().contains("CODEX_HOME"));
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn macos_binary_plist_migrates_update_switch_and_app_language() {
        let mut dict = plist::Dictionary::new();
        dict.insert("autoCheckUpdates".into(), plist::Value::Boolean(true));
        dict.insert(
            "AppleLanguages".into(),
            plist::Value::Array(vec!["ja".into(), "en-GB".into(), "ko-KR".into()]),
        );
        dict.insert("showRunner".into(), plist::Value::Boolean(false));
        let mut bytes = Vec::new();
        plist::Value::Dictionary(dict)
            .to_writer_binary(&mut bytes)
            .unwrap();

        let dir = temp_dir("mac");
        let legacy = dir.join("dev.seuput.TokenCat.plist");
        fs::write(&legacy, &bytes).unwrap();
        let settings = LegacySettings::load(&legacy).unwrap().unwrap();
        assert_eq!(settings.auto_check_updates, Some(true));
        assert_eq!(
            settings.language,
            Some(Language::En),
            "first Korean or English entry"
        );
        let base = HubConfig {
            auto_check_updates: false,
            ..HubConfig::default()
        };
        let (config, applied) = settings.apply_to(&base);
        assert_eq!(applied, ["auto_check_updates", "language"]);
        assert!(config.auto_check_updates);
        assert_eq!(config.language, Language::En);
        assert_eq!(fs::read(&legacy).unwrap(), bytes, "legacy plist untouched");
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn absent_and_broken_legacy_files() {
        let dir = temp_dir("absent");
        let v2 = dir.join("config.json");
        assert_eq!(
            migrate_config_file(&v2, &[dir.join("nope.json")]).unwrap(),
            MigrationOutcome::NoLegacySettings
        );
        assert!(!v2.exists());

        let broken = dir.join("settings.json");
        fs::write(&broken, "{ not json").unwrap();
        assert!(migrate_config_file(&v2, &[broken]).is_err());
        assert!(!v2.exists(), "nothing written from an unreadable file");

        let typed =
            LegacySettings::from_json(b"\xEF\xBB\xBF{\"autoCheckUpdates\":\"yes\"}").unwrap();
        assert_eq!(
            typed.auto_check_updates, None,
            "a value of another type counts as unset"
        );
        assert_eq!(typed.apply_to(&HubConfig::default()).1, Vec::<&str>::new());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn language_codes() {
        assert_eq!(language_from_code("ko"), Some(Language::Ko));
        assert_eq!(language_from_code("ko-KR"), Some(Language::Ko));
        assert_eq!(language_from_code("en_GB"), Some(Language::En));
        assert_eq!(language_from_code("kok"), None);
        assert_eq!(language_from_code("ja"), None);
    }
}
