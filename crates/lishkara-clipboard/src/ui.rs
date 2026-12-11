// SPDX-License-Identifier: GPL-3.0-or-later
//! The history window: a row of cards along the bottom of the screen, like
//! GNOME's Pano. Built with libcosmic so it follows the COSMIC theme.
//!
//! Keys: type to search, ← → to choose, Enter to copy (Shift+Enter copies
//! the text found in an image), Space on an image for Live Text (select text
//! right on it), Delete to remove, Esc to close. The ⚙ button opens the
//! settings (AI and the history itself) over the screen; Esc goes back.

use std::path::PathBuf;
use std::process::{Command, ExitCode, Stdio};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use cosmic::Application;
use cosmic::app::{Core, Settings, Task};
use cosmic::iced::keyboard::{Key, Modifiers, key::Named};
use cosmic::iced::platform_specific::shell::commands::layer_surface::{
    Anchor, KeyboardInteractivity, Layer, destroy_layer_surface,
};
use cosmic::iced::runtime::platform_specific::wayland::layer_surface::{
    IcedMargin, SctkLayerSurfaceSettings,
};
use cosmic::iced::widget::scrollable::AbsoluteOffset;
use cosmic::iced::window::Id as SurfaceId;
use cosmic::iced::{self, Alignment, ContentFit, Length, Subscription};
use cosmic::surface::action::{LiveSettings, simple_layer_shell};
use cosmic::widget::{self, segmented_button, segmented_control};
use cosmic::{Element, theme};

use crate::history::{self, Item, Kind, Ocr, Store};
use crate::viewer::{self, Viewer};
use lishkara_settings::AiSettings;

const HEIGHT: u32 = 340;
const CARD_WIDTH: f32 = 250.0;
const CARD_SPACING: f32 = 12.0;

pub fn run() -> ExitCode {
    // One hotkey opens and closes it: the open window holds a lock on the
    // pid file; if it's taken, close that window instead of opening another.
    // The lock goes away with the process, so a dead window never counts.
    let lock = match take_lock() {
        Ok(Some(lock)) => lock,
        Ok(None) => return ExitCode::SUCCESS, // closed the open one
        Err(e) => {
            eprintln!("lishkara-clipboard: {e:#}");
            return ExitCode::FAILURE;
        }
    };
    let settings = Settings::default()
        .no_main_window(true)
        .exit_on_close(false);
    let result = cosmic::app::run::<App>(settings, ());
    drop(lock);
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("lishkara-clipboard: {e}");
            ExitCode::FAILURE
        }
    }
}

