// SPDX-License-Identifier: GPL-3.0-or-later
//! `lishkara-livetext [image]`: open an image file and select text right on it.
//! Without a file it asks for one.
//!
//! Any common format (PNG, JPEG, WebP, BMP). The text is read by
//! `lishkara-assistd` when the window opens. Keys: Ctrl+C copies the selection,
//! Ctrl+A selects everything, Esc clears the selection (or closes), Ctrl+O opens another image.

use std::path::PathBuf;
use std::process::{Command, ExitCode, Stdio};

use anyhow::{Context, Result};
use cosmic::app::{Core, Settings, Task};
use cosmic::iced::keyboard::{Key, Modifiers, key::Named};
use cosmic::iced::{self, Alignment, Length, Size, Subscription};
use cosmic::widget;
use cosmic::{ApplicationExt, Element, theme};
use lishkara_livetext::{Selection, Word, live_text, png_size, select_all, selected_text};

fn main() -> ExitCode {
    let image = match std::env::args_os().nth(1).map(PathBuf::from) {
        Some(path) => match load(&path) {
            Ok(image) => Some(image),
            Err(e) => {
                eprintln!("lishkara-livetext: {e:#}");
                lishkara_client::notify("Can't open the image", &format!("{e:#}"), "dialog-error");
                return ExitCode::FAILURE;
            }
        },
        None => None,
    };
    // Fit the window to the image, within reason.
    let (w, h) = image
        .as_ref()
        .map_or((960.0, 600.0), |i| (i.size.0 as f32, i.size.1 as f32));
    let scale = (1280.0 / w).min(800.0 / h).min(1.0);
    let settings = Settings::default().size(Size::new(
        (w * scale).max(560.0) + 48.0,
        (h * scale).max(240.0) + 140.0,
    ));
    match cosmic::app::run::<App>(settings, image) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("lishkara-livetext: {e}");
            ExitCode::FAILURE
        }
    }
}

struct Image {
    name: String,
    png: Vec<u8>,
    size: (u32, u32),
}

/// Read an image file as PNG (what the OCR takes), converting other formats.
fn load(path: &std::path::Path) -> Result<Image> {
    let bytes = std::fs::read(path).with_context(|| format!("cannot read {}", path.display()))?;
    let (png, size) = match png_size(&bytes) {
        Some(size) => (bytes, size),
        None => {
            let img = image::load_from_memory(&bytes)
                .with_context(|| format!("{} is not an image Lishkara can open", path.display()))?;
            let size = (img.width(), img.height());
            let mut png = Vec::new();
            img.write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)?;
            (png, size)
        }
    };
    let name = path
        .file_name()
        .map_or_else(|| "Image".into(), |n| n.to_string_lossy().into_owned());
    Ok(Image { name, png, size })
}

enum Ocr {
    Reading,
    Done,
    Failed(String),
}

struct App {
    core: Core,
    /// None until an image is chosen.
    handle: Option<widget::image::Handle>,
    size: (u32, u32),
    words: Vec<Word>,
    ocr: Ocr,
    selection: Option<Selection>,
    copied: bool,
}

#[derive(Clone, Debug)]
enum Msg {
    Read(Result<Vec<Word>, String>),
    /// Ask for an image with the file chooser.
    Choose,
    Chosen(Option<PathBuf>),
    Select(Option<Selection>),
    SelectAll,
    Copy,
    CopyAll,
    Ask,
    Key(Key, Modifiers),
}

impl cosmic::Application for App {
    type Executor = cosmic::executor::Default;
    type Flags = Option<Image>;
    type Message = Msg;
    const APP_ID: &'static str = "io.github.abdulroufsidhu.Lishkara.LiveText";

    fn core(&self) -> &Core {
        &self.core
    }

    fn core_mut(&mut self) -> &mut Core {
        &mut self.core
    }

