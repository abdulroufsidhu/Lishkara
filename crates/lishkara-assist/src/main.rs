// SPDX-License-Identifier: GPL-3.0-or-later
//! lishkara-assist: a popup that explains, summarizes, translates or answers
//! questions about text from the screen, the selection or the clipboard.
//! Answers stream in as they're written. See `docs/explain.md`.
//!
//! Built with libcosmic, COSMIC's own toolkit: colors, accent, light/dark
//! mode, corner style and fonts all come from the system theme and follow
//! it live, so the popup looks like part of the desktop.

mod markdown;

use std::collections::HashMap;
use std::process::ExitCode;
use std::sync::LazyLock;

use clap::Parser;
use cosmic::app::{Core, Settings, Task};
use cosmic::iced::platform_specific::shell::commands::layer_surface::{
    Anchor, KeyboardInteractivity, Layer,
};
use cosmic::iced::runtime::platform_specific::wayland::layer_surface::{
    IcedMargin, SctkLayerSurfaceSettings,
};
use cosmic::iced::widget::{rich_text, span};
use cosmic::iced::window::Id as SurfaceId;
use cosmic::iced::{self, Alignment, Length};
use cosmic::surface::action::{LiveSettings, simple_layer_shell};
use cosmic::widget::{self, segmented_button, segmented_control};
use cosmic::{Element, theme};
use futures_util::SinkExt;
use lishkara_client::{Event, action};
use lishkara_config::{Config, feature};

/// Width of the panel itself; the surface adds room for the shadow.
const WIDTH: f32 = 620.0;
/// Room around the panel for its shadow.
const SHADOW_ROOM: u16 = 20;

static AUTOSIZE: LazyLock<widget::Id> = LazyLock::new(|| widget::Id::new("lishkara-assist"));

/// Languages offered for Translate (the configured default comes first).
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

#[derive(Parser)]
#[command(
    name = "lishkara-assist",
    version,
    about = "Explain, summarize, translate or ask about text"
)]
struct Args {
    /// What to do first: explain, summarize, translate or ask.
    #[arg(long, default_value = "explain")]
    action: String,
    /// Translate target language (default: [llm] translate_to).
    #[arg(long)]
    to: Option<String>,
    /// Select a screen region and read its text (the default).
    #[arg(long, group = "source")]
    region: bool,
    /// Use the currently selected (highlighted) text.
    #[arg(long, group = "source")]
    selection: bool,
    /// Use the clipboard.
    #[arg(long, group = "source")]
    clipboard: bool,
    /// Use this text.
    #[arg(long, group = "source")]
    text: Option<String>,
}

/// Where the text comes from, resolved before the popup opens.
enum Source {
    Text(String),
    Image(Vec<u8>),
}

struct Flags {
    action: &'static str,
    language: String,
    source: Source,
}

fn main() -> ExitCode {
    let args = Args::parse();
    let config = Config::load().unwrap_or_default();
    if !config.feature_enabled(feature::EXPLAIN) {
        lishkara_client::notify(
            "Explain is turned off",
            "Turn it on in ~/.config/lishkara/lishkara.toml ([features] explain = true).",
            "dialog-information",
        );
        return ExitCode::FAILURE;
    }
    let Some(&first) = action::ALL.iter().find(|a| **a == args.action) else {
        eprintln!("lishkara-assist: unknown action '{}'", args.action);
        return ExitCode::FAILURE;
    };

    // Start loading the model now, while the user is still selecting.
    std::thread::spawn(|| {
        let _ = zbus::block_on(async {
            let conn = lishkara_client::connect().await?;
            let p = lishkara_client::proxy(&conn).await?;
            let _ = p.prepare(feature::EXPLAIN).await;
            anyhow::Ok(())
        });
    });

    let source = if let Some(t) = args.text.clone() {
        Source::Text(t)
    } else if args.selection || args.clipboard {
        match lishkara_client::paste(args.selection) {
            Ok(t) if !t.trim().is_empty() => Source::Text(t),
            Ok(_) => {
                let what = if args.selection {
                    "selected"
                } else {
                    "on the clipboard"
                };
                lishkara_client::notify(
                    "Nothing to explain",
                    &format!("There is no text {what}."),
                    "dialog-information",
                );
                return ExitCode::SUCCESS;
            }
            Err(e) => {
                eprintln!("lishkara-assist: {e:#}");
                return ExitCode::FAILURE;
            }
        }
    } else {
        // --region, the default. The popup opens only after the selection,
        // so it never covers what the user wants to select.
        match lishkara_client::capture_region() {
            Ok(Some(png)) => Source::Image(png),
            Ok(None) => return ExitCode::SUCCESS, // cancelled
            Err(e) => {
                eprintln!("lishkara-assist: {e:#}");
                return ExitCode::FAILURE;
            }
        }
    };

    let flags = Flags {
        action: first,
        language: args.to.unwrap_or_else(|| config.llm.translate_to.clone()),
        source,
    };
    let settings = Settings::default()
        .no_main_window(true)
        .exit_on_close(false);
    match cosmic::app::run::<App>(settings, flags) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("lishkara-assist: {e}");
            ExitCode::FAILURE
        }
    }
}