/// The lock that marks the open window, or None if another window had it
/// (and was asked to close).
fn take_lock() -> anyhow::Result<Option<std::fs::File>> {
    use std::io::{Read, Seek, Write};
    let dir = std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    let mut file = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(dir.join("lishkara-clipboard.pid"))?;
    match file.try_lock() {
        Ok(()) => {
            file.set_len(0)?;
            file.rewind()?;
            write!(file, "{}", std::process::id())?;
            Ok(Some(file))
        }
        Err(std::fs::TryLockError::WouldBlock) => {
            let mut pid = String::new();
            file.read_to_string(&mut pid)?;
            if let Ok(pid) = pid.trim().parse::<i32>() {
                unsafe { libc::kill(pid, libc::SIGTERM) };
            }
            Ok(None)
        }
        Err(std::fs::TryLockError::Error(e)) => Err(e.into()),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Filter {
    All,
    Text,
    Images,
    Pinned,
}

struct App {
    core: Core,
    surface: SurfaceId,
    store: Store,
    items: Vec<Item>,
    /// Positions in `items` that match the search and filter.
    shown: Vec<usize>,
    /// Position in `shown`.
    selected: usize,
    query: String,
    filter: Filter,
    filters: segmented_button::SingleSelectModel,
    search_id: widget::Id,
    scroll_id: widget::Id,
    /// When the index was last read, to notice changes (new OCR text).
    stamp: Option<SystemTime>,
    now: u64,
    /// Live Text for an image, when open.
    viewer: Option<Viewer>,
    /// The settings page and its surface, when open.
    settings: Option<(SurfaceId, AiSettings)>,
}

#[derive(Clone, Debug)]
enum Msg {
    Query(String),
    Filter(segmented_button::Entity),
    Copy(usize),
    /// Open Live Text for an image card.
    Look(usize),
    Viewer(viewer::Msg),
    OpenSettings,
    Settings(lishkara_settings::Msg),
    CloseSettings,
    Ask(usize),
    Pin(usize),
    Delete(usize),
    Clear,
    Close,
    Key(Key, Modifiers),
    /// The window got the keyboard: put the cursor in the search field.
    Focused,
    Tick,
}

impl cosmic::Application for App {
    type Executor = cosmic::executor::Default;
    type Flags = ();
    type Message = Msg;
    const APP_ID: &'static str = "io.github.abdulroufsidhu.Lishkara.Clipboard";

    fn core(&self) -> &Core {
        &self.core
    }

    fn core_mut(&mut self) -> &mut Core {
        &mut self.core
    }

    fn init(core: Core, _flags: ()) -> (Self, Task<Msg>) {
        let surface = SurfaceId::unique();
        let mut app = App {
            core,
            surface,
            store: Store::default_location(),
            items: Vec::new(),
            shown: Vec::new(),
            selected: 0,
            query: String::new(),
            filter: Filter::All,
            filters: segmented_button::Model::builder()
                .insert(|b| b.text("All").data(Filter::All).activate())
                .insert(|b| b.text("Text").data(Filter::Text))
                .insert(|b| b.text("Images").data(Filter::Images))
                .insert(|b| b.text("Pinned").data(Filter::Pinned))
                .build(),
            search_id: widget::Id::unique(),
            scroll_id: widget::Id::unique(),
            stamp: None,
            now: now(),
            viewer: None,
            settings: None,
        };
        app.reload();
        let open = cosmic::surface::surface_task(simple_layer_shell(
            LiveSettings::default,
            move || SctkLayerSurfaceSettings {
                id: surface,
                keyboard_interactivity: KeyboardInteractivity::Exclusive,
                namespace: "lishkara-clipboard".into(),
                layer: Layer::Overlay,
                anchor: Anchor::BOTTOM | Anchor::LEFT | Anchor::RIGHT,
                margin: IcedMargin {
                    bottom: 12,
                    left: 12,
                    right: 12,
                    top: 0,
                },
                size: Some((None, Some(HEIGHT))),
                ..Default::default()
            },
            None::<fn() -> Element<'static, cosmic::Action<Msg>>>,
        ));
        let focus = widget::text_input::focus(app.search_id.clone());
        (app, Task::batch([open, focus]))
    }

    fn subscription(&self) -> Subscription<Msg> {
        Subscription::batch([
            // All key presses, also those the search field used: arrows,
            // Enter and Delete act on the cards.
            iced::event::listen_with(|event, _status, _id| match event {
                iced::Event::Keyboard(iced::keyboard::Event::KeyPressed {
                    key, modifiers, ..
                }) => Some(Msg::Key(key, modifiers)),
                _ => None,
            }),
            iced::event::listen_with(|event, _status, _id| match event {
                iced::Event::PlatformSpecific(iced::event::PlatformSpecific::Wayland(
                    iced::event::wayland::Event::Layer(
                        iced::event::wayland::LayerEvent::Focused,
                        ..,
                    ),
                )) => Some(Msg::Focused),
                _ => None,
            }),
            // Pick up new items and OCR results while open.
            iced::time::every(Duration::from_millis(700)).map(|_| Msg::Tick),
        ])
    }

    fn update(&mut self, message: Msg) -> Task<Msg> {
        match message {
            // Space in an empty search field opens Live Text for an image.
            Msg::Query(q)
                if q == " "
                    && self
                        .item(self.selected)
                        .is_some_and(|i| i.kind == Kind::Image) =>
            {
                return self.look(self.selected);
            }
            Msg::Query(q) => {
                self.query = q;
                self.selected = 0;
                self.refilter();
                return self.scroll_to_selected();
            }
            Msg::Filter(id) => {
                self.filters.activate(id);
                self.filter = self
                    .filters
                    .data::<Filter>(id)
                    .copied()
                    .unwrap_or(Filter::All);
                self.selected = 0;
                self.refilter();
                return self.scroll_to_selected();
            }
            Msg::Copy(pos) => return self.copy(pos, false),
            Msg::Look(pos) => return self.look(pos),
            Msg::Viewer(msg) => return self.viewer_msg(msg),
            Msg::OpenSettings => return self.open_settings(),
            Msg::Settings(msg) => {
                if let Some((_, page)) = self.settings.as_mut() {
                    return page
                        .update(msg)
                        .map(|m| cosmic::Action::App(Msg::Settings(m)));
                }
            }
            Msg::CloseSettings => {
                if let Some((surface, _)) = self.settings.take() {
                    return Task::batch([
                        destroy_layer_surface(surface),
                        widget::text_input::focus(self.search_id.clone()),
                    ]);
                }
            }
            Msg::Ask(pos) => {
                if let Some(item) = self.item(pos) {
                    let text = match item.kind {
                        Kind::Text => self.store.full_text(item),
                        Kind::Image => item.ocr_text.clone(),
                    };
                    if !text.trim().is_empty() {
                        spawn_sibling("lishkara-assist", &["--text", &text]);
                        return iced::exit();
                    }
                }
            }
            Msg::Pin(pos) => {
                if let Some(item) = self.item(pos) {
                    let _ = self.store.set_pinned(item.id, !item.pinned);
                    self.reload();
                }
            }
            Msg::Delete(pos) => {
                if let Some(item) = self.item(pos) {
                    let _ = self.store.remove(item.id);
                    self.reload();
                }
            }
            Msg::Clear => {
                let _ = self.store.clear();
                self.reload();
            }
            Msg::Close => return iced::exit(),
            Msg::Key(key, modifiers) => return self.key(key, modifiers),
            Msg::Focused => return widget::text_input::focus(self.search_id.clone()),
            Msg::Tick => {
                self.now = now();
                if self.index_stamp() != self.stamp {
                    self.reload();
                }
            }
        }
        Task::none()
    }

    fn view(&self) -> Element<'_, Msg> {
        widget::text("").into()
    }

    fn view_window(&self, id: SurfaceId) -> Element<'_, Msg> {
        if id == self.surface {
            self.panel()
        } else if let Some(v) = self.viewer.as_ref().filter(|v| v.surface == id) {
            v.view(Msg::Viewer)
        } else if let Some((_, page)) = self.settings.as_ref().filter(|(s, _)| *s == id) {
            settings_view(page)
        } else {
            widget::text("").into()
        }
    }
}

