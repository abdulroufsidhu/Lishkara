// SPDX-License-Identifier: GPL-3.0-or-later
//! The settings page shown from the clipboard history (⚙): turn Lishkara's
//! on-device AI on or off, choose features and the text model, download or
//! remove models, and switch the clipboard history itself on or off and
//! choose its shortcut.
//!
//! A component, not an app: the host shows [`AiSettings::view`], passes
//! messages to [`AiSettings::update`] and runs the tasks it returns.
//!
//! Every change is saved to `~/.config/lishkara/lishkara.toml` at once (keeping its
//! comments), then `lishkara-assistd` is restarted so it uses the new settings.

use std::collections::HashMap;
use std::process::{Command, Stdio};

use cosmic::iced::keyboard::{Key, Modifiers, key::Named};
use cosmic::iced::{self, Alignment, Task};
use cosmic::widget::{self, settings};
use cosmic::{Element, theme};
use lishkara_config::shortcut::{self, Shortcut};
use lishkara_config::{Config, Value, feature, paths};
use lishkara_hwprobe::Tier;
use lishkara_models::{Catalog, DownloadPolicy, Model};

/// The text-model choice offered in the dropdown.
#[derive(Clone, Debug, PartialEq)]
enum Choice {
    Auto,
    Model(String),
    /// Different models for short and long text, set in lishkara.toml.
    Custom,
}

pub struct AiSettings {
    config: Config,
    catalog: Catalog,
    tier: Tier,
    /// Dropdown entries and what each one means.
    choices: Vec<Choice>,
    labels: Vec<String>,
    languages: Vec<String>,
    /// Downloads in progress: model id → fraction done.
    downloading: HashMap<String, f32>,
    /// The clipboard history's shortcut.
    shortcut: Option<Shortcut>,
    /// Waiting for the new shortcut to be pressed.
    recording: bool,
    /// Why the last shortcut pressed can't be used.
    shortcut_note: Option<String>,
    /// The last problem, shown at the top.
    error: Option<String>,
}

/// The program the clipboard history shortcut starts.
const CLIPBOARD: &str = "lishkara-clipboard";

/// A key press as COSMIC writes shortcuts (`[Super, Shift]`, `"v"`), or why
/// it can't be one. `None`: only a modifier so far, keep waiting.
fn shortcut_from(key: &Key, modifiers: Modifiers) -> Option<Result<Shortcut, String>> {
    let name = match key.as_ref() {
        Key::Character(c) => match c.to_lowercase().as_str() {
            c if c.chars().count() == 1 && c.chars().all(|ch| ch.is_alphanumeric()) => {
                c.to_string()
            }
            " " => "space".into(),
            "," => "comma".into(),
            "." => "period".into(),
            "/" => "slash".into(),
            ";" => "semicolon".into(),
            "'" => "apostrophe".into(),
            "[" => "bracketleft".into(),
            "]" => "bracketright".into(),
            "\\" => "backslash".into(),
            "-" => "minus".into(),
            "=" => "equal".into(),
            "`" => "grave".into(),
            _ => return Some(Err("That key can't be used; try a letter.".into())),
        },
        Key::Named(n) => match n {
            Named::Shift | Named::Control | Named::Alt | Named::Super | Named::Meta => {
                return None;
            }
            Named::Enter => "Return".into(),
            Named::Tab => "Tab".into(),
            Named::Insert => "Insert".into(),
            Named::Delete => "Delete".into(),
            Named::Home => "Home".into(),
            Named::End => "End".into(),
            Named::PageUp => "Page_Up".into(),
            Named::PageDown => "Page_Down".into(),
            Named::ArrowLeft => "Left".into(),
            Named::ArrowRight => "Right".into(),
            Named::ArrowUp => "Up".into(),
            Named::ArrowDown => "Down".into(),
            Named::PrintScreen => "Print".into(),
            other => match format!("{other:?}") {
                f if f.len() <= 3 && f.starts_with('F') => f,
                _ => return Some(Err("That key can't be used; try a letter.".into())),
            },
        },
        _ => return Some(Err("That key can't be used; try a letter.".into())),
    };
    let mut mods = Vec::new();
    if modifiers.logo() {
        mods.push("Super");
    }
    if modifiers.control() {
        mods.push("Ctrl");
    }
    if modifiers.alt() {
        mods.push("Alt");
    }
    if modifiers.shift() {
        mods.push("Shift");
    }
    let function_key = name.len() <= 3 && name.starts_with('F') && name.len() > 1;
    if !function_key && !mods.iter().any(|m| *m != "Shift") {
        return Some(Err(
            "Hold Super, Ctrl or Alt with it, so typing never opens the history.".into(),
        ));
    }
    Some(Ok(Shortcut::new(&mods, &name)))
}

