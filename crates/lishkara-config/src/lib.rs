// SPDX-License-Identifier: GPL-3.0-or-later
//! Lishkara configuration: typed view of `~/.config/lishkara/lishkara.toml`, plus the
//! standard paths every Lishkara component uses.
//!
//! Missing files and missing keys fall back to defaults, so a config file that
//! only contains the keys a user changed is valid. See `docs/configuration.md`.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

pub mod shortcut;

/// D-Bus names shared by the service and its clients.
pub mod dbus {
    pub const BUS_NAME: &str = "io.github.abdulroufsidhu.Lishkara.Assist";
    pub const OBJECT_PATH: &str = "/io/github/abdulroufsidhu/Lishkara/Assist";
    pub const INTERFACE: &str = "io.github.abdulroufsidhu.Lishkara.Assist1";
}

/// Feature identifiers used across the D-Bus API and the config file.
pub mod feature {
    pub const OCR: &str = "ocr";
    pub const EXPLAIN: &str = "explain";
    /// Clean up, upscale, subject and eraser in Lishkara Viewer (~38 MB of models).
    pub const ENHANCE: &str = "enhance";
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
    pub agents: Agents,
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
    pub enhance: bool,
    pub describe: bool,
    pub speak: bool,
}

impl Default for Features {
    fn default() -> Self {
        Self {
            ocr: true,
            explain: true,
            enhance: true,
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
/// Pinned apps are kept in `~/.config/lishkara/dock.json`. See `docs/dock.md`.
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

/// Clipboard history (`lishkara-clipboard`). See `docs/clipboard.md`.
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

/// AI coding agents (Claude Code, Codex, …) started from the panel or
/// Super+Shift+A (`lishkara-agent`). See `docs/agents.md`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Agents {
    /// The agent to start: "claude", "codex", "opencode", … ("" = not
    /// chosen yet; the panel asks).
    pub default: String,
    /// The folder agents start in (`~` is your home folder).
    pub workdir: String,
    /// Offer "Diagnose" on a notification when a program crashes.
    pub crash_help: bool,
}

impl Default for Agents {
    fn default() -> Self {
        Self {
            default: String::new(),
            workdir: "~/Work".into(),
            crash_help: true,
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
            feature::ENHANCE => self.features.enhance,
            feature::DESCRIBE => self.features.describe,
            feature::SPEAK => self.features.speak,
            _ => false,
        }
    }
}

/// A value to store with [`Config::set`].
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Bool(bool),
    Str(String),
}

impl From<bool> for Value {
    fn from(b: bool) -> Self {
        Value::Bool(b)
    }
}

impl From<&str> for Value {
    fn from(s: &str) -> Self {
        Value::Str(s.into())
    }
}

impl From<String> for Value {
    fn from(s: String) -> Self {
        Value::Str(s)
    }
}

impl Config {
    /// Change settings in the user's config file, as `(section, key, value)`,
    /// keeping its comments and layout. A missing file starts from the
    /// shipped defaults (which document every key). Written atomically.
    pub fn set(changes: &[(&str, &str, Value)]) -> Result<()> {
        Self::set_in(&paths::config_file(), changes)
    }

    pub fn set_in(path: &Path, changes: &[(&str, &str, Value)]) -> Result<()> {
        let text = match std::fs::read_to_string(path) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => DEFAULT_FILE.to_string(),
            Err(e) => return Err(e).with_context(|| format!("cannot read {}", path.display())),
        };
        let text =
            edit(&text, changes).with_context(|| format!("cannot change {}", path.display()))?;
        let dir = path.parent().context("config path has no directory")?;
        std::fs::create_dir_all(dir).with_context(|| format!("cannot create {}", dir.display()))?;
        let tmp = path.with_extension("toml.new");
        std::fs::write(&tmp, &text).with_context(|| format!("cannot write {}", tmp.display()))?;
        std::fs::rename(&tmp, path).with_context(|| format!("cannot write {}", path.display()))
    }
}

/// The shipped config file: every key with its default and a comment.
pub const DEFAULT_FILE: &str = include_str!("../../../data/config/lishkara.toml");

/// Apply `changes` to config text. The result must still be a valid config.
fn edit(text: &str, changes: &[(&str, &str, Value)]) -> Result<String> {
    let mut doc: toml_edit::DocumentMut = text.parse()?;
    for (section, key, value) in changes {
        let table = doc
            .entry(section)
            .or_insert_with(toml_edit::table)
            .as_table_like_mut()
            .with_context(|| format!("[{section}] is not a table"))?;
        let new = match value {
            Value::Bool(b) => toml_edit::Value::from(*b),
            Value::Str(s) => toml_edit::Value::from(s.as_str()),
        };
        match table.get_mut(key).and_then(|i| i.as_value_mut()) {
            // Keep the spacing and the comment after the value.
            Some(old) => {
                let decor = old.decor().clone();
                *old = new;
                *old.decor_mut() = decor;
            }
            None => {
                table.insert(key, toml_edit::value(new));
            }
        }
    }
    let text = doc.to_string();
    Config::parse(&text)?;
    Ok(text)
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

    /// `~/.config/lishkara`
    pub fn config_dir() -> PathBuf {
        xdg("XDG_CONFIG_HOME", ".config").join("lishkara")
    }

    /// `$LISHKARA_CONFIG` or `~/.config/lishkara/lishkara.toml`
    pub fn config_file() -> PathBuf {
        std::env::var_os("LISHKARA_CONFIG")
            .map(PathBuf::from)
            .unwrap_or_else(|| config_dir().join("lishkara.toml"))
    }

    /// `~/.config/lishkara/style.css`
    pub fn user_css() -> PathBuf {
        config_dir().join("style.css")
    }

    /// `~/.local/share/lishkara`
    pub fn data_dir() -> PathBuf {
        xdg("XDG_DATA_HOME", ".local/share").join("lishkara")
    }

    /// `~/.local/share/lishkara/models`
    pub fn models_dir() -> PathBuf {
        data_dir().join("models")
    }

    /// `~/.local/state/lishkara`: logs and learned measurements.
    pub fn state_dir() -> PathBuf {
        xdg("XDG_STATE_HOME", ".local/state").join("lishkara")
    }

    /// `~/.local/libexec/lishkara`: helper programs (e.g. `llama-server`).
    pub fn libexec_dir() -> PathBuf {
        home().join(".local/libexec/lishkara")
    }
}

/// Convenience re-export so callers can write `lishkara_config::config_file()`.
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
        Config::parse(DEFAULT_FILE).unwrap();
    }

    #[test]
    fn set_keeps_comments_and_changes_only_the_value() {
        let text = "# mine\n[llm]\nshort_model = \"auto\"   # note\n";
        let out = edit(
            text,
            &[
                ("llm", "short_model", "bonsai-4b".into()),
                ("intelligence", "enabled", false.into()),
            ],
        )
        .unwrap();
        assert!(out.starts_with("# mine\n[llm]\nshort_model = \"bonsai-4b\"   # note\n"));
        let c = Config::parse(&out).unwrap();
        assert_eq!(c.llm.short_model, "bonsai-4b");
        assert!(!c.intelligence.enabled);
    }

    #[test]
    fn set_creates_the_file_from_the_defaults() {
        let dir = std::env::temp_dir().join(format!("lishkara-config-test-{}", std::process::id()));
        let path = dir.join("lishkara.toml");
        Config::set_in(&path, &[("features", "explain", false.into())]).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("master switch"));
        assert!(!Config::parse(&text).unwrap().features.explain);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
