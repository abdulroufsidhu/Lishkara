// SPDX-License-Identifier: GPL-3.0-or-later
//! Noor configuration: typed view of `~/.config/noor/noor.toml`, plus the
//! standard paths every Noor component uses.
//!
//! Missing files and missing keys fall back to defaults, so a config file that
//! only contains the keys a user changed is valid. See `docs/configuration.md`.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

/// D-Bus names shared by the service and its clients.
pub mod dbus {
    pub const BUS_NAME: &str = "io.github.abdulroufsidhu.Noor.Assist";
    pub const OBJECT_PATH: &str = "/io/github/abdulroufsidhu/Noor/Assist";
    pub const INTERFACE: &str = "io.github.abdulroufsidhu.Noor.Assist1";
}

/// Feature identifiers used across the D-Bus API and the config file.
pub mod feature {
    pub const OCR: &str = "ocr";
    pub const EXPLAIN: &str = "explain";
    pub const DESCRIBE: &str = "describe";
    pub const SPEAK: &str = "speak";
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub intelligence: Intelligence,
    pub features: Features,
    pub assist: Assist,
    pub ocr: Ocr,
    pub llm: Llm,
    pub shell: Shell,
    pub dock: Dock,
    pub clipboard: Clipboard,
    pub hardware: Hardware,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Intelligence {
    /// Master switch. When false, assistd refuses every request.
    pub enabled: bool,
}

impl Default for Intelligence {
    fn default() -> Self {
        Self { enabled: true }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Features {
    pub ocr: bool,
    pub explain: bool,
    pub describe: bool,
    pub speak: bool,
}

impl Default for Features {
    fn default() -> Self {
        Self {
            ocr: true,
            explain: true,
            describe: false,
            speak: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Assist {
    /// Inference threads. 0 = number of physical cores.
    pub threads: usize,
    /// Unload an engine after this many idle seconds.
    pub engine_idle_seconds: u64,
    /// Exit assistd when nothing is loaded for this many seconds.
    pub exit_idle_seconds: u64,
}

impl Default for Assist {
    fn default() -> Self {
        Self {
            threads: 0,
            engine_idle_seconds: 300,
            exit_idle_seconds: 600,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Ocr {
    /// Show a desktop notification after copying text.
    pub notify: bool,
}

impl Default for Ocr {
    fn default() -> Self {
        Self { notify: true }
    }
}

/// The text model engine behind Explain, Summarize, Translate and Ask.
/// See `docs/explain.md`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Llm {
    /// Path to `llama-server`. Empty = search the standard locations.
    pub server: String,
    /// Model for short inputs: a catalog id, or "auto" (picked per machine).
    pub short_model: String,
    /// Model for long inputs: a catalog id, or "auto".
    pub long_model: String,
    /// Inputs longer than this (estimated tokens) go to `long_model`, until
    /// measured speeds are known; then the faster predicted model wins.
    pub long_input_tokens: usize,
    /// Context window in tokens (input + output). Bigger costs RAM.
    pub context: usize,
    /// Upper limit on answer length, in tokens.
    pub max_output_tokens: usize,
    /// Target language for Translate.
    pub translate_to: String,
    /// Attention cache format: "q8_0" (half the memory of "f16", same speed).
    pub kv_cache: String,
}

impl Default for Llm {
    fn default() -> Self {
        Self {
            server: String::new(),
            short_model: "auto".into(),
            long_model: "auto".into(),
            long_input_tokens: 600,
            context: 4096,
            max_output_tokens: 768,
            translate_to: "English".into(),
            kv_cache: "q8_0".into(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Position {
    Top,
    Bottom,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Shell {
    pub position: Position,
    pub height: i32,
    /// false = every CSS transition and animation is disabled.
    pub animations: bool,
    /// Modules in display order. Unknown names are ignored with a warning.
    pub modules: Vec<String>,
    /// strftime-style format for the clock module.
    pub clock_format: String,
}

/// The dock at the bottom of the screen: pinned and running apps.
/// Pinned apps are kept in `~/.config/noor/dock.json`. See `docs/dock.md`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Dock {
    pub enabled: bool,
    /// App icon size in pixels.
    pub icon_size: i32,
    /// Hide the dock until the pointer touches the bottom edge. When false,
    /// windows are kept clear of it.
    pub autohide: bool,
}

impl Default for Dock {
    fn default() -> Self {
        Self {
            enabled: true,
            icon_size: 44,
            autohide: false,
        }
    }
}

/// Clipboard history (`noor-clipboard`). See `docs/clipboard.md`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Clipboard {
    /// Record what you copy. When false, nothing new is saved.
    pub enabled: bool,
    /// How many items to keep, not counting pinned ones.
    pub max_items: usize,
    /// Read the text in copied images (OCR, on this machine).
    pub ocr: bool,
}

impl Default for Clipboard {
    fn default() -> Self {
        Self {
            enabled: true,
            max_items: 200,
            ocr: true,
        }
    }
}

impl Default for Shell {
    fn default() -> Self {
        Self {
            position: Position::Top,
            height: 32,
            animations: true,
            modules: [
                "workspaces",
                "clock",
                "intelligence",
                "network",
                "volume",
                "battery",
            ]
            .map(String::from)
            .to_vec(),
            clock_format: "%a %d %b  %H:%M".into(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Hardware {
    /// "auto" or a tier name: essential, lite, full, accelerated.
    pub tier: String,
}

impl Default for Hardware {
    fn default() -> Self {
        Self {
            tier: "auto".into(),
        }
    }
}

impl Config {
    /// Load the user's config. A missing file means "all defaults".
    pub fn load() -> Result<Self> {
        Self::load_from(&paths::config_file())
    }

    pub fn load_from(path: &Path) -> Result<Self> {
        match std::fs::read_to_string(path) {
            Ok(text) => {
                Self::parse(&text).with_context(|| format!("invalid config {}", path.display()))
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(e).with_context(|| format!("cannot read {}", path.display())),
        }
    }

    pub fn parse(text: &str) -> Result<Self> {
        Ok(toml::from_str(text)?)
    }

    /// Whether a feature may be used: master switch and the feature's own switch.
    pub fn feature_enabled(&self, name: &str) -> bool {
        if !self.intelligence.enabled {
            return false;
        }
        match name {
            feature::OCR => self.features.ocr,
            feature::EXPLAIN => self.features.explain,
            feature::DESCRIBE => self.features.describe,
            feature::SPEAK => self.features.speak,
            _ => false,
        }
    }
}

/// Standard locations (XDG base directories).
pub mod paths {
    use std::path::PathBuf;

    fn home() -> PathBuf {
        std::env::var_os("HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| "/".into())
    }

    fn xdg(var: &str, fallback: &str) -> PathBuf {
        std::env::var_os(var)
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .unwrap_or_else(|| home().join(fallback))
    }

    /// `~/.config/noor`
    pub fn config_dir() -> PathBuf {
        xdg("XDG_CONFIG_HOME", ".config").join("noor")
    }

    /// `$NOOR_CONFIG` or `~/.config/noor/noor.toml`
    pub fn config_file() -> PathBuf {
        std::env::var_os("NOOR_CONFIG")
            .map(PathBuf::from)
            .unwrap_or_else(|| config_dir().join("noor.toml"))
    }

    /// `~/.config/noor/style.css`
    pub fn user_css() -> PathBuf {
        config_dir().join("style.css")
    }

    /// `~/.local/share/noor`
    pub fn data_dir() -> PathBuf {
        xdg("XDG_DATA_HOME", ".local/share").join("noor")
    }

    /// `~/.local/share/noor/models`
    pub fn models_dir() -> PathBuf {
        data_dir().join("models")
    }

    /// `~/.local/state/noor`: logs and learned measurements.
    pub fn state_dir() -> PathBuf {
        xdg("XDG_STATE_HOME", ".local/state").join("noor")
    }

    /// `~/.local/libexec/noor`: helper programs (e.g. `llama-server`).
    pub fn libexec_dir() -> PathBuf {
        home().join(".local/libexec/noor")
    }
}

/// Convenience re-export so callers can write `noor_config::config_file()`.
pub fn config_file() -> PathBuf {
    paths::config_file()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_file_is_all_defaults() {
        let c = Config::parse("").unwrap();
        assert!(c.intelligence.enabled);
        assert!(c.features.ocr);
        assert!(c.features.explain);
        assert_eq!(c.llm.short_model, "auto");
        assert_eq!(c.llm.context, 4096);
        assert_eq!(c.assist.engine_idle_seconds, 300);
        assert_eq!(c.shell.position, Position::Top);
    }

    #[test]
    fn partial_file_overrides_only_given_keys() {
        let c = Config::parse("[shell]\nposition = \"bottom\"\n[assist]\nthreads = 2\n").unwrap();
        assert_eq!(c.shell.position, Position::Bottom);
        assert_eq!(c.shell.height, 32);
        assert_eq!(c.assist.threads, 2);
        assert_eq!(c.assist.exit_idle_seconds, 600);
    }

    #[test]
    fn master_switch_disables_every_feature() {
        let c = Config::parse("[intelligence]\nenabled = false\n").unwrap();
        assert!(!c.feature_enabled(feature::OCR));
    }

    #[test]
    fn unknown_feature_is_disabled() {
        assert!(!Config::default().feature_enabled("teleport"));
    }

    #[test]
    fn shipped_default_config_parses() {
        let text = include_str!("../../../data/config/noor.toml");
        Config::parse(text).unwrap();
    }
}