#[derive(Clone, Debug)]
pub enum Msg {
    Intelligence(bool),
    ClipboardHistory(bool),
    Feature(&'static str, bool),
    ClipboardOcr(bool),
    Model(usize),
    Language(usize),
    Download(String),
    Progress(String, f32),
    Downloaded(String, Result<(), String>),
    Remove(String),
    /// Wait for the new shortcut to be pressed.
    RecordShortcut,
    /// A key press, while recording (the host passes them on).
    Pressed(Key, Modifiers),
    DismissError,
}

/// Languages offered for Translate (the configured one is added if missing).
const LANGUAGES: [&str; 14] = [
    "English",
    "Urdu",
    "Arabic",
    "Hindi",
    "Bengali",
    "Chinese",
    "Spanish",
    "French",
    "German",
    "Turkish",
    "Indonesian",
    "Japanese",
    "Russian",
    "Portuguese",
];

impl Default for AiSettings {
    fn default() -> Self {
        Self::new()
    }
}

impl AiSettings {
    /// Read the current settings.
    pub fn new() -> Self {
        let (config, error) = match Config::load() {
            Ok(c) => (c, None),
            Err(e) => (
                Config::default(),
                Some(format!(
                    "Your settings file has a mistake, so the defaults are shown: {e:#}"
                )),
            ),
        };
        let tier =
            Tier::parse(&config.hardware.tier).unwrap_or_else(|| lishkara_hwprobe::probe().tier());
        let mut page = AiSettings {
            config,
            catalog: Catalog::builtin(),
            tier,
            choices: Vec::new(),
            labels: Vec::new(),
            languages: Vec::new(),
            downloading: HashMap::new(),
            shortcut: None,
            recording: false,
            shortcut_note: None,
            error,
        };
        page.refresh_choices();
        page.refresh_shortcut();
        page
    }