struct App {
    core: Core,
    surface: SurfaceId,
    /// The text being explained.
    text: String,
    source_title: String,
    source_open: bool,
    answer: String,
    status: String,
    error: bool,
    busy: bool,
    /// The answer is complete and can be copied.
    done: bool,
    copied: bool,
    modes: segmented_button::SingleSelectModel,
    languages: Vec<String>,
    language: usize,
    question: String,
    question_id: widget::Id,
    /// Bumped on every new request; older streams are ignored.
    generation: u64,
    job: Option<String>,
    conn: Option<zbus::Connection>,
    /// The running request; dropping it stops the stream.
    request: Option<iced::task::Handle>,
}

#[derive(Clone, Debug)]
enum Msg {
    SourceRead(Result<String, String>),
    Mode(segmented_button::Entity),
    Language(usize),
    ToggleSource,
    Question(String),
    Ask,
    Copy,
    Close,
    Connected(zbus::Connection),
    Job(u64, String),
    Answer(u64, Event),
    Failed(u64, String),
}

impl cosmic::Application for App {
    type Executor = cosmic::executor::Default;
    type Flags = Flags;
    type Message = Msg;
    const APP_ID: &'static str = "io.github.abdulroufsidhu.Lishkara.Assistant";

    fn core(&self) -> &Core {
        &self.core
    }

    fn core_mut(&mut self) -> &mut Core {
        &mut self.core
    }

    fn init(core: Core, flags: Flags) -> (Self, Task<Msg>) {
        let mut modes = segmented_button::Model::builder()
            .insert(|b| b.text("Explain").data(action::EXPLAIN))
            .insert(|b| b.text("Summarize").data(action::SUMMARIZE))
            .insert(|b| b.text("Translate").data(action::TRANSLATE))
            .build();
        if let Some(id) = mode_entity(&modes, flags.action) {
            modes.activate(id);
        }
        let mut languages = vec![flags.language.clone()];
        languages.extend(
            LANGUAGES
                .iter()
                .map(|s| s.to_string())
                .filter(|l| *l != flags.language),
        );

        let surface = SurfaceId::unique();
        let mut app = App {
            core,
            surface,
            text: String::new(),
            source_title: "Reading text…".into(),
            source_open: false,
            answer: String::new(),
            status: String::new(),
            error: false,
            busy: false,
            done: false,
            copied: false,
            modes,
            languages,
            language: 0,
            question: String::new(),
            question_id: widget::Id::unique(),
            generation: 0,
            job: None,
            conn: None,
            request: None,
        };

        let open = cosmic::surface::surface_task(simple_layer_shell(
            LiveSettings::default,
            move || SctkLayerSurfaceSettings {
                id: surface,
                // Gets the keyboard at once: typing and Esc work without a click.
                keyboard_interactivity: KeyboardInteractivity::Exclusive,
                namespace: "lishkara-assist".into(),
                layer: Layer::Overlay,
                anchor: Anchor::TOP,
                margin: IcedMargin {
                    top: 36,
                    ..Default::default()
                },
                size: None,
                ..Default::default()
            },
            None::<fn() -> Element<'static, cosmic::Action<Msg>>>,
        ));

        let first = match flags.source {
            Source::Text(t) => app.source_read(Ok(t), flags.action),
            Source::Image(png) => {
                // The first action is the highlighted one (none for Ask).
                app.set_status("Reading text…", true);
                Task::perform(ocr(png), |r| cosmic::Action::App(Msg::SourceRead(r)))
            }
        };
        (app, Task::batch([open, first]))
    }