impl App {
    fn index_stamp(&self) -> Option<SystemTime> {
        std::fs::metadata(self.store.dir().join("index.json"))
            .and_then(|m| m.modified())
            .ok()
    }

    /// Read the history again, keeping the same item selected.
    fn reload(&mut self) {
        let keep = self.item(self.selected).map(|i| i.id);
        self.stamp = self.index_stamp();
        self.items = self.store.load().items;
        self.refilter();
        if let Some(id) = keep
            && let Some(pos) = self.shown.iter().position(|&i| self.items[i].id == id)
        {
            self.selected = pos;
        }
    }

    fn refilter(&mut self) {
        let (filter, query) = (self.filter, self.query.trim());
        self.shown = (0..self.items.len())
            .filter(|&i| {
                let item = &self.items[i];
                let kind_ok = match filter {
                    Filter::All => true,
                    Filter::Text => item.kind == Kind::Text,
                    Filter::Images => item.kind == Kind::Image,
                    Filter::Pinned => item.pinned,
                };
                kind_ok && history::matches(item, query)
            })
            .collect();
        self.selected = self.selected.min(self.shown.len().saturating_sub(1));
    }

    fn item(&self, pos: usize) -> Option<&Item> {
        self.shown.get(pos).map(|&i| &self.items[i])
    }

    fn key(&mut self, key: Key, modifiers: Modifiers) -> Task<Msg> {
        if let Some((_, page)) = &self.settings {
            if page.recording() {
                return self.update(Msg::Settings(lishkara_settings::Msg::Pressed(
                    key, modifiers,
                )));
            }
            return match key {
                Key::Named(Named::Escape) => self.update(Msg::CloseSettings),
                _ => Task::none(),
            };
        }
        if self.viewer.is_some() {
            let msg = match key.as_ref() {
                Key::Named(Named::Escape) => viewer::Msg::Close,
                Key::Character("c") if modifiers.control() => viewer::Msg::Copy,
                Key::Character("a") if modifiers.control() => viewer::Msg::SelectAll,
                _ => return Task::none(),
            };
            return self.viewer_msg(msg);
        }
        match key {
            Key::Named(Named::Escape) => return iced::exit(),
            Key::Named(Named::ArrowRight) if self.selected + 1 < self.shown.len() => {
                self.selected += 1;
                return self.scroll_to_selected();
            }
            Key::Named(Named::ArrowLeft) if self.selected > 0 => {
                self.selected -= 1;
                return self.scroll_to_selected();
            }
            Key::Named(Named::Enter) => return self.copy(self.selected, modifiers.shift()),
            Key::Named(Named::Delete) if self.query.is_empty() => {
                return self.update(Msg::Delete(self.selected));
            }
            _ => {}
        }
        Task::none()
    }