    pub fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Intelligence(on) => {
                self.config.intelligence.enabled = on;
                self.save(&[("intelligence", "enabled", on.into())]);
            }
            Msg::ClipboardHistory(on) => {
                self.config.clipboard.enabled = on;
                self.save(&[("clipboard", "enabled", on.into())]);
            }
            Msg::Feature(name, on) => {
                match name {
                    feature::OCR => self.config.features.ocr = on,
                    feature::EXPLAIN => self.config.features.explain = on,
                    feature::ENHANCE => self.config.features.enhance = on,
                    _ => return Task::none(),
                }
                self.save(&[("features", name, on.into())]);
            }
            Msg::ClipboardOcr(on) => {
                self.config.clipboard.ocr = on;
                self.save(&[("clipboard", "ocr", on.into())]);
            }
            Msg::Model(i) => {
                let id = match self.choices.get(i) {
                    Some(Choice::Auto) => "auto".to_string(),
                    Some(Choice::Model(id)) => id.clone(),
                    _ => return Task::none(),
                };
                self.config.llm.short_model = id.clone();
                self.config.llm.long_model = id.clone();
                self.save(&[
                    ("llm", "short_model", id.clone().into()),
                    ("llm", "long_model", id.into()),
                ]);
                self.refresh_choices();
            }
            Msg::Language(i) => {
                if let Some(lang) = self.languages.get(i).cloned() {
                    self.config.llm.translate_to = lang.clone();
                    self.save(&[("llm", "translate_to", lang.into())]);
                }
            }
            Msg::Download(id) => {
                let Some(model) = self.catalog.by_id(&id).cloned() else {
                    return Task::none();
                };
                if self.downloading.contains_key(&id) {
                    return Task::none();
                }
                self.downloading.insert(id, 0.0);
                return download(model);
            }
            Msg::Progress(id, done) => {
                if let Some(d) = self.downloading.get_mut(&id) {
                    *d = done;
                }
            }
            Msg::Downloaded(id, result) => {
                self.downloading.remove(&id);
                if let Err(e) = result {
                    self.error = Some(format!("Couldn't download {}: {e}", self.name(&id)));
                }
                self.refresh_choices();
            }
            Msg::Remove(id) => {
                if let Some(model) = self.catalog.by_id(&id)
                    && let Err(e) = lishkara_models::remove(model, &paths::models_dir())
                {
                    self.error = Some(format!("Couldn't remove {}: {e:#}", model.display_name()));
                }
                self.refresh_choices();
            }
            Msg::RecordShortcut => {
                self.recording = true;
                self.shortcut_note = None;
            }
            Msg::Pressed(key, modifiers) => {
                if !self.recording {
                    return Task::none();
                }
                if key == Key::Named(Named::Escape) {
                    self.recording = false;
                    return Task::none();
                }
                match shortcut_from(&key, modifiers) {
                    None => {}
                    Some(Err(why)) => self.shortcut_note = Some(why),
                    Some(Ok(s)) => {
                        if let Some(user) = shortcut::taken_by(&s, CLIPBOARD) {
                            self.shortcut_note =
                                Some(format!("{} is already used ({user}).", s.label()));
                            return Task::none();
                        }
                        self.recording = false;
                        // Next to this program, where the package installed both.
                        let command = std::env::current_exe()
                            .ok()
                            .and_then(|p| p.parent().map(|d| d.join(CLIPBOARD)))
                            .filter(|p| p.is_file())
                            .map_or_else(|| CLIPBOARD.to_string(), |p| p.display().to_string());
                        if let Err(e) = shortcut::set(&command, "Clipboard history", &s) {
                            self.error = Some(format!("Couldn't change the shortcut: {e:#}"));
                        }
                        self.refresh_shortcut();
                    }
                }
            }
            Msg::DismissError => self.error = None,
        }
        Task::none()
    }

    /// The page's content (the host adds scrolling and a frame).
    pub fn view(&self) -> Element<'_, Msg> {
        let space = theme::spacing();
        let on = self.config.intelligence.enabled;
        let mut page = widget::column::with_capacity(7).spacing(space.space_l);

        if let Some(e) = &self.error {
            page = page.push(widget::warning(e.as_str()).on_close(Msg::DismissError));
        }

        page = page.push(
            settings::section().title("AI").add(
                settings::item::builder("Use AI on this computer")
                    .description(
                        "Reads text in images and explains, summarizes and translates text. \
                         Everything runs on this computer; nothing is sent anywhere. \
                         Off: no model is ever loaded.",
                    )
                    .toggler(on, Msg::Intelligence),
            ),
        );

        // Feature switches work only while AI is on.
        let when_on = |f: fn(bool) -> Msg| on.then_some(f);
        page = page.push(
            settings::section()
                .title("Features")
                .add(
                    settings::item::builder("Read text in images")
                        .description(format!(
                            "Select and copy text in screenshots and pictures (Live Text). {}",
                            self.size_of_feature(feature::OCR)
                        ))
                        .toggler_maybe(
                            self.config.features.ocr,
                            when_on(|b| Msg::Feature(feature::OCR, b)),
                        ),
                )
                .add(
                    settings::item::builder("Read copied images")
                        .description(
                            "The clipboard history reads the text in images as you copy them, \
                             so you can search for it.",
                        )
                        .toggler_maybe(
                            self.config.clipboard.ocr,
                            (on && self.config.features.ocr).then_some(Msg::ClipboardOcr),
                        ),
                )
                .add(
                    settings::item::builder("Explain, summarize and translate")
                        .description(
                            "Ask Lishkara about selected or copied text. Uses the text model below.",
                        )
                        .toggler_maybe(
                            self.config.features.explain,
                            when_on(|b| Msg::Feature(feature::EXPLAIN, b)),
                        ),
                )
                .add(
                    settings::item::builder("Enhance pictures")
                        .description(format!(
                            "Clean up, upscale, copy the subject, blur the background and \
                             erase objects in Lishkara Viewer. {}",
                            self.size_of_feature(feature::ENHANCE)
                        ))
                        .toggler_maybe(
                            self.config.features.enhance,
                            when_on(|b| Msg::Feature(feature::ENHANCE, b)),
                        ),
                ),
        );

        if on && self.config.features.explain {
            page = page.push(self.text_model_section());
        }
        page = page.push(self.models_section());
        page = page.push(
            settings::section()
                .title("Clipboard history")
                .add(
                    settings::item::builder("Save what you copy")
                        .description(
                            "Off: nothing new is saved; what's already saved stays until you \
                             clear it.",
                        )
                        .toggler(self.config.clipboard.enabled, Msg::ClipboardHistory),
                )
                .add(self.shortcut_item()),
        );
        page.into()
    }
}