    fn on_escape(&mut self) -> Task<Msg> {
        self.close()
    }

    fn update(&mut self, message: Msg) -> Task<Msg> {
        match message {
            Msg::SourceRead(result) => {
                let first = self.active_mode().unwrap_or(action::ASK);
                return self.source_read(result, first);
            }
            Msg::Mode(id) => {
                self.modes.activate(id);
                if let Some(act) = self.modes.data::<&'static str>(id).copied() {
                    return self.start(act, String::new());
                }
            }
            Msg::Language(i) => {
                self.language = i;
                if let Some(id) = mode_entity(&self.modes, action::TRANSLATE) {
                    self.modes.activate(id);
                }
                return self.start(action::TRANSLATE, String::new());
            }
            Msg::ToggleSource => self.source_open = !self.source_open,
            Msg::Question(q) => self.question = q,
            Msg::Ask => {
                let q = self.question.trim().to_string();
                if !q.is_empty() {
                    // No action stays highlighted for a question.
                    self.modes.deactivate();
                    return self.start(action::ASK, q);
                }
            }
            Msg::Copy => {
                // wl-copy keeps the text available after the popup closes.
                self.copied = lishkara_client::copy_to_clipboard(&self.answer).is_ok();
            }
            Msg::Close => return self.close(),
            Msg::Connected(c) => self.conn = Some(c),
            Msg::Job(generation, job) => {
                if generation == self.generation {
                    self.job = Some(job);
                } else {
                    // Superseded while starting: stop it right away.
                    return cancel(self.conn.clone(), Some(job));
                }
            }
            Msg::Answer(generation, event) if generation == self.generation => match event {
                Event::Output(piece) => {
                    if self.answer.is_empty() {
                        self.set_status("Writing…", true);
                    }
                    self.answer.push_str(&piece);
                }
                Event::Finished(stats) => {
                    self.job = None;
                    self.request = None;
                    self.set_status(&lishkara_client::describe_stats(&stats), false);
                    self.done = true;
                }
                Event::Failed(msg) => {
                    self.job = None;
                    self.request = None;
                    self.set_error(&msg);
                }
            },
            Msg::Failed(generation, msg) if generation == self.generation => {
                self.request = None;
                self.set_error(&msg);
            }
            Msg::Answer(..) | Msg::Failed(..) => {} // from an older request
        }
        Task::none()
    }

    fn view(&self) -> Element<'_, Msg> {
        // No main window; everything is on the layer surface.
        widget::text("").into()
    }

    fn view_window(&self, id: SurfaceId) -> Element<'_, Msg> {
        if id == self.surface {
            self.panel()
        } else {
            widget::text("").into()
        }
    }
}