    /// Open Live Text for an image card.
    fn look(&mut self, pos: usize) -> Task<Msg> {
        let Some(item) = self.item(pos).filter(|i| i.kind == Kind::Image).cloned() else {
            return Task::none();
        };
        let close_old = self.viewer.take().map_or_else(Task::none, |v| v.close());
        match Viewer::open(&self.store, &item) {
            Some((v, open)) => {
                self.viewer = Some(v);
                Task::batch([close_old, open])
            }
            None => close_old,
        }
    }

    fn viewer_msg(&mut self, msg: viewer::Msg) -> Task<Msg> {
        let Some(v) = self.viewer.as_mut() else {
            return Task::none();
        };
        v.update(&msg);
        match msg {
            viewer::Msg::Copy if v.has_selection() => {
                let _ = lishkara_client::copy_to_clipboard(&v.text(false));
            }
            viewer::Msg::CopyAll => {
                if lishkara_client::copy_to_clipboard(&v.text(true)).is_ok() {
                    return iced::exit();
                }
            }
            viewer::Msg::Ask => {
                let text = v.text(!v.has_selection());
                spawn_sibling("lishkara-assist", &["--text", &text]);
                return iced::exit();
            }
            viewer::Msg::Close => {
                let v = self.viewer.take().expect("checked above");
                return Task::batch([v.close(), widget::text_input::focus(self.search_id.clone())]);
            }
            _ => {}
        }
        Task::none()
    }

    /// Show the settings over the screen (the history bar is too small).
    fn open_settings(&mut self) -> Task<Msg> {
        if self.settings.is_some() {
            return Task::none();
        }
        let surface = SurfaceId::unique();
        self.settings = Some((surface, AiSettings::new()));
        cosmic::surface::surface_task(simple_layer_shell(
            LiveSettings::default,
            move || SctkLayerSurfaceSettings {
                id: surface,
                keyboard_interactivity: KeyboardInteractivity::Exclusive,
                namespace: "lishkara-settings".into(),
                layer: Layer::Overlay,
                anchor: Anchor::TOP | Anchor::BOTTOM | Anchor::LEFT | Anchor::RIGHT,
                exclusive_zone: -1,
                size: Some((None, None)),
                ..Default::default()
            },
            None::<fn() -> Element<'static, cosmic::Action<Msg>>>,
        ))
    }

    fn scroll_to_selected(&self) -> Task<Msg> {
        // Keep the chosen card about a third of the way in.
        let x = (self.selected as f32 * (CARD_WIDTH + CARD_SPACING) - CARD_WIDTH).max(0.0);
        iced::widget::scrollable::scroll_to(
            self.scroll_id.clone(),
            AbsoluteOffset {
                x: Some(x),
                y: None,
            },
        )
    }

    /// Put an item back on the clipboard and close. `text_only`: for an
    /// image, copy the text found in it instead of the image.
    fn copy(&self, pos: usize, text_only: bool) -> Task<Msg> {
        let Some(item) = self.item(pos) else {
            return Task::none();
        };
        let result = match (item.kind, text_only) {
            (Kind::Text, _) => lishkara_client::copy_to_clipboard(&self.store.full_text(item)),
            (Kind::Image, true) if !item.ocr_text.is_empty() => {
                lishkara_client::copy_to_clipboard(&item.ocr_text)
            }
            (Kind::Image, true) => return Task::none(),
            (Kind::Image, false) => copy_image(&self.store.image_path(item.id)),
        };
        if let Err(e) = result {
            eprintln!("lishkara-clipboard: {e:#}");
            return Task::none();
        }
        iced::exit()
    }

    fn panel(&self) -> Element<'_, Msg> {
        let space = theme::spacing();