impl AiSettings {
    fn text_model_section(&self) -> Element<'_, Msg> {
        let selected = self.selected_choice();
        let in_use = self.text_models();
        let missing: Vec<&Model> = in_use
            .iter()
            .copied()
            .filter(|m| !m.is_installed())
            .collect();
        let description = match (in_use.as_slice(), missing.as_slice()) {
            ([], _) => "No text model suits this computer; choose one to use anyway.".to_string(),
            (_, []) => in_use
                .iter()
                .map(|m| format!("{}: {}", m.display_name(), purpose(m)))
                .collect::<Vec<_>>()
                .join(". "),
            (_, missing) => format!(
                "Needs a download of {}.",
                size(missing.iter().map(|m| m.size_bytes).sum())
            ),
        };
        let mut control = widget::row::with_capacity(2)
            .spacing(theme::spacing().space_xs)
            .align_y(Alignment::Center);
        if let Some(m) = missing.first() {
            control = control.push(self.download_button(m));
        }
        control = control.push(widget::dropdown(&self.labels, selected, Msg::Model));

        let language = self
            .languages
            .iter()
            .position(|l| *l == self.config.llm.translate_to);
        settings::section()
            .title("Text model")
            .add(
                settings::item::builder("Model")
                    .description(description)
                    .control(control),
            )
            .add(
                settings::item::builder("Translate into").control(widget::dropdown(
                    &self.languages,
                    language,
                    Msg::Language,
                )),
            )
            .into()
    }

    fn models_section(&self) -> Element<'_, Msg> {
        let used: u64 = self
            .catalog
            .models
            .iter()
            .filter(|m| m.is_installed())
            .map(|m| m.size_bytes)
            .sum();
        let mut section =
            settings::section().title(format!("Downloaded models · {} on disk", size(used)));
        for m in &self.catalog.models {
            let installed = m.is_installed();
            let in_use = self.in_use(m);
            let state = if let Some(done) = self.downloading.get(&m.id) {
                format!("Downloading… {:.0}%", done * 100.0)
            } else if installed && in_use {
                "Downloaded · in use".into()
            } else if installed {
                "Downloaded · not in use".into()
            } else if in_use {
                "Not downloaded yet · needed".into()
            } else if !m.suits(self.tier) {
                "Not downloaded · may be slow on this computer".into()
            } else {
                "Not downloaded".into()
            };
            let control: Element<Msg> = if self.downloading.contains_key(&m.id) {
                widget::text::body("").into()
            } else if installed {
                widget::tooltip(
                    widget::button::destructive("Remove")
                        .on_press_maybe((!in_use).then(|| Msg::Remove(m.id.clone()))),
                    widget::text::body(if in_use {
                        "In use: choose another model or turn the feature off first"
                    } else {
                        "Delete this model to free disk space"
                    }),
                    widget::tooltip::Position::Top,
                )
                .into()
            } else {
                self.download_button(m)
            };
            section = section.add(
                settings::item::builder(m.display_name().to_string())
                    .description(format!(
                        "{} · {} · {state}",
                        capitalized(purpose(m)),
                        size(m.size_bytes)
                    ))
                    .control(control),
            );
        }
        section.into()
    }

    fn download_button(&self, m: &Model) -> Element<'_, Msg> {
        let busy = self.downloading.contains_key(&m.id);
        widget::button::suggested("Download")
            .on_press_maybe((!busy).then(|| Msg::Download(m.id.clone())))
            .into()
    }

    /// Save changes and have `lishkara-assistd` pick them up.
    fn save(&mut self, changes: &[(&str, &str, Value)]) {
        match Config::set(changes) {
            Ok(()) => restart_assistd(),
            Err(e) => self.error = Some(format!("Couldn't save the setting: {e:#}")),
        }
    }

    /// Rebuild the model dropdown (labels show what "Automatic" picks).
    fn refresh_choices(&mut self) {
        let auto: Vec<String> = ["short", "long"]
            .iter()
            .filter_map(|role| self.catalog.resolve("llama", role, "auto", self.tier).ok())
            .map(|m| m.display_name().to_string())
            .collect();
        let mut auto_label = "Automatic".to_string();
        if !auto.is_empty() {
            auto_label = format!("Automatic ({})", auto.join(" + "));
        }
        self.choices = vec![Choice::Auto];
        self.labels = vec![auto_label];
        for m in self.catalog.models.iter().filter(|m| m.engine == "llama") {
            self.choices.push(Choice::Model(m.id.clone()));
            self.labels
                .push(format!("{} ({})", m.display_name(), size(m.size_bytes)));
        }
        if self.selected_choice().is_none() {
            self.choices.push(Choice::Custom);
            self.labels.push(format!(
                "Custom: {} + {}",
                self.config.llm.short_model, self.config.llm.long_model
            ));
        }
        self.languages = LANGUAGES.iter().map(|s| s.to_string()).collect();
        if !self.languages.contains(&self.config.llm.translate_to) {
            self.languages.push(self.config.llm.translate_to.clone());
        }
    }

    /// Read the shortcut again (COSMIC Settings may have changed it).
    fn refresh_shortcut(&mut self) {
        self.shortcut = shortcut::get(CLIPBOARD);
    }

    /// Whether key presses should come here (the host passes them on as
    /// [`Msg::Pressed`]; Esc then cancels instead of closing).
    pub fn recording(&self) -> bool {
        self.recording
    }

    fn shortcut_item(&self) -> Element<'_, Msg> {
        let current = self
            .shortcut
            .as_ref()
            .map_or_else(|| "None".to_string(), Shortcut::label);
        let description = if self.recording {
            self.shortcut_note.clone().unwrap_or_else(|| {
                "Press the new shortcut, for example Super+V. Esc cancels.".to_string()
            })
        } else {
            format!("Opens the clipboard history: {current}.")
        };
        let control: Element<Msg> = if self.recording {
            widget::text::body("Waiting for keys…").into()
        } else {
            widget::button::standard("Change")
                .on_press(Msg::RecordShortcut)
                .into()
        };
        settings::item::builder("Shortcut")
            .description(description)
            .control(control)
            .into()
    }

    fn selected_choice(&self) -> Option<usize> {
        let llm = &self.config.llm;
        let want = if llm.short_model != llm.long_model {
            Choice::Custom
        } else if llm.short_model == "auto" {
            Choice::Auto
        } else {
            Choice::Model(llm.short_model.clone())
        };
        self.choices.iter().position(|c| *c == want)
    }

    /// The text models the current settings use (short and long input).
    fn text_models(&self) -> Vec<&Model> {
        let llm = &self.config.llm;
        let mut models: Vec<&Model> = [("short", &llm.short_model), ("long", &llm.long_model)]
            .into_iter()
            .filter_map(|(role, setting)| {
                self.catalog.resolve("llama", role, setting, self.tier).ok()
            })
            .collect();
        models.dedup_by(|a, b| a.id == b.id);
        models
    }

    /// Whether the current settings need this model.
    fn in_use(&self, m: &Model) -> bool {
        if !self.config.feature_enabled(&m.feature) {
            return false;
        }
        match m.feature.as_str() {
            feature::EXPLAIN => self.text_models().iter().any(|t| t.id == m.id),
            _ => true,
        }
    }

    fn size_of_feature(&self, name: &str) -> String {
        let models = self.catalog.recommended(name, self.tier);
        let total: u64 = models.iter().map(|m| m.size_bytes).sum();
        if models.iter().all(|m| m.is_installed()) {
            format!("Model: {}, downloaded.", size(total))
        } else {
            format!("Model: {}.", size(total))
        }
    }

    fn name(&self, id: &str) -> String {
        self.catalog
            .by_id(id)
            .map_or_else(|| id.to_string(), |m| m.display_name().to_string())
    }
}