impl App {
    fn active_mode(&self) -> Option<&'static str> {
        self.modes.active_data::<&'static str>().copied()
    }

    fn set_status(&mut self, text: &str, busy: bool) {
        self.status = text.to_string();
        self.error = false;
        self.busy = busy;
    }

    fn set_error(&mut self, text: &str) {
        self.status = text.lines().next().unwrap_or(text).to_string();
        self.error = true;
        self.busy = false;
    }

    /// The source text is known: show it and start the first action.
    fn source_read(&mut self, result: Result<String, String>, first: &'static str) -> Task<Msg> {
        let text = match result {
            Ok(t) if !t.trim().is_empty() => t,
            Ok(_) => {
                self.source_title = "No text found".into();
                self.set_status("No text found in the selected area.", false);
                return Task::none();
            }
            Err(e) => {
                self.source_title = "No text".into();
                self.set_error(&e);
                return Task::none();
            }
        };
        let line: String = text
            .lines()
            .find(|l| !l.trim().is_empty())
            .unwrap_or("")
            .chars()
            .take(70)
            .collect();
        let n = text.lines().count();
        self.source_title = match n {
            0 | 1 => line,
            _ => format!("{line}  (+{} more lines)", n - 1),
        };
        self.text = text;
        if first == action::ASK {
            self.modes.deactivate();
            self.set_status("Type a question below.", false);
            return widget::text_input::focus(self.question_id.clone());
        }
        self.start(first, String::new())
    }

    /// Start (or restart) an action on the source text, streaming the answer.
    fn start(&mut self, act: &'static str, question: String) -> Task<Msg> {
        if self.text.trim().is_empty() {
            return Task::none();
        }
        self.generation += 1;
        let generation = self.generation;
        let stop_old = cancel(self.conn.clone(), self.job.take());
        self.request = None;
        self.answer.clear();
        self.done = false;
        self.copied = false;
        self.set_status("Thinking…", true);

        let mut options: HashMap<&'static str, String> = HashMap::new();
        if act == action::TRANSLATE {
            options.insert("to", self.languages[self.language].clone());
        }
        if act == action::ASK {
            options.insert("question", question);
        }
        let conn = self.conn.clone();
        let text = self.text.clone();
        let stream = iced::stream::channel(64, async move |mut out| {
            let c = match conn {
                Some(c) => c,
                None => match lishkara_client::connect().await {
                    Ok(c) => {
                        let _ = out.send(Msg::Connected(c.clone())).await;
                        c
                    }
                    Err(e) => {
                        let _ = out.send(Msg::Failed(generation, format!("{e:#}"))).await;
                        return;
                    }
                },
            };
            let opts: HashMap<&str, &str> = options.iter().map(|(k, v)| (*k, v.as_str())).collect();
            let mut answer = match lishkara_client::ask(&c, act, &text, &opts).await {
                Ok(a) => a,
                Err(e) => {
                    let _ = out.send(Msg::Failed(generation, format!("{e:#}"))).await;
                    return;
                }
            };
            let _ = out.send(Msg::Job(generation, answer.job.clone())).await;
            while let Some(event) = answer.next().await {
                let last = !matches!(event, Event::Output(_));
                if out.send(Msg::Answer(generation, event)).await.is_err() || last {
                    return;
                }
            }
            let _ = out
                .send(Msg::Failed(
                    generation,
                    "Lost the connection to lishkara-assistd.".into(),
                ))
                .await;
        });
        let (task, handle) = Task::run(stream, cosmic::Action::App).abortable();
        self.request = Some(handle.abort_on_drop());
        Task::batch([stop_old, task])
    }

    fn close(&mut self) -> Task<Msg> {
        self.generation += 1;
        self.request = None;
        cancel(self.conn.clone(), self.job.take()).chain(iced::exit())
    }

    fn panel(&self) -> Element<'_, Msg> {
        let space = theme::spacing();

        // ── Header: name, actions, language, close ──
        let header = widget::row::with_children(vec![
            widget::text::heading("✦ Lishkara")
                .class(theme::Text::Accent)
                .into(),
            segmented_control::horizontal(&self.modes)
                .on_activate(Msg::Mode)
                .width(Length::Shrink)
                .into(),
            widget::tooltip(
                widget::dropdown(&self.languages, Some(self.language), Msg::Language),
                widget::text::body("Translate into"),
                widget::tooltip::Position::Bottom,
            )
            .into(),
            widget::space::horizontal().into(),
            widget::tooltip(
                widget::button::icon(widget::icon::from_name("window-close-symbolic"))
                    .on_press(Msg::Close),
                widget::text::body("Close (Esc)"),
                widget::tooltip::Position::Bottom,
            )
            .into(),
        ])
        .spacing(space.space_xs)
        .align_y(Alignment::Center);

        // ── Source text (collapsed) ──
        let chevron = if self.source_open {
            "go-down-symbolic"
        } else {
            "go-next-symbolic"
        };
        let source_button = widget::button::custom(
            widget::row::with_children(vec![
                widget::icon::from_name(chevron).size(16).into(),
                widget::text::caption(&self.source_title).into(),
            ])
            .spacing(space.space_xxs)
            .align_y(Alignment::Center),
        )
        .class(theme::Button::Text)
        .on_press(Msg::ToggleSource);
        let mut source = widget::column::with_children(vec![source_button.into()]);
        if self.source_open {
            source = source.push(
                widget::scrollable(widget::container(widget::text::body(&self.text)).padding([
                    0,
                    space.space_s,
                    0,
                    space.space_s,
                ]))
                .height(Length::Shrink),
            );
        }

        // ── Answer: grows with the text, at least 200 and at most 440 px ──
        let spans: Vec<_> = markdown::spans(&self.answer)
            .into_iter()
            .map(|(text, style)| {
                let s: iced::advanced::text::Span<'_, ()> = span(text);
                match style {
                    markdown::Style::Plain => s,
                    markdown::Style::Bold => s.font(cosmic::font::bold()),
                    markdown::Style::Code => s.font(cosmic::font::mono()),
                    markdown::Style::Heading => s.font(cosmic::font::bold()).size(17),
                }
            })
            .collect();
        let answer = widget::scrollable(
            widget::container(rich_text(spans).size(15).width(Length::Fill)).padding([
                0,
                space.space_s,
                0,
                0,
            ]),
        )
        .anchor_bottom()
        .height(Length::Shrink);
        let answer = widget::row::with_children(vec![
            widget::space::vertical().height(200).width(0).into(),
            widget::container(answer)
                .max_height(440)
                .width(Length::Fill)
                .into(),
        ]);

        // ── Footer: status, copy ──
        let mut footer = widget::row::with_capacity(3)
            .spacing(space.space_xs)
            .align_y(Alignment::Center);
        if self.busy {
            footer = footer.push(widget::progress_bar::indeterminate_circular().size(16.0));
        }
        let mut status = widget::text::caption(&self.status).width(Length::Fill);
        if self.error {
            status = status.class(theme::Text::Custom(|t| iced::widget::text::Style {
                color: Some(t.cosmic().destructive_text_color().into()),
                ..Default::default()
            }));
        }
        footer = footer.push(status);
        let copy_icon = if self.copied {
            "object-select-symbolic"
        } else {
            "edit-copy-symbolic"
        };
        footer = footer.push(widget::tooltip(
            widget::button::icon(widget::icon::from_name(copy_icon))
                .on_press_maybe(self.done.then_some(Msg::Copy)),
            widget::text::body("Copy answer"),
            widget::tooltip::Position::Top,
        ));

        // ── Question ──
        let question = widget::text_input("Ask a question about this text…", &self.question)
            .id(self.question_id.clone())
            .on_input(Msg::Question)
            .on_submit(|_| Msg::Ask)
            .trailing_icon(
                widget::button::icon(widget::icon::from_name("mail-send-symbolic"))
                    .on_press(Msg::Ask)
                    .into(),
            );

        let content = widget::column::with_children(vec![
            header.into(),
            source.into(),
            widget::divider::horizontal::default().into(),
            answer.into(),
            footer.into(),
            question.into(),
        ])
        .spacing(space.space_s);

        // The panel: the theme's background, corners and divider color.
        let panel = widget::container(content)
            .padding(space.space_m)
            .width(Length::Fixed(WIDTH))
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
                    shadow: iced::Shadow {
                        color: iced::Color::from_rgba(0.0, 0.0, 0.0, 0.35),
                        offset: iced::Vector::new(0.0, 6.0),
                        blur_radius: 18.0,
                    },
                    ..Default::default()
                }
            }));

        widget::autosize::autosize(
            widget::container(panel).padding(SHADOW_ROOM),
            AUTOSIZE.clone(),
        )
        .min_width(1.0)
        .min_height(1.0)
        .into()
    }
}

fn mode_entity(
    modes: &segmented_button::SingleSelectModel,
    act: &str,
) -> Option<segmented_button::Entity> {
    modes
        .iter()
        .find(|&id| modes.data::<&'static str>(id).is_some_and(|a| *a == act))
}

/// OCR a captured region through lishkara-assistd.
async fn ocr(png: Vec<u8>) -> Result<String, String> {
    let result = async {
        let c = lishkara_client::connect().await?;
        let (text, _) = lishkara_client::proxy(&c)
            .await?
            .ocr(&png)
            .await
            .map_err(lishkara_client::explain_error)?;
        anyhow::Ok(text)
    }
    .await;
    result.map_err(|e| format!("{e:#}"))
}

/// Tell lishkara-assistd to stop a job (best effort).
fn cancel(conn: Option<zbus::Connection>, job: Option<String>) -> Task<Msg> {
    let (Some(c), Some(job)) = (conn, job) else {
        return Task::none();
    };
    iced::Task::<()>::future(async move {
        if let Ok(p) = lishkara_client::proxy(&c).await {
            let _ = p.cancel(&job).await;
        }
    })
    .discard()
}