        let search = widget::text_input::search_input("Search copied text and images", &self.query)
            .id(self.search_id.clone())
            .on_input(Msg::Query)
            .width(Length::Fixed(340.0));
        let mut header = widget::row::with_capacity(10)
            .spacing(space.space_xs)
            .align_y(Alignment::Center)
            .push(widget::text::heading("Lishkara Clipboard"))
            .push(search);
        header = header.push(
            segmented_control::horizontal(&self.filters)
                .on_activate(Msg::Filter)
                .width(Length::Shrink),
        );
        header = header
            .push(widget::space::horizontal())
            .push(widget::text::caption(match self.items.len() {
                1 => "1 item".to_string(),
                n => format!("{n} items"),
            }))
            .push(widget::tooltip(
                widget::button::icon(widget::icon::from_name("emblem-system-symbolic"))
                    .on_press(Msg::OpenSettings),
                widget::text::body("Settings: AI and clipboard history"),
                widget::tooltip::Position::Top,
            ))
            .push(widget::tooltip(
                widget::button::text("Clear").on_press(Msg::Clear),
                widget::text::body("Delete all but pinned items"),
                widget::tooltip::Position::Top,
            ))
            .push(
                widget::button::icon(widget::icon::from_name("window-close-symbolic"))
                    .on_press(Msg::Close),
            );

        let body: Element<'_, Msg> = if self.shown.is_empty() {
            let message = if self.items.is_empty() {
                "Nothing here yet. Copy some text or an image and it shows up here."
            } else {
                "Nothing matches."
            };
            widget::container(widget::text::body(message))
                .center(Length::Fill)
                .into()
        } else {
            let cards: Vec<Element<'_, Msg>> = self
                .shown
                .iter()
                .enumerate()
                .map(|(pos, &i)| self.card(pos, &self.items[i]))
                .collect();
            widget::scrollable::horizontal(
                widget::row::with_children(cards)
                    .spacing(CARD_SPACING)
                    .padding([0, 0, space.space_xs, 0]),
            )
            .id(self.scroll_id.clone())
            .height(Length::Fill)
            .into()
        };

        let content =
            widget::column::with_children(vec![header.into(), body]).spacing(space.space_s);
        widget::container(content)
            .padding(space.space_s)
            .width(Length::Fill)
            .height(Length::Fill)
            .class(theme::Container::custom(|t| {
                let c = t.cosmic();
                iced::widget::container::Style {
                    background: Some(iced::Background::Color(c.background(false).base.into())),
                    text_color: Some(c.background(false).on.into()),
                    border: iced::Border {
                        radius: c.corner_radii.radius_m.into(),
                        width: 1.0,
                        color: c.bg_divider().into(),
                    },
                    ..Default::default()
                }
            }))
            .into()
    }

    fn card<'a>(&'a self, pos: usize, item: &'a Item) -> Element<'a, Msg> {
        let space = theme::spacing();
        let selected = pos == self.selected;

        let (icon, kind) = match item.kind {
            Kind::Text => ("text-x-generic-symbolic", "Text"),
            Kind::Image => ("image-x-generic-symbolic", "Image"),
        };
        let pin_icon = if item.pinned {
            "starred-symbolic"
        } else {
            "non-starred-symbolic"
        };
        let top = widget::row::with_capacity(4)
            .spacing(space.space_xxs)
            .align_y(Alignment::Center)
            .push(widget::icon::from_name(icon).size(16))
            .push(widget::text::caption(format!(
                "{kind} · {}",
                history::age(item.time, self.now)
            )))
            .push(widget::space::horizontal())
            .push(widget::tooltip(
                widget::button::icon(widget::icon::from_name(pin_icon)).on_press(Msg::Pin(pos)),
                widget::text::body(if item.pinned { "Unpin" } else { "Pin: keep it" }),
                widget::tooltip::Position::Top,
            ));

        let middle: Element<'a, Msg> = match item.kind {
            Kind::Text => widget::container(widget::text::body(text_preview(&item.preview)))
                .height(Length::Fill)
                .width(Length::Fill)
                .clip(true)
                .into(),
            Kind::Image => {
                let found = match item.ocr {
                    Ocr::Pending => "Reading text…".to_string(),
                    Ocr::Done if item.ocr_text.is_empty() => "No text in this image".into(),
                    Ocr::Done => format!("Text: {}", one_line(&item.ocr_text, 60)),
                    Ocr::Failed => "Couldn't read the text".into(),
                    Ocr::None => String::new(),
                };
                widget::column::with_capacity(2)
                    .spacing(space.space_xxs)
                    .push(
                        widget::image(widget::image::Handle::from_path(
                            self.store.image_path(item.id),
                        ))
                        .content_fit(ContentFit::Contain)
                        .width(Length::Fill)
                        .height(Length::Fill),
                    )
                    .push(widget::text::caption(found))
                    .into()
            }
        };

        let mut actions = widget::row::with_capacity(4)
            .spacing(space.space_xxs)
            .align_y(Alignment::Center);
        if item.kind == Kind::Image && !item.ocr_text.is_empty() {
            actions = actions.push(widget::tooltip(
                widget::button::text("Select text").on_press(Msg::Look(pos)),
                widget::text::body("Select text on the image (Space)"),
                widget::tooltip::Position::Top,
            ));
        }
        if !item.text().trim().is_empty() {
            actions = actions.push(widget::button::text("Ask Lishkara").on_press(Msg::Ask(pos)));
        }
        actions = actions
            .push(widget::space::horizontal())
            .push(widget::tooltip(
                widget::button::icon(widget::icon::from_name("user-trash-symbolic"))
                    .on_press(Msg::Delete(pos)),
                widget::text::body("Delete"),
                widget::tooltip::Position::Top,
            ));

        let content = widget::column::with_children(vec![top.into(), middle, actions.into()])
            .spacing(space.space_xxs);
        let card = widget::container(content)
            .padding(space.space_xs)
            .width(Length::Fixed(CARD_WIDTH))
            .height(Length::Fill)
            .class(theme::Container::custom(move |t| {
                let c = t.cosmic();
                iced::widget::container::Style {
                    background: Some(iced::Background::Color(c.primary_container_color().into())),
                    text_color: Some(c.primary(false).on.into()),
                    border: iced::Border {
                        radius: c.corner_radii.radius_s.into(),
                        width: if selected { 2.0 } else { 1.0 },
                        color: if selected {
                            c.accent_color().into()
                        } else {
                            c.primary_container_divider().into()
                        },
                    },
                    ..Default::default()
                }
            }));
        // A click anywhere else on the card copies it.
        widget::mouse_area(card).on_press(Msg::Copy(pos)).into()
    }
}

