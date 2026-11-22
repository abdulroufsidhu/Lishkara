// SPDX-License-Identifier: GPL-3.0-or-later
//! noor-assist: a popup that explains, summarizes, translates or answers
//! questions about text from the screen, the selection or the clipboard.
//! Answers stream in as they're written. See `docs/explain.md`.

mod markdown;

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use adw::prelude::*;
use clap::Parser;
use gtk::{gdk, glib};
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};
use noor_client::{Event, action};
use noor_config::{Config, feature};

const CSS: &str = include_str!("../../../data/css/noor-assist.css");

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
    name = "noor-assist",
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

/// Where the text comes from, resolved before the window opens.
enum Source {
    Text(String),
    Image(Vec<u8>),
}

fn main() -> glib::ExitCode {
    let args = Args::parse();
    let config = Config::load().unwrap_or_default();
    if !config.feature_enabled(feature::EXPLAIN) {
        noor_client::notify(
            "Explain is turned off",
            "Turn it on in ~/.config/noor/noor.toml ([features] explain = true).",
            "dialog-information",
        );
        return glib::ExitCode::FAILURE;
    }
    if !action::ALL.contains(&args.action.as_str()) {
        eprintln!("noor-assist: unknown action '{}'", args.action);
        return glib::ExitCode::FAILURE;
    }

    // Start loading the model now, while the user is still selecting.
    std::thread::spawn(|| {
        let _ = zbus::block_on(async {
            let conn = noor_client::connect().await?;
            let p = noor_client::proxy(&conn).await?;
            let _ = p.prepare(feature::EXPLAIN).await;
            anyhow::Ok(())
        });
    });

    let source = if let Some(t) = args.text.clone() {
        Source::Text(t)
    } else if args.selection || args.clipboard {
        match noor_client::paste(args.selection) {
            Ok(t) if !t.trim().is_empty() => Source::Text(t),
            Ok(_) => {
                let what = if args.selection {
                    "selected"
                } else {
                    "on the clipboard"
                };
                noor_client::notify(
                    "Nothing to explain",
                    &format!("There is no text {what}."),
                    "dialog-information",
                );
                return glib::ExitCode::SUCCESS;
            }
            Err(e) => {
                eprintln!("noor-assist: {e:#}");
                return glib::ExitCode::FAILURE;
            }
        }
    } else {
        // --region, the default. The popup opens only after the selection,
        // so it never covers what the user wants to select.
        match noor_client::capture_region() {
            Ok(Some(png)) => Source::Image(png),
            Ok(None) => return glib::ExitCode::SUCCESS, // cancelled
            Err(e) => {
                eprintln!("noor-assist: {e:#}");
                return glib::ExitCode::FAILURE;
            }
        }
    };

    let app = adw::Application::builder()
        .application_id("io.github.abdulroufsidhu.Noor.Assistant")
        .flags(gtk::gio::ApplicationFlags::NON_UNIQUE)
        .build();
    let source = RefCell::new(Some(source));
    app.connect_activate(move |app| {
        if let Some(source) = source.take() {
            build(app, &config, &args, source);
        }
    });
    app.run_with_args::<&str>(&[])
}

struct Ui {
    view: gtk::TextView,
    buffer: gtk::TextBuffer,
    end_mark: gtk::TextMark,
    status: gtk::Label,
    spinner: gtk::Spinner,
    copy: gtk::Button,
    source_label: gtk::Label,
    source_expander: gtk::Expander,
    language: gtk::DropDown,
    text: RefCell<String>,
    answer: RefCell<String>,
    /// Bumped on every new request; older streams stop updating the view.
    generation: Cell<u64>,
    job: RefCell<Option<String>>,
    conn: RefCell<Option<zbus::Connection>>,
}