/// What a model is for, in a few words.
fn purpose(m: &Model) -> &'static str {
    match (m.feature.as_str(), m.role.as_str()) {
        ("ocr", "detection") => "Finds text in images",
        ("ocr", _) => "Reads text in images",
        (_, "short") => "fastest, uses the least memory",
        (_, "long") => "reads long text faster",
        (_, "quality") => "best answers, about 2× slower",
        _ => "text model",
    }
}

fn capitalized(s: &str) -> String {
    let mut chars = s.chars();
    chars
        .next()
        .map_or_else(String::new, |c| c.to_uppercase().chain(chars).collect())
}

fn size(bytes: u64) -> String {
    let mb = bytes as f64 / 1e6;
    if mb >= 1000.0 {
        format!("{:.1} GB", mb / 1000.0)
    } else {
        format!("{mb:.0} MB")
    }
}

/// Download a model in the background, reporting progress.
fn download(model: Model) -> Task<Msg> {
    let (tx, rx) = iced::futures::channel::mpsc::unbounded();
    std::thread::spawn(move || {
        let id = model.id.clone();
        let mut last = -1;
        let progress_tx = tx.clone();
        let result = lishkara_models::install(
            &model,
            &paths::models_dir(),
            &DownloadPolicy::default(),
            &mut |done, total| {
                let percent = (done * 100 / total.max(1)) as i64;
                if percent != last {
                    last = percent;
                    let _ = progress_tx.unbounded_send(Msg::Progress(
                        id.clone(),
                        done as f32 / total.max(1) as f32,
                    ));
                }
            },
        );
        let _ = tx.unbounded_send(Msg::Downloaded(
            id,
            result.map(|_| ()).map_err(|e| format!("{e:#}")),
        ));
    });
    Task::run(rx, |m| m)
}