/// The first lines of a text item, enough to fill a card.
fn text_preview(text: &str) -> String {
    let mut out: String = text.lines().take(9).collect::<Vec<_>>().join("\n");
    if out.chars().count() > 400 {
        out = out.chars().take(400).collect::<String>() + "…";
    }
    out
}

fn one_line(text: &str, max: usize) -> String {
    let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if flat.chars().count() > max {
        flat.chars().take(max).collect::<String>() + "…"
    } else {
        flat
    }
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

fn copy_image(path: &std::path::Path) -> anyhow::Result<()> {
    let file = std::fs::File::open(path)?;
    let status = Command::new("wl-copy")
        .args(["--type", "image/png"])
        .stdin(file)
        .status()?;
    anyhow::ensure!(status.success(), "wl-copy failed");
    Ok(())
}

/// Start another Lishkara program, preferring the one next to this binary.
fn spawn_sibling(program: &str, args: &[&str]) {
    let sibling = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.join(program)))
        .filter(|p| p.is_file());
    let mut cmd = match sibling {
        Some(path) => Command::new(path),
        None => Command::new(program),
    };
    let _ = cmd
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
}

/// The settings page in a themed card over a dimmed screen.
fn settings_view(page: &AiSettings) -> Element<'_, Msg> {
    let space = theme::spacing();
    let header = widget::row::with_capacity(3)
        .align_y(Alignment::Center)
        .push(widget::text::title3("Settings"))
        .push(widget::space::horizontal())
        .push(widget::tooltip(
            widget::button::icon(widget::icon::from_name("window-close-symbolic"))
                .on_press(Msg::CloseSettings),
            widget::text::body("Back (Esc)"),
            widget::tooltip::Position::Bottom,
        ));
    let body = widget::scrollable(widget::container(page.view().map(Msg::Settings)).padding([
        0,
        space.space_s,
        0,
        0,
    ]))
    .height(Length::Fill);
    let card = widget::container(
        widget::column::with_capacity(2)
            .spacing(space.space_m)
            .push(header)
            .push(body),
    )
    .padding(space.space_l)
    .max_width(760.0)
    .class(theme::Container::custom(|t| {
        let c = t.cosmic();
        iced::widget::container::Style {
            background: Some(iced::Background::Color(c.background(false).base.into())),
            text_color: Some(c.background(false).on.into()),
            border: iced::Border {
                radius: c.corner_radii.radius_m.into(),
                width: 1.0,
                color: c.bg_divider().into(),
            },
            ..Default::default()
        }
    }));
    widget::container(card)
        .padding(space.space_xl)
        .center(Length::Fill)
        .class(theme::Container::custom(|_| {
            iced::widget::container::Style {
                background: Some(iced::Background::Color(iced::Color::from_rgba(
                    0.0, 0.0, 0.0, 0.6,
                ))),
                ..Default::default()
            }
        }))
        .into()
}