fn build(app: &adw::Application, config: &Config, args: &Args, source: Source) {
    load_css();
    let window = adw::ApplicationWindow::builder()
        .application(app)
        .title("Noor")
        .default_width(660)
        .css_classes(["noor-assist"])
        .build();
    if gtk4_layer_shell::is_supported() {
        window.init_layer_shell();
        window.set_namespace(Some("noor-assist"));
        window.set_layer(Layer::Overlay);
        window.set_anchor(Edge::Top, true);
        window.set_margin(Edge::Top, 56);
        // Gets the keyboard at once, so typing and Esc work without a click.
        window.set_keyboard_mode(KeyboardMode::Exclusive);
        window.add_css_class("floating");
    }

    // ── Header: name, actions, language, close ──
    let brand = gtk::Label::builder()
        .label("✦ Noor")
        .css_classes(["brand"])
        .build();
    let actions = gtk::Box::builder()
        .spacing(4)
        .css_classes(["actions"])
        .build();
    let explain = gtk::ToggleButton::with_label("Explain");
    let summarize = gtk::ToggleButton::with_label("Summarize");
    let translate = gtk::ToggleButton::with_label("Translate");
    summarize.set_group(Some(&explain));
    translate.set_group(Some(&explain));
    for b in [&explain, &summarize, &translate] {
        actions.append(b);
    }
    let default_lang = args
        .to
        .clone()
        .unwrap_or_else(|| config.llm.translate_to.clone());
    let mut langs = vec![default_lang.clone()];
    langs.extend(
        LANGUAGES
            .iter()
            .map(|s| s.to_string())
            .filter(|l| *l != default_lang),
    );
    let lang_refs: Vec<&str> = langs.iter().map(String::as_str).collect();
    let language = gtk::DropDown::from_strings(&lang_refs);
    language.set_tooltip_text(Some("Translate into"));
    let close = gtk::Button::from_icon_name("window-close-symbolic");
    close.add_css_class("flat");
    close.set_tooltip_text(Some("Close (Esc)"));
    let header = gtk::Box::builder().spacing(6).build();
    header.append(&brand);
    header.append(&actions);
    header.append(&language);
    let filler = gtk::Box::builder().hexpand(true).build();
    header.append(&filler);
    header.append(&close);

    // ── Source text (collapsed) ──
    let source_label = gtk::Label::builder()
        .wrap(true)
        .wrap_mode(gtk::pango::WrapMode::WordChar)
        .xalign(0.0)
        .selectable(true)
        .css_classes(["source"])
        .build();
    let source_expander = gtk::Expander::builder()
        .label("Reading text…")
        .child(&source_label)
        .css_classes(["source"])
        .build();

    // ── Answer ──
    let buffer = gtk::TextBuffer::new(None);
    buffer.create_tag(Some("bold"), &[("weight", &700)]);
    buffer.create_tag(Some("heading"), &[("weight", &700), ("scale", &1.12)]);
    buffer.create_tag(Some("code"), &[("family", &"monospace")]);
    let end_mark = buffer.create_mark(None, &buffer.end_iter(), false);
    let view = gtk::TextView::builder()
        .buffer(&buffer)
        .editable(false)
        .cursor_visible(false)
        .wrap_mode(gtk::WrapMode::WordChar)
        .top_margin(6)
        .bottom_margin(6)
        .css_classes(["answer"])
        .build();
    let scroller = gtk::ScrolledWindow::builder()
        .child(&view)
        .hscrollbar_policy(gtk::PolicyType::Never)
        .propagate_natural_height(true)
        // A wrapped TextView reports its natural height late while text
        // streams in, so give the answer real room from the start.
        .min_content_height(200)
        .max_content_height(440)
        .vexpand(true)
        .build();

    // ── Footer: status, copy, question ──
    let spinner = gtk::Spinner::new();
    let status = gtk::Label::builder()
        .xalign(0.0)
        .hexpand(true)
        .ellipsize(gtk::pango::EllipsizeMode::End)
        .css_classes(["status"])
        .build();
    let copy = gtk::Button::builder()
        .icon_name("edit-copy-symbolic")
        .tooltip_text("Copy answer")
        .css_classes(["flat"])
        .sensitive(false)
        .build();
    let footer = gtk::Box::builder().spacing(8).build();
    footer.append(&spinner);
    footer.append(&status);
    footer.append(&copy);
    let question = gtk::Entry::builder()
        .placeholder_text("Ask a question about this text…")
        .css_classes(["question"])
        .secondary_icon_name("mail-send-symbolic")
        .build();

    let panel = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(10)
        .width_request(620)
        .css_classes(["panel"])
        .build();
    panel.append(&header);
    panel.append(&source_expander);
    panel.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
    panel.append(&scroller);
    panel.append(&footer);
    panel.append(&question);
    window.set_content(Some(&panel));

    let ui = Rc::new(Ui {
        view,
        buffer,
        end_mark,
        status,
        spinner,
        copy: copy.clone(),
        source_label,
        source_expander,
        language: language.clone(),
        text: RefCell::default(),
        answer: RefCell::default(),
        generation: Cell::new(0),
        job: RefCell::default(),
        conn: RefCell::default(),
    });

    // ── Behaviour ──
    for (button, act) in [
        (&explain, action::EXPLAIN),
        (&summarize, action::SUMMARIZE),
        (&translate, action::TRANSLATE),
    ] {
        let ui = ui.clone();
        button.connect_toggled(move |b| {
            if b.is_active() {
                start(&ui, act, "");
            }
        });
    }
    {
        let (ui, translate) = (ui.clone(), translate.clone());
        language.connect_selected_notify(move |_| {
            if translate.is_active() {
                start(&ui, action::TRANSLATE, "");
            } else {
                translate.set_active(true);
            }
        });
    }
    {
        let ui = ui.clone();
        let buttons = [explain.clone(), summarize.clone(), translate.clone()];
        let ask = move |entry: &gtk::Entry| {
            let q = entry.text().to_string();
            if q.trim().is_empty() {
                return;
            }
            // No action button stays highlighted for a question.
            for b in &buttons {
                b.set_active(false);
            }
            start(&ui, action::ASK, &q);
        };
        let ask2 = ask.clone();
        question.connect_activate(ask);
        question.connect_icon_release(move |e, _| ask2(e));
    }
    {
        let ui = ui.clone();
        copy.connect_clicked(move |b| {
            // wl-copy keeps the text available after this window closes.
            if noor_client::copy_to_clipboard(&ui.answer.borrow()).is_ok() {
                b.set_icon_name("object-select-symbolic");
            }
        });
    }
    {
        let window = window.clone();
        close.connect_clicked(move |_| window.close());
    }
    let keys = gtk::EventControllerKey::new();
    {
        let window = window.clone();
        keys.connect_key_pressed(move |_, key, _, _| {
            if key == gdk::Key::Escape {
                window.close();
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        });
    }
    window.add_controller(keys);
    {
        let ui = ui.clone();
        window.connect_close_request(move |_| {
            ui.generation.set(ui.generation.get() + 1);
            cancel_job(&ui);
            glib::Propagation::Proceed
        });
    }

    // Which button starts highlighted.
    let first = match args.action.as_str() {
        action::SUMMARIZE => Some(&summarize),
        action::TRANSLATE => Some(&translate),
        action::ASK => None,
        _ => Some(&explain),
    };
    window.present();

    let first = first.cloned();
    let ui2 = ui.clone();
    let question = question.clone();
    glib::spawn_future_local(async move {
        let text = match source {
            Source::Text(t) => t,
            Source::Image(png) => match read_image(&ui2, png).await {
                Some(t) => t,
                None => return,
            },
        };
        set_source(&ui2, &text);
        match first {
            Some(button) => button.set_active(true), // starts the action
            None => {
                set_status(&ui2, "Type a question below.", false);
                question.grab_focus();
            }
        }
    });
}

fn load_css() {
    let display = gdk::Display::default().expect("a display");
    let builtin = gtk::CssProvider::new();
    builtin.load_from_string(CSS);
    gtk::style_context_add_provider_for_display(
        &display,
        &builtin,
        gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
    );
    if let Ok(user) = std::fs::read_to_string(noor_config::paths::user_css()) {
        let p = gtk::CssProvider::new();
        p.load_from_string(&user);
        gtk::style_context_add_provider_for_display(
            &display,
            &p,
            gtk::STYLE_PROVIDER_PRIORITY_USER,
        );
    }
}

async fn conn(ui: &Ui) -> anyhow::Result<zbus::Connection> {
    if let Some(c) = ui.conn.borrow().clone() {
        return Ok(c);
    }
    let c = noor_client::connect().await?;
    *ui.conn.borrow_mut() = Some(c.clone());
    Ok(c)
}

/// OCR the selected region. None if there is nothing to work with.
async fn read_image(ui: &Ui, png: Vec<u8>) -> Option<String> {
    set_status(ui, "Reading text…", true);
    let result = async {
        let c = conn(ui).await?;
        let (text, _) = noor_client::proxy(&c)
            .await?
            .ocr(&png)
            .await
            .map_err(noor_client::explain_error)?;
        anyhow::Ok(text)
    }
    .await;
    match result {
        Ok(t) if !t.trim().is_empty() => Some(t),
        Ok(_) => {
            ui.source_expander.set_label(Some("No text found"));
            set_status(ui, "No text found in the selected area.", false);
            None
        }
        Err(e) => {
            set_error(ui, &format!("{e:#}"));
            None
        }
    }
}

fn set_source(ui: &Ui, text: &str) {
    *ui.text.borrow_mut() = text.to_string();
    let first: String = text
        .lines()
        .find(|l| !l.trim().is_empty())
        .unwrap_or("")
        .chars()
        .take(70)
        .collect();
    let n = text.lines().count();
    ui.source_expander.set_label(Some(&format!(
        "{first}{}",
        if n > 1 {
            format!("  (+{} more lines)", n - 1)
        } else {
            String::new()
        }
    )));
    ui.source_label.set_text(text);
}

fn set_status(ui: &Ui, text: &str, busy: bool) {
    ui.status.remove_css_class("error");
    ui.status.set_text(text);
    ui.spinner.set_spinning(busy);
}

fn set_error(ui: &Ui, text: &str) {
    ui.spinner.set_spinning(false);
    ui.status.add_css_class("error");
    ui.status.set_text(text.lines().next().unwrap_or(text));
    ui.status.set_tooltip_text(Some(text));
}

fn render(ui: &Ui) {
    let answer = ui.answer.borrow();
    ui.buffer.set_text("");
    for (s, style) in markdown::spans(&answer) {
        let mut end = ui.buffer.end_iter();
        match style {
            markdown::Style::Plain => ui.buffer.insert(&mut end, &s),
            markdown::Style::Bold => ui.buffer.insert_with_tags_by_name(&mut end, &s, &["bold"]),
            markdown::Style::Code => ui.buffer.insert_with_tags_by_name(&mut end, &s, &["code"]),
            markdown::Style::Heading => {
                ui.buffer
                    .insert_with_tags_by_name(&mut end, &s, &["heading"])
            }
        }
    }
    ui.buffer.move_mark(&ui.end_mark, &ui.buffer.end_iter());
    ui.view.scroll_mark_onscreen(&ui.end_mark);
}

fn cancel_job(ui: &Ui) {
    let (Some(job), Some(c)) = (ui.job.take(), ui.conn.borrow().clone()) else {
        return;
    };
    glib::spawn_future_local(async move {
        if let Ok(p) = noor_client::proxy(&c).await {
            let _ = p.cancel(&job).await;
        }
    });
}

/// Start (or restart) an action on the source text, streaming the answer.
fn start(ui: &Rc<Ui>, act: &'static str, question: &str) {
    let text = ui.text.borrow().clone();
    if text.trim().is_empty() {
        return;
    }
    let generation_id = ui.generation.get() + 1;
    ui.generation.set(generation_id);
    cancel_job(ui);
    ui.answer.borrow_mut().clear();
    render(ui);
    ui.copy.set_sensitive(false);
    ui.copy.set_icon_name("edit-copy-symbolic");
    ui.status.set_tooltip_text(None);
    set_status(ui, "Thinking…", true);

    let mut options: HashMap<&str, String> = HashMap::new();
    if act == action::TRANSLATE {
        let lang = ui
            .language
            .selected_item()
            .and_downcast::<gtk::StringObject>()
            .map(|s| s.string().to_string())
            .unwrap_or_default();
        options.insert("to", lang);
    }
    if act == action::ASK {
        options.insert("question", question.to_string());
    }

    let ui = ui.clone();
    glib::spawn_future_local(async move {
        let opts: HashMap<&str, &str> = options.iter().map(|(k, v)| (*k, v.as_str())).collect();
        let started = async {
            let c = conn(&ui).await?;
            noor_client::ask(&c, act, &text, &opts).await
        }
        .await;
        let mut answer = match started {
            Ok(a) => a,
            Err(e) => {
                if ui.generation.get() == generation_id {
                    set_error(&ui, &format!("{e:#}"));
                }
                return;
            }
        };
        if ui.generation.get() != generation_id {
            // Superseded while starting: stop it right away.
            *ui.job.borrow_mut() = Some(answer.job.clone());
            cancel_job(&ui);
            return;
        }
        *ui.job.borrow_mut() = Some(answer.job.clone());
        while let Some(event) = answer.next().await {
            if ui.generation.get() != generation_id {
                return;
            }
            match event {
                Event::Output(piece) => {
                    if ui.answer.borrow().is_empty() {
                        set_status(&ui, "Writing…", true);
                    }
                    ui.answer.borrow_mut().push_str(&piece);
                    render(&ui);
                }
                Event::Finished(stats) => {
                    ui.job.take();
                    set_status(&ui, &noor_client::describe_stats(&stats), false);
                    ui.copy.set_sensitive(true);
                    return;
                }
                Event::Failed(msg) => {
                    ui.job.take();
                    set_error(&ui, &msg);
                    return;
                }
            }
        }
        set_error(&ui, "Lost the connection to noor-assistd.");
    });
}