    fn init(core: Core, image: Option<Image>) -> (Self, Task<Msg>) {
        let mut app = App {
            core,
            handle: None,
            size: (0, 0),
            words: Vec::new(),
            ocr: Ocr::Reading,
            selection: None,
            copied: false,
        };
        let task = match image {
            Some(image) => app.show(image),
            None => app.update(Msg::Choose),
        };
        (app, task)
    }

    fn subscription(&self) -> Subscription<Msg> {
        iced::event::listen_with(|event, _status, _id| match event {
            iced::Event::Keyboard(iced::keyboard::Event::KeyPressed { key, modifiers, .. }) => {
                Some(Msg::Key(key, modifiers))
            }
            _ => None,
        })
    }

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Read(Ok(words)) => {
                self.words = words;
                self.ocr = Ocr::Done;
            }
            Msg::Read(Err(e)) => {
                eprintln!("lishkara-livetext: {e}");
                self.ocr = Ocr::Failed(e);
            }
            Msg::Choose => return Task::perform(choose(), |p| cosmic::Action::App(Msg::Chosen(p))),
            // Cancelled before any image was open: nothing to show.
            Msg::Chosen(None) if self.handle.is_none() => return iced::exit(),
            Msg::Chosen(None) => {}
            Msg::Chosen(Some(path)) => match load(&path) {
                Ok(image) => return self.show(image),
                Err(e) => {
                    lishkara_client::notify("Can't open the image", &format!("{e:#}"), "dialog-error");
                    if self.handle.is_none() {
                        return iced::exit();
                    }
                }
            },
            Msg::Select(sel) => {
                self.selection = sel;
                self.copied = false;
            }
            Msg::SelectAll => {
                self.selection = select_all(&self.words);
                self.copied = false;
            }
            Msg::Copy => {
                if let Some(sel) = self.selection {
                    self.copied = copy(&selected_text(&self.words, sel));
                }
            }
            Msg::CopyAll => {
                copy(&self.all_text());
            }
            Msg::Ask => {
                let text = match self.selection {
                    Some(sel) => selected_text(&self.words, sel),
                    None => self.all_text(),
                };
                spawn_sibling("lishkara-assist", &["--text", &text]);
            }
            Msg::Key(key, modifiers) => match key.as_ref() {
                Key::Named(Named::Escape) if self.selection.is_some() => {
                    return self.update(Msg::Select(None));
                }
                Key::Named(Named::Escape) => return iced::exit(),
                Key::Character("c") if modifiers.control() => return self.update(Msg::Copy),
                Key::Character("a") if modifiers.control() => {
                    return self.update(Msg::SelectAll);
                }
                Key::Character("o") if modifiers.control() => return self.update(Msg::Choose),
                _ => {}
            },
        }
        Task::none()
    }

    fn view(&self) -> Element<'_, Msg> {
        let space = theme::spacing();
        let Some(handle) = self.handle.clone() else {
            // Waiting for the file chooser.
            return widget::container(
                widget::column::with_capacity(2)
                    .spacing(space.space_s)
                    .align_x(Alignment::Center)
                    .push(widget::text::body(
                        "Choose an image to select the text in it",
                    ))
                    .push(widget::button::suggested("Open image…").on_press(Msg::Choose)),
            )
            .center(Length::Fill)
            .into();
        };
        let image = live_text(handle, self.size, &self.words, self.selection, Msg::Select);

        let hint = match (&self.ocr, self.selection) {
            (Ocr::Reading, _) => "Reading the text…".to_string(),
            (Ocr::Failed(e), _) => format!("Couldn't read the text: {e}"),
            (Ocr::Done, _) if self.words.is_empty() => "No text found in this image".into(),
            (Ocr::Done, Some(sel)) => match lishkara_livetext::range(sel) {
                (a, b) if a == b => "1 word selected".into(),
                (a, b) => format!("{} words selected", b - a + 1),
            },
            (Ocr::Done, None) => "Drag across the text to select it".into(),
        };
        let has_words = !self.words.is_empty();
        let bar = widget::row::with_capacity(5)
            .spacing(space.space_xs)
            .align_y(Alignment::Center)
            .push(widget::text::body(hint).width(Length::Fill))
            .push(
                widget::button::suggested(if self.copied { "Copied" } else { "Copy" })
                    .on_press_maybe(self.selection.map(|_| Msg::Copy)),
            )
            .push(
                widget::button::standard("Select all")
                    .on_press_maybe(has_words.then_some(Msg::SelectAll)),
            )
            .push(
                widget::button::standard("Copy all text")
                    .on_press_maybe(has_words.then_some(Msg::CopyAll)),
            )
            .push(
                widget::button::standard("Ask Lishkara").on_press_maybe(has_words.then_some(Msg::Ask)),
            );

        widget::column::with_capacity(2)
            .spacing(space.space_s)
            .padding([0, space.space_s, space.space_s, space.space_s])
            .push(image)
            .push(bar)
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    }
}

