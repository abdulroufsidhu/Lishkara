// SPDX-License-Identifier: GPL-3.0-or-later
//! lishkara-launcher: type to find and start an installed app.
//!
//! Apps come from `.desktop` files (GIO, so every standard location and
//! `NoDisplay` rule is respected). The apps you start most come first. Running
//! it again while it's open closes it, so one hotkey toggles it.
//! See `docs/launcher.md`.

mod search;

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use adw::prelude::*;
use gtk::{gdk, gio, glib};
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};

const CSS: &str = include_str!("../../../data/css/lishkara-launcher.css");

fn main() -> glib::ExitCode {
    // Unique application: a second launch activates the first instance,
    // which then closes itself (toggle).
    let app = adw::Application::builder()
        .application_id("io.github.abdulroufsidhu.Lishkara.Launcher")
        .build();
    app.connect_activate(|app| {
        if let Some(window) = app.active_window() {
            window.close();
            return;
        }
        build(app);
    });
    app.run_with_args::<&str>(&[])
}

struct Entry {
    app: gio::AppInfo,
    id: String,
    name: String,
    /// Generic name, keywords, description, executable.
    extra: String,
    row: gtk::ListBoxRow,
}

/// How often each app was started from here (`~/.local/state/lishkara/launcher.json`).
#[derive(Default)]
struct Usage(HashMap<String, u64>);

impl Usage {
    fn path() -> std::path::PathBuf {
        lishkara_config::paths::state_dir().join("launcher.json")
    }
    fn load() -> Self {
        Self(
            std::fs::read_to_string(Self::path())
                .ok()
                .and_then(|s| serde_json::from_str(&s).ok())
                .unwrap_or_default(),
        )
    }
    fn bump(&mut self, id: &str) {
        *self.0.entry(id.to_string()).or_default() += 1;
        let path = Self::path();
        let _ = std::fs::create_dir_all(path.parent().expect("has parent"));
        if let Ok(text) = serde_json::to_string(&self.0) {
            let _ = std::fs::write(path, text);
        }
    }
    fn get(&self, id: &str) -> u64 {
        self.0.get(id).copied().unwrap_or(0)
    }
}

struct State {
    entries: Vec<Entry>,
    /// Current score per app id; absent = hidden.
    scores: HashMap<String, u32>,
    usage: Usage,
}

fn build(app: &adw::Application) {
    load_css();
    let window = adw::ApplicationWindow::builder()
        .application(app)
        .title("Apps")
        .default_width(600)
        .css_classes(["lishkara-launcher"])
        .build();
    if gtk4_layer_shell::is_supported() {
        window.init_layer_shell();
        window.set_namespace(Some("lishkara-launcher"));
        window.set_layer(Layer::Overlay);
        window.set_anchor(Edge::Top, true);
        window.set_margin(Edge::Top, 72);
        window.set_keyboard_mode(KeyboardMode::Exclusive);
        window.add_css_class("floating");
    }

    let search = gtk::SearchEntry::builder()
        .placeholder_text("Search apps…")
        .css_classes(["search"])
        .build();
    let list = gtk::ListBox::builder()
        .selection_mode(gtk::SelectionMode::Browse)
        .activate_on_single_click(true)
        .build();
    let empty = gtk::Label::builder()
        .label("No app matches")
        .css_classes(["empty"])
        .build();
    list.set_placeholder(Some(&empty));
    let scroller = gtk::ScrolledWindow::builder()
        .child(&list)
        .hscrollbar_policy(gtk::PolicyType::Never)
        .min_content_height(380)
        .max_content_height(380)
        .build();
    let panel = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(10)
        .width_request(560)
        .css_classes(["panel"])
        .build();
    panel.append(&search);
    panel.append(&scroller);
    window.set_content(Some(&panel));

    // ── Apps ──
    let mut entries: Vec<Entry> = gio::AppInfo::all()
        .into_iter()
        .filter(|a| a.should_show())
        .filter_map(|app| {
            let id = app.id()?.to_string();
            let name = app.display_name().to_string();
            let mut extra = vec![
                app.description().map(|d| d.to_string()).unwrap_or_default(),
                app.executable()
                    .map(|e| e.to_string_lossy().into_owned())
                    .unwrap_or_default(),
            ];
            if let Ok(d) = app.clone().downcast::<gio_unix::DesktopAppInfo>() {
                extra.push(d.generic_name().map(|g| g.to_string()).unwrap_or_default());
                extra.extend(d.keywords().iter().map(|k| k.to_string()));
            }
            let row = row_for(&app, &name);
            row.set_widget_name(&id);
            Some(Entry {
                app,
                id,
                name,
                extra: extra.join(" "),
                row,
            })
        })
        .collect();
    entries.sort_by_key(|e| e.name.to_lowercase());
    // Some apps ship several desktop files with the same name; keep one.
    entries.dedup_by(|a, b| a.name == b.name && a.app.executable() == b.app.executable());
    for e in &entries {
        list.append(&e.row);
    }

    let state = Rc::new(RefCell::new(State {
        scores: entries.iter().map(|e| (e.id.clone(), 0)).collect(),
        entries,
        usage: Usage::load(),
    }));

    {
        let state = state.clone();
        list.set_filter_func(move |row| {
            state
                .borrow()
                .scores
                .contains_key(row.widget_name().as_str())
        });
    }
    {
        let state = state.clone();
        list.set_sort_func(move |a, b| {
            let s = state.borrow();
            let key = |r: &gtk::ListBoxRow| {
                let id = r.widget_name();
                (
                    s.scores.get(id.as_str()).copied().unwrap_or(0),
                    s.usage.get(id.as_str()),
                )
            };
            // Best score, then most used, then (stable) alphabetical.
            key(b).cmp(&key(a)).into()
        });
    }

    let refilter = {
        let (state, list) = (state.clone(), list.clone());
        move |query: &str| {
            {
                let mut s = state.borrow_mut();
                let scores = s
                    .entries
                    .iter()
                    .filter_map(|e| Some((e.id.clone(), search::score(query, &e.name, &e.extra)?)))
                    .collect();
                s.scores = scores;
            }
            list.invalidate_filter();
            list.invalidate_sort();
            select_first(&list);
        }
    };
    refilter("");
    {
        let refilter = refilter.clone();
        search.connect_search_changed(move |e| refilter(&e.text()));
    }

    let launch = {
        let (state, window) = (state.clone(), window.clone());
        move |row: &gtk::ListBoxRow| {
            let id = row.widget_name().to_string();
            let app = state
                .borrow()
                .entries
                .iter()
                .find(|e| e.id == id)
                .map(|e| e.app.clone());
            if let Some(app) = app {
                let ctx = gdk::Display::default().map(|d| d.app_launch_context());
                match app.launch(&[], ctx.as_ref()) {
                    Ok(()) => state.borrow_mut().usage.bump(&id),
                    Err(e) => eprintln!("lishkara-launcher: cannot start {id}: {e}"),
                }
            }
            window.close();
        }
    };
    {
        let launch = launch.clone();
        list.connect_row_activated(move |_, row| launch(row));
    }
    {
        let (list, launch) = (list.clone(), launch.clone());
        search.connect_activate(move |_| {
            if let Some(row) = list.selected_row() {
                launch(&row);
            }
        });
    }

    // Arrow keys move through the list while typing stays in the search field.
    let keys = gtk::EventControllerKey::new();
    keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    {
        let (list, window, scroller) = (list.clone(), window.clone(), scroller.clone());
        keys.connect_key_pressed(move |_, key, _, _| {
            match key {
                gdk::Key::Escape => window.close(),
                gdk::Key::Down | gdk::Key::Up => {
                    move_selection(&list, &scroller, if key == gdk::Key::Down { 1 } else { -1 });
                }
                _ => return glib::Propagation::Proceed,
            }
            glib::Propagation::Stop
        });
    }
    window.add_controller(keys);

    window.present();
    search.grab_focus();
}

