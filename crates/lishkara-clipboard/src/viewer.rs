// SPDX-License-Identifier: GPL-3.0-or-later
//! Live Text for a copied image: the image fills the screen over a dimmed
//! background, and you select text right on it by dragging across words.
//!
//! Keys: Ctrl+C copies the selection, Ctrl+A selects everything, Esc goes
//! back to the cards.

use std::io::Read;

use cosmic::iced::platform_specific::shell::commands::layer_surface::{
    Anchor, KeyboardInteractivity, Layer, destroy_layer_surface,
};
use cosmic::iced::runtime::platform_specific::wayland::layer_surface::SctkLayerSurfaceSettings;
use cosmic::iced::window::Id as SurfaceId;
use cosmic::iced::{self, Alignment, Length};
use cosmic::surface::action::{LiveSettings, simple_layer_shell};
use cosmic::widget;
use cosmic::{Element, theme};
use lishkara_livetext::{Selection, Word, live_text, select_all, selected_text};

use crate::history::{Item, Ocr, Store};

pub struct Viewer {
    pub surface: SurfaceId,
    handle: widget::image::Handle,
    size: (u32, u32),
    words: Vec<Word>,
    ocr: Ocr,
    selection: Option<Selection>,
    /// The selection was just copied (shown on the button).
    copied: bool,
}

/// What the viewer asks the app to do.
#[derive(Clone, Debug)]
pub enum Msg {
    Select(Option<Selection>),
    SelectAll,
    Copy,
    CopyAll,
    Ask,
    Close,
}

impl Viewer {
    /// Open Live Text for an image item. None if the image can't be read.
    pub fn open<M: Send + 'static>(
        store: &Store,
        item: &Item,
    ) -> Option<(Self, cosmic::app::Task<M>)> {
        let path = store.image_path(item.id);
        let mut header = [0u8; 24];
        std::fs::File::open(&path)
            .ok()?
            .read_exact(&mut header)
            .ok()?;
        let size = lishkara_livetext::png_size(&header)?;
        let words = store
            .words(item.id)
            .into_iter()
            .map(Word::from_tuple)
            .collect();
        let surface = SurfaceId::unique();
        let task = cosmic::surface::surface_task(simple_layer_shell(
            LiveSettings::default,
            move || SctkLayerSurfaceSettings {
                id: surface,
                keyboard_interactivity: KeyboardInteractivity::Exclusive,
                namespace: "lishkara-livetext".into(),
                layer: Layer::Overlay,
                anchor: Anchor::TOP | Anchor::BOTTOM | Anchor::LEFT | Anchor::RIGHT,
                // Cover the whole screen, panels included.
                exclusive_zone: -1,
                size: Some((None, None)),
                ..Default::default()
            },
            None::<fn() -> Element<'static, cosmic::Action<M>>>,
        ));
        let viewer = Self {
            surface,
            handle: widget::image::Handle::from_path(path),
            size,
            words,
            ocr: item.ocr,
            selection: None,
            copied: false,
        };
        Some((viewer, task))
    }

    pub fn close<M: 'static>(&self) -> cosmic::app::Task<M> {
        destroy_layer_surface(self.surface)
    }

    /// The selected text, or all of it when nothing is selected.
    pub fn text(&self, whole: bool) -> String {
        match (self.selection, whole) {
            (Some(sel), false) => selected_text(&self.words, sel),
            _ => select_all(&self.words)
                .map(|all| selected_text(&self.words, all))
                .unwrap_or_default(),
        }
    }

    pub fn has_selection(&self) -> bool {
        self.selection.is_some()
    }

    pub fn update(&mut self, msg: &Msg) {
        match msg {
            Msg::Select(sel) => {
                self.selection = *sel;
                self.copied = false;
            }
            Msg::SelectAll => {
                self.selection = select_all(&self.words);
                self.copied = false;
            }
            Msg::Copy => self.copied = self.selection.is_some(),
            _ => {}
        }
    }

    pub fn view<'a, M: Clone + 'static>(
        &'a self,
        wrap: impl Fn(Msg) -> M + Copy + 'a,
    ) -> Element<'a, M> {
        let space = theme::spacing();

        let image = live_text(
            self.handle.clone(),
            self.size,
            &self.words,
            self.selection,
            move |s| wrap(Msg::Select(s)),
        );

        let hint = if self.words.is_empty() {
            match self.ocr {
                Ocr::Pending => "Reading the text…".to_string(),
                Ocr::Failed => "Couldn't read the text in this image".into(),
                _ => "No text found in this image".into(),
            }
        } else if let Some(sel) = self.selection {
            let (a, b) = lishkara_livetext::range(sel);
            match b - a + 1 {
                1 => "1 word selected".to_string(),
                n => format!("{n} words selected"),
            }
        } else {
            "Drag across the text to select it".into()
        };
        let has_words = !self.words.is_empty();
        let copy_label = if self.copied { "Copied" } else { "Copy" };
        let bar = widget::row::with_capacity(7)
            .spacing(space.space_xs)
            .align_y(Alignment::Center)
            .push(widget::text::body(hint).width(Length::Fill))
            .push(
                widget::button::suggested(copy_label)
                    .on_press_maybe(self.selection.map(|_| wrap(Msg::Copy))),
            )
            .push(
                widget::button::standard("Select all")
                    .on_press_maybe(has_words.then(|| wrap(Msg::SelectAll))),
            )
            .push(
                widget::button::standard("Copy all text")
                    .on_press_maybe(has_words.then(|| wrap(Msg::CopyAll))),
            )
            .push(
                widget::button::standard("Ask Lishkara")
                    .on_press_maybe(has_words.then(|| wrap(Msg::Ask))),
            )
            .push(widget::tooltip(
                widget::button::icon(widget::icon::from_name("window-close-symbolic"))
                    .on_press(wrap(Msg::Close)),
                widget::text::body("Back (Esc)"),
                widget::tooltip::Position::Top,
            ));
        let bar = widget::container(bar)
            .padding(space.space_s)
            .max_width(900.0)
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

        let content = widget::column::with_capacity(2)
            .spacing(space.space_m)
            .align_x(Alignment::Center)
            .push(image)
            .push(bar);
        widget::container(content)
            .padding(space.space_xl)
            .width(Length::Fill)
            .height(Length::Fill)
            .class(theme::Container::custom(|_| {
                iced::widget::container::Style {
                    background: Some(iced::Background::Color(iced::Color::from_rgba(
                        0.0, 0.0, 0.0, 0.78,
                    ))),
                    ..Default::default()
                }
            }))
            .into()
    }
}
