//! Verdant's configuration file, paths and defaults.
//!
//! Configuration is deliberately small: the interface language and the guardian's name.
//! Product code reads these values; it never embeds them. Unknown keys are ignored so a
//! newer config file remains usable with an older binary.
//!
//! # Location
//!
//! `VERDANT_CONFIG` wins. Otherwise the file lives under the XDG config directory:
//! `$XDG_CONFIG_HOME/verdant/config.toml`, or `~/.config/verdant/config.toml`.
//!
//! # Example
//!
//! ```no_run
//! use verdant_config::Config;
//!
//! let config = Config::load(verdant_config::config_path())?;
//! println!("guardian: {}", config.guardian.name);
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```

#![deny(missing_docs)]

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Guardian name used when the config file is missing or leaves it empty.
pub const DEFAULT_GUARDIAN_NAME: &str = "Hortelado";

/// Language preference used when none is configured.
pub const DEFAULT_LANGUAGE: &str = "auto";

const DEFAULT_CONFIG: &str = r#"# Verdant configuration
#
# ui.language: "auto" follows the system locale. Use "en" or "es" to pin it.
[ui]
language = "auto"

# The local guardian's name. It is data, not product copy.
[guardian]
name = "Hortelado"
"#;

/// Everything the config file can carry.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// Interface preferences.
    pub ui: UiConfig,
    /// Guardian settings.
    pub guardian: GuardianConfig,
}

/// Interface preferences.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct UiConfig {
    /// `auto`, `en` or `es`. Unknown values fall back to `auto`.
    pub language: String,
}

impl Default for UiConfig {
    fn default() -> Self {
        Self {
            language: DEFAULT_LANGUAGE.to_owned(),
        }
    }
}

/// Guardian settings.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct GuardianConfig {
    /// Name shown in the interface and the garden.
    pub name: String,
}

impl Default for GuardianConfig {
    fn default() -> Self {
        Self {
            name: DEFAULT_GUARDIAN_NAME.to_owned(),
        }
    }
}

/// Failure while reading or writing the config file.
#[derive(Debug, Error)]
pub enum ConfigError {
    /// The file could not be read or written.
    #[error("config I/O failed: {0}")]
    Io(String),
    /// The file is not valid TOML for Verdant.
    #[error("config parse failed: {0}")]
    Parse(String),
}

impl Config {
    /// Reads a config file, applying defaults for missing fields.
    ///
    /// A missing file is not an error: it yields the defaults. Unknown keys are ignored.
    ///
    /// # Errors
    ///
    /// Returns [`ConfigError::Io`] when the file exists but cannot be read, and
    /// [`ConfigError::Parse`] when it is not valid TOML for this schema.
    pub fn load(path: impl AsRef<Path>) -> Result<Self, ConfigError> {
        let text = match std::fs::read_to_string(path) {
            Ok(text) => text,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Ok(Self::default().normalized());
            }
            Err(error) => return Err(ConfigError::Io(error.to_string())),
        };

        let config: Self =
            toml::from_str(&text).map_err(|error| ConfigError::Parse(error.to_string()))?;

        Ok(config.normalized())
    }

    /// Returns the effective language preference (`auto`, `en` or `es`).
    pub fn language(&self) -> &str {
        &self.ui.language
    }

    fn normalized(mut self) -> Self {
        let language = self.ui.language.trim().to_ascii_lowercase();
        self.ui.language = match language.as_str() {
            "auto" | "en" | "es" => language,
            _ => DEFAULT_LANGUAGE.to_owned(),
        };

        let name = self.guardian.name.trim();
        self.guardian.name = if name.is_empty() {
            DEFAULT_GUARDIAN_NAME.to_owned()
        } else {
            name.to_owned()
        };

        self
    }
}

/// Returns the config file path for this run.
pub fn config_path() -> PathBuf {
    if let Some(path) = std::env::var_os("VERDANT_CONFIG") {
        return PathBuf::from(path);
    }

    let xdg = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from);
    let home = std::env::var_os("HOME").map(PathBuf::from);

    resolve_config_path(xdg.as_deref(), home.as_deref())
}

/// Root data directory for Verdant.
///
/// `XDG_DATA_HOME` wins; otherwise this is `~/.local/share`. Both the graphical app and
/// the CLI read the same path, so they always open the same store.
pub fn data_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("XDG_DATA_HOME") {
        return PathBuf::from(dir);
    }

    if let Some(home) = std::env::var_os("HOME") {
        return PathBuf::from(home).join(".local").join("share");
    }

    PathBuf::from(".")
}

/// Resolves a database file under the data directory.
///
/// `VERDANT_DB` overrides the path for both binaries. The caller chooses `verdant.db` or
/// `demo.db`; the CLI always uses the real store.
pub fn database_path(file_name: &str) -> PathBuf {
    if let Some(path) = std::env::var_os("VERDANT_DB") {
        return PathBuf::from(path);
    }

    data_dir().join("verdant").join(file_name)
}

/// Directory where Markdown exports are written.
///
/// `VERDANT_EXPORT_DIR` wins. Otherwise exports live under the data directory, in
/// `$XDG_DATA_HOME/verdant/exports`, so a remove-and-reinstall never loses user notes.
pub fn export_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("VERDANT_EXPORT_DIR") {
        return PathBuf::from(dir);
    }

    data_dir().join("verdant").join("exports")
}

/// Writes a commented default config when the file does not exist.
///
/// Returns `true` when the file was created and `false` when it was already there.
///
/// # Errors
///
/// Returns [`ConfigError::Io`] when the directory or file cannot be written.
pub fn install_default(path: impl AsRef<Path>) -> Result<bool, ConfigError> {
    let path = path.as_ref();

    if path.exists() {
        return Ok(false);
    }

    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent).map_err(|error| ConfigError::Io(error.to_string()))?;
        }
    }

    std::fs::write(path, DEFAULT_CONFIG).map_err(|error| ConfigError::Io(error.to_string()))?;

    Ok(true)
}

fn resolve_config_path(xdg: Option<&Path>, home: Option<&Path>) -> PathBuf {
    if let Some(xdg) = xdg {
        return xdg.join("verdant").join("config.toml");
    }

    if let Some(home) = home {
        return home.join(".config").join("verdant").join("config.toml");
    }

    PathBuf::from("verdant.toml")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_path(name: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system clock after the epoch")
            .as_nanos();

        std::env::temp_dir()
            .join(format!("verdant-config-{}-{nanos}", std::process::id()))
            .join(name)
    }

    #[test]
    fn defaults_are_calm_and_named() {
        let config = Config::default().normalized();

        assert_eq!(config.language(), "auto");
        assert_eq!(config.guardian.name, "Hortelado");
    }

    #[test]
    fn partial_files_keep_defaults() {
        let config: Config = toml::from_str("[ui]\nlanguage = \"es\"\n").expect("parse");

        assert_eq!(config.language(), "es");
        assert_eq!(config.guardian.name, "Hortelado");
    }

    #[test]
    fn unknown_language_and_empty_name_fall_back() {
        let config: Config =
            toml::from_str("[ui]\nlanguage = \"fr\"\n[guardian]\nname = \"  \"\n").expect("parse");
        let config = config.normalized();

        assert_eq!(config.language(), "auto");
        assert_eq!(config.guardian.name, "Hortelado");
    }

    #[test]
    fn install_and_reload_round_trip() {
        let path = temp_path("config.toml");

        assert!(install_default(&path).expect("install"));
        assert!(!install_default(&path).expect("already installed"));

        let config = Config::load(&path).expect("load");

        assert_eq!(config, Config::default());
    }

    #[test]
    fn missing_file_yields_defaults() {
        let path = temp_path("absent.toml");

        assert_eq!(Config::load(path).expect("load"), Config::default());
    }

    #[test]
    fn path_prefers_xdg_then_home() {
        let xdg = Path::new("/xdg");
        let home = Path::new("/home/user");

        assert_eq!(
            resolve_config_path(Some(xdg), Some(home)),
            PathBuf::from("/xdg/verdant/config.toml")
        );
        assert_eq!(
            resolve_config_path(None, Some(home)),
            PathBuf::from("/home/user/.config/verdant/config.toml")
        );
    }

    #[test]
    fn unknown_keys_do_not_fail() {
        let config: Config =
            toml::from_str("[ui]\nlanguage = \"en\"\n[future]\nflag = true\n").expect("parse");

        assert_eq!(config.language(), "en");
    }
}