/// Restart `lishkara-assistd` if it's running, so it reads the new settings. If
/// it isn't, it reads them when it's next started.
fn restart_assistd() {
    let _ = Command::new("systemctl")
        .args(["--user", "try-restart", "lishkara-assistd.service"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn press(key: Key, modifiers: Modifiers) -> Option<Result<String, String>> {
        shortcut_from(&key, modifiers).map(|r| r.map(|s| s.label()))
    }

    #[test]
    fn records_shortcuts() {
        let ch = |c: &str| Key::Character(c.into());
        assert_eq!(
            press(ch("v"), Modifiers::LOGO | Modifiers::SHIFT),
            Some(Ok("Super+Shift+V".into()))
        );
        assert_eq!(
            press(ch("."), Modifiers::CTRL | Modifiers::ALT),
            Some(Ok("Ctrl+Alt+period".into()))
        );
        assert_eq!(
            press(Key::Named(Named::F9), Modifiers::empty()),
            Some(Ok("F9".into()))
        );
        // Waiting for the key itself, and keys that would fire while typing.
        assert_eq!(press(Key::Named(Named::Super), Modifiers::LOGO), None);
        assert!(matches!(press(ch("v"), Modifiers::empty()), Some(Err(_))));
        assert!(matches!(press(ch("v"), Modifiers::SHIFT), Some(Err(_))));
    }
}