fn row_for(app: &gio::AppInfo, name: &str) -> gtk::ListBoxRow {
    let icon = match app.icon() {
        Some(i) => gtk::Image::from_gicon(&i),
        None => gtk::Image::from_icon_name("application-x-executable"),
    };
    icon.set_pixel_size(32);
    let title = gtk::Label::builder()
        .label(name)
        .xalign(0.0)
        .css_classes(["app-name"])
        .build();
    let text = gtk::Box::new(gtk::Orientation::Vertical, 1);
    text.append(&title);
    if let Some(d) = app.description().filter(|d| !d.is_empty()) {
        text.append(
            &gtk::Label::builder()
                .label(d.as_str())
                .xalign(0.0)
                .ellipsize(gtk::pango::EllipsizeMode::End)
                .css_classes(["app-description"])
                .build(),
        );
    }
    let content = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    content.append(&icon);
    content.append(&text);
    gtk::ListBoxRow::builder()
        .child(&content)
        .css_classes(["app"])
        .build()
}

fn visible_rows(list: &gtk::ListBox) -> Vec<gtk::ListBoxRow> {
    let mut rows = Vec::new();
    let mut i = 0;
    while let Some(row) = list.row_at_index(i) {
        if row.is_child_visible() {
            rows.push(row);
        }
        i += 1;
    }
    rows
}

fn select_first(list: &gtk::ListBox) {
    // row_at_index follows the sorted order.
    match visible_rows(list).first() {
        Some(row) => list.select_row(Some(row)),
        None => list.unselect_all(),
    }
}

/// Keyboard focus stays in the search field, so the list doesn't scroll by
/// itself: keep the selected row in view by hand.
fn move_selection(list: &gtk::ListBox, scroller: &gtk::ScrolledWindow, step: i32) {
    let rows = visible_rows(list);
    if rows.is_empty() {
        return;
    }
    let current = list
        .selected_row()
        .and_then(|s| rows.iter().position(|r| *r == s))
        .unwrap_or(0) as i32;
    let next = (current + step).clamp(0, rows.len() as i32 - 1) as usize;
    let row = &rows[next];
    list.select_row(Some(row));
    if let Some(bounds) = row.compute_bounds(list) {
        let adj = scroller.vadjustment();
        let (top, bottom) = (bounds.y() as f64, (bounds.y() + bounds.height()) as f64);
        if top < adj.value() {
            adj.set_value(top);
        } else if bottom > adj.value() + adj.page_size() {
            adj.set_value(bottom - adj.page_size());
        }
    }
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
    if let Ok(user) = std::fs::read_to_string(lishkara_config::paths::user_css()) {
        let p = gtk::CssProvider::new();
        p.load_from_string(&user);
        gtk::style_context_add_provider_for_display(
            &display,
            &p,
            gtk::STYLE_PROVIDER_PRIORITY_USER,
        );
    }
}