impl App {
    /// Show an image and start reading its text.
    fn show(&mut self, image: Image) -> Task<Msg> {
        self.handle = Some(widget::image::Handle::from_bytes(image.png.clone()));
        self.size = image.size;
        self.words.clear();
        self.ocr = Ocr::Reading;
        self.selection = None;
        self.copied = false;
        let title = format!("{} — Live Text", image.name);
        self.set_header_title(title.clone());
        let set_title = match self.core.main_window_id() {
            Some(id) => self.set_window_title(title, id),
            None => Task::none(),
        };
        let read = Task::perform(ocr(image.png), |r| cosmic::Action::App(Msg::Read(r)));
        Task::batch([set_title, read])
    }

    fn all_text(&self) -> String {
        select_all(&self.words)
            .map(|all| selected_text(&self.words, all))
            .unwrap_or_default()
    }
}

/// Ask for an image file with the desktop's file chooser.
async fn choose() -> Option<PathBuf> {
    use cosmic::dialog::file_chooser::{self, FileFilter};
    let images = FileFilter::new("Images")
        .mimetype("image/png")
        .mimetype("image/jpeg")
        .mimetype("image/webp")
        .mimetype("image/bmp");
    match file_chooser::open::Dialog::new()
        .title("Open an image")
        .filter(images)
        .open_file()
        .await
    {
        Ok(response) => response.url().to_file_path().ok(),
        Err(file_chooser::Error::Cancelled) => None,
        Err(e) => {
            eprintln!("lishkara-livetext: file chooser: {e}");
            lishkara_client::notify(
                "Can't show the file chooser",
                "Open an image with Live Text from the file manager instead.",
                "dialog-error",
            );
            None
        }
    }
}

/// Read the words in a PNG with `lishkara-assistd`.
async fn ocr(png: Vec<u8>) -> Result<Vec<Word>, String> {
    async {
        let conn = lishkara_client::connect().await?;
        let proxy = lishkara_client::proxy(&conn).await?;
        let words = match proxy.ocr_words(&png).await {
            Ok((_, words)) => words,
            // An older lishkara-assistd without OcrWords: one box per line.
            Err(zbus::Error::MethodError(name, ..))
                if name.as_str() == "org.freedesktop.DBus.Error.UnknownMethod" =>
            {
                let (_, lines) = proxy.ocr(&png).await.map_err(lishkara_client::explain_error)?;
                lines
                    .into_iter()
                    .enumerate()
                    .map(|(i, (t, x, y, w, h))| (t, x, y, w, h, i as u32))
                    .collect()
            }
            Err(e) => return Err(lishkara_client::explain_error(e)),
        };
        anyhow::Ok(words.into_iter().map(Word::from_tuple).collect())
    }
    .await
    .map_err(|e: anyhow::Error| format!("{e:#}"))
}

fn copy(text: &str) -> bool {
    match lishkara_client::copy_to_clipboard(text) {
        Ok(()) => true,
        Err(e) => {
            eprintln!("lishkara-livetext: {e:#}");
            false
        }
    }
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
