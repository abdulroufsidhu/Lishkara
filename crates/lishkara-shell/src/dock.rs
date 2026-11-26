// SPDX-License-Identifier: GPL-3.0-or-later
//! The dock: a floating row of app icons at the bottom of the screen, the
//! GNOME / Ubuntu Dock way. One icon per app (not per window): pinned apps
//! first, then other running apps, then Show Apps. Dots under an icon count
//! its windows. See docs/dock.md.
//!
//! Click: start the app; focus it; if it's already focused, minimize it (one
//! window) or switch to its next window. Middle-click: new window.
//! Right-click: windows, app actions, Pin/Unpin, Quit.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gio_unix::DesktopAppInfo;
use gtk::glib;
use gtk::prelude::*;
use gtk4_layer_shell::{Edge, Layer, LayerShell};
use lishkara_config::Config;

use crate::apps;
use crate::hyprland::{self, Window};

/// How long a just-started app shows as starting while we wait for its window.
const STARTING: Duration = Duration::from_secs(12);
const MAX_DOTS: usize = 3;

/// One dock icon.
#[derive(Clone)]
struct Item {
    /// Desktop id (`firefox.desktop`), or `class:<class>` for windows that
    /// don't match an installed app.
    key: String,
    app: Option<DesktopAppInfo>,
    name: String,
    class: String,
    pinned: bool,
    /// In a stable order (workspace, then position).
    windows: Vec<Window>,
    starting: bool,
}

impl Item {
    fn focused(&self) -> bool {
        self.windows.iter().any(|w| w.focused && !w.minimized())
    }
}

// Rebuild only when something shown changed (app objects aren't compared).
impl PartialEq for Item {
    fn eq(&self, o: &Self) -> bool {
        (&self.key, self.pinned, &self.windows, self.starting)
            == (&o.key, o.pinned, &o.windows, o.starting)
    }
}

struct Dock {
    row: gtk::Box,
    icon_size: i32,
    hypr: bool,
    pins: RefCell<Vec<String>>,
    /// Unpinned running apps in the order they first appeared, so icons
    /// don't jump around when windows move.
    order: RefCell<Vec<String>>,
    starting: RefCell<HashMap<String, Instant>>,
    shown: RefCell<Vec<Item>>,
    /// While a menu is open the dock isn't rebuilt (it would close it).
    menu_open: Cell<bool>,
    /// Autohide only.
    revealer: Option<gtk::Revealer>,
    hovered: Cell<bool>,
}

pub fn build(
    app: &adw::Application,
    config: &Config,
    monitor: &gtk::gdk::Monitor,
) -> gtk::ApplicationWindow {
    let window = gtk::ApplicationWindow::builder()
        .application(app)
        .title("Lishkara dock")
        .css_classes(["lishkara-dock"])
        .build();
    window.init_layer_shell();
    window.set_monitor(Some(monitor));
    window.set_namespace(Some("lishkara-dock"));
    window.set_layer(Layer::Top);
    // Anchored to the bottom edge only: centered, as wide as its icons.
    window.set_anchor(Edge::Bottom, true);

    let row = gtk::Box::builder()
        .orientation(gtk::Orientation::Horizontal)
        .spacing(4)
        .css_classes(["dock"])
        .build();
    let hypr = hyprland::available();

    let revealer = config.dock.autohide.then(|| {
        gtk::Revealer::builder()
            .transition_type(gtk::RevealerTransitionType::SlideUp)
            .transition_duration(if config.shell.animations { 200 } else { 0 })
            .child(&row)
            .build()
    });
    match &revealer {
        Some(revealer) => {
            // Windows may go under the dock. A thin strip stays at the bottom
            // edge, below where the dock appears; touching it brings it back.
            window.set_exclusive_zone(0);
            let column = gtk::Box::new(gtk::Orientation::Vertical, 0);
            column.append(revealer);
            column.append(
                &gtk::Box::builder()
                    .height_request(4)
                    .width_request(240)
                    .css_classes(["dock-edge"])
                    .build(),
            );
            window.set_child(Some(&column));
        }
        None => {
            // Keep windows clear of the dock.
            window.auto_exclusive_zone_enable();
            window.set_child(Some(&row));
        }
    }

    let dock = Rc::new(Dock {
        row,
        icon_size: config.dock.icon_size.clamp(16, 128),
        hypr,
        pins: RefCell::new(load_pins()),
        order: RefCell::default(),
        starting: RefCell::default(),
        shown: RefCell::default(),
        menu_open: Cell::new(false),
        revealer,
        hovered: Cell::new(false),
    });

    if dock.revealer.is_some() {
        let motion = gtk::EventControllerMotion::new();
        let d = dock.clone();
        motion.connect_enter(move |_, _, _| {
            d.hovered.set(true);
            d.set_revealed(true);
        });
        let d = dock.clone();
        motion.connect_leave(move |_| {
            d.hovered.set(false);
            let d = d.clone();
            glib::timeout_add_local_once(Duration::from_millis(500), move || d.maybe_hide());
        });
        window.add_controller(motion);
    }

    refresh(&dock);
    if hypr {
        let rx = hyprland::subscribe();
        let d = dock.clone();
        glib::spawn_future_local(async move {
            while let Ok(event) = rx.recv().await {
                let relevant = matches!(
                    event.as_str(),
                    "openwindow"
                        | "closewindow"
                        | "movewindowv2"
                        | "activewindowv2"
                        | "windowtitlev2"
                );
                if relevant {
                    while rx.try_recv().is_ok() {}
                    refresh(&d);
                }
            }
        });
    }
    window.present();
    window
}

impl Dock {
    fn set_revealed(&self, show: bool) {
        if let Some(r) = &self.revealer {
            r.set_reveal_child(show);
        }
    }

    fn maybe_hide(&self) {
        if !self.hovered.get() && !self.menu_open.get() {
            self.set_revealed(false);
        }
    }
}

/// Pinned, then running, apps as they should appear now.
fn items(dock: &Dock) -> Vec<Item> {
    let mut items: Vec<Item> = dock
        .pins
        .borrow()
        .iter()
        .filter_map(|id| {
            let app = apps::by_id(id)?;
            Some(Item {
                key: id.clone(),
                name: app.display_name().to_string(),
                class: String::new(),
                app: Some(app),
                pinned: true,
                windows: Vec::new(),
                starting: false,
            })
        })
        .collect();
    let windows = if dock.hypr {
        hyprland::windows().unwrap_or_default()
    } else {
        Vec::new()
    };
    let pinned = items.len();
    for w in windows {
        let app = apps::for_class(&w.class);
        let key = app
            .as_ref()
            .and_then(|a| a.id())
            .map_or_else(|| format!("class:{}", w.class), |id| id.to_string());
        if let Some(item) = items.iter_mut().find(|i| i.key == key) {
            item.windows.push(w);
            continue;
        }
        let name = app.as_ref().map_or_else(
            || match w.class.is_empty() {
                true => w.short_title(),
                false => w.class.clone(),
            },
            |a| a.display_name().to_string(),
        );
        items.push(Item {
            key,
            app,
            name,
            class: w.class.clone(),
            pinned: false,
            windows: vec![w],
            starting: false,
        });
    }

    // Stable order for running, unpinned apps: first seen, first shown.
    let mut order = dock.order.borrow_mut();
    let running: Vec<&str> = items[pinned..].iter().map(|i| i.key.as_str()).collect();
    order.retain(|k| running.contains(&k.as_str()));
    for k in running {
        if !order.iter().any(|o| o == k) {
            order.push(k.to_string());
        }
    }
    items[pinned..].sort_by_key(|i| order.iter().position(|o| *o == i.key));

    // "Starting" until a window shows up, or for STARTING at most.
    let mut starting = dock.starting.borrow_mut();
    starting.retain(|key, since| {
        since.elapsed() < STARTING && !items.iter().any(|i| &i.key == key && !i.windows.is_empty())
    });
    for item in &mut items {
        item.starting = starting.contains_key(&item.key);
    }
    items
}

fn refresh(dock: &Rc<Dock>) {
    if dock.menu_open.get() {
        return; // the menu's close handler refreshes
    }
    let items = items(dock);
    if *dock.shown.borrow() == items {
        return;
    }
    while let Some(child) = dock.row.first_child() {
        dock.row.remove(&child);
    }
    let first_running = items.iter().position(|i| !i.pinned);
    for (n, item) in items.iter().enumerate() {
        // GNOME puts a separator between favorites and other running apps.
        if Some(n) == first_running && n > 0 {
            dock.row.append(&separator());
        }
        dock.row.append(&icon_button(dock, item));
    }
    if !items.is_empty() {
        dock.row.append(&separator());
    }
    dock.row.append(&show_apps_button(dock.icon_size));
    *dock.shown.borrow_mut() = items;
}

fn separator() -> gtk::Separator {
    gtk::Separator::builder()
        .orientation(gtk::Orientation::Vertical)
        .css_classes(["dock-separator"])
        .build()
}

fn icon_button(dock: &Rc<Dock>, item: &Item) -> gtk::Button {
    let icon = match item.app.as_ref().and_then(|a| a.icon()) {
        Some(icon) => icon,
        None => apps::icon_for_class(&item.class),
    };
    let image = gtk::Image::from_gicon(&icon);
    image.set_pixel_size(dock.icon_size);

    // Running indicator: one dot per window, up to three.
    let dots = gtk::Box::builder()
        .orientation(gtk::Orientation::Horizontal)
        .spacing(3)
        .halign(gtk::Align::Center)
        .css_classes(["dots"])
        .build();
    for _ in 0..item.windows.len().min(MAX_DOTS) {
        dots.append(&gtk::Box::builder().css_classes(["dot"]).build());
    }
    let content = gtk::Box::new(gtk::Orientation::Vertical, 3);
    content.append(&image);
    content.append(&dots);

    let button = gtk::Button::builder()
        .child(&content)
        .css_classes(["dock-item"])
        .focusable(false)
        .tooltip_text(&item.name)
        .build();
    if !item.windows.is_empty() {
        button.add_css_class("running");
    }
    if item.focused() {
        button.add_css_class("focused");
    }
    if !item.windows.is_empty() && item.windows.iter().all(Window::minimized) {
        button.add_css_class("minimized");
    }
    if item.starting {
        button.add_css_class("starting");
    }

    let (d, it) = (dock.clone(), item.clone());
    button.connect_clicked(move |_| activate(&d, &it));

    let other = gtk::GestureClick::builder().button(0).build();
    let (d, it, weak) = (dock.clone(), item.clone(), button.downgrade());
    other.connect_pressed(move |g, _, _, _| match g.current_button() {
        2 => {
            if let Some(app) = &it.app {
                start(&d, &it.key, app);
            }
        }
        3 => {
            if let Some(b) = weak.upgrade() {
                menu(&d, &b, &it);
            }
        }
        _ => {}
    });
    button.add_controller(other);
    button
}

fn show_apps_button(icon_size: i32) -> gtk::Button {
    let image = gtk::Image::from_icon_name("view-app-grid-symbolic");
    image.set_pixel_size(icon_size * 2 / 3);
    image.set_size_request(icon_size, icon_size);
    let content = gtk::Box::new(gtk::Orientation::Vertical, 3);
    content.append(&image);
    content.append(&gtk::Box::builder().css_classes(["dots"]).build());
    let button = gtk::Button::builder()
        .child(&content)
        .css_classes(["dock-item", "show-apps"])
        .focusable(false)
        .tooltip_text("Show Apps")
        .build();
    button.connect_clicked(|_| crate::modules::spawn("lishkara-launcher", &[]));
    button
}

/// What a left click on an app icon does.
#[derive(Debug, PartialEq)]
enum Click {
    Start,
    Focus(String),
    Minimize(String),
    /// Bring these back, in this order (the last one ends up focused).
    Restore(Vec<String>),
}

fn on_click(windows: &[Window]) -> Click {
    if windows.is_empty() {
        return Click::Start;
    }
    let visible: Vec<&Window> = windows.iter().filter(|w| !w.minimized()).collect();
    if visible.is_empty() {
        // Everything minimized: bring it all back, most recent on top.
        let mut all: Vec<&Window> = windows.iter().collect();
        all.sort_by_key(|w| std::cmp::Reverse(w.focus_order));
        return Click::Restore(all.iter().map(|w| w.address.clone()).collect());
    }
    match visible.iter().position(|w| w.focused) {
        // The app's only window is focused: minimize it.
        Some(i) if visible.len() == 1 => Click::Minimize(visible[i].address.clone()),
        // Several windows: go to the next one.
        Some(i) => Click::Focus(visible[(i + 1) % visible.len()].address.clone()),
        // Not focused: its most recently used window.
        None => Click::Focus(
            visible
                .iter()
                .min_by_key(|w| w.focus_order)
                .expect("not empty")
                .address
                .clone(),
        ),
    }
}

/// Left click.
fn activate(dock: &Rc<Dock>, item: &Item) {
    match on_click(&item.windows) {
        Click::Start => {
            if let Some(app) = &item.app {
                start(dock, &item.key, app);
            }
        }
        Click::Focus(a) => hyprland::focus_window(&a),
        Click::Minimize(a) => hyprland::minimize(&a),
        Click::Restore(all) => all.iter().for_each(|a| hyprland::restore(a)),
    }
}

fn start(dock: &Rc<Dock>, key: &str, app: &DesktopAppInfo) {
    if !apps::launch(app) {
        return;
    }
    dock.starting
        .borrow_mut()
        .insert(key.to_string(), Instant::now());
    refresh(dock);
    let d = dock.clone();
    glib::timeout_add_local_once(STARTING, move || refresh(&d));
}

/// Right-click menu.
fn menu(dock: &Rc<Dock>, button: &gtk::Button, item: &Item) {
    let list = gtk::Box::new(gtk::Orientation::Vertical, 2);
    let popover = gtk::Popover::builder()
        .child(&list)
        .position(gtk::PositionType::Top)
        .build();
    popover.add_css_class("lishkara-menu");
    popover.set_parent(button);
    let add = |label: &str, action: Box<dyn Fn()>| {
        let b = gtk::Button::builder()
            .label(label)
            .css_classes(["flat"])
            .build();
        if let Some(l) = b.child().and_downcast::<gtk::Label>() {
            l.set_xalign(0.0);
            l.set_max_width_chars(36);
            l.set_ellipsize(gtk::pango::EllipsizeMode::End);
        }
        let p = popover.clone();
        b.connect_clicked(move |_| {
            p.popdown();
            action();
        });
        list.append(&b);
    };
    let divide = |list: &gtk::Box| {
        if list.first_child().is_some() {
            list.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
        }
    };

    // Open windows.
    for w in &item.windows {
        let label = match w.minimized() {
            true => format!("{}  (minimized)", w.short_title()),
            false => w.short_title(),
        };
        let (addr, minimized) = (w.address.clone(), w.minimized());
        add(
            &label,
            Box::new(move || match minimized {
                true => hyprland::restore(&addr),
                false => hyprland::focus_window(&addr),
            }),
        );
    }

    if let Some(app) = &item.app {
        // The app's own actions ("New Private Window", …).
        let actions = app.list_actions();
        if !actions.is_empty() {
            divide(&list);
        }
        for action in actions {
            let (app, action) = (app.clone(), action.to_string());
            add(
                &app.action_name(&action),
                Box::new(move || apps::launch_action(&app, &action)),
            );
        }
        divide(&list);
        if !item.windows.is_empty() {
            let (d, key, app) = (dock.clone(), item.key.clone(), app.clone());
            add("New Window", Box::new(move || start(&d, &key, &app)));
        }
        let (d, key, pinned) = (dock.clone(), item.key.clone(), item.pinned);
        add(
            if pinned {
                "Unpin from Dock"
            } else {
                "Pin to Dock"
            },
            Box::new(move || set_pinned(&d, &key, !pinned)),
        );
    }

    if !item.windows.is_empty() {
        divide(&list);
        let addrs: Vec<String> = item.windows.iter().map(|w| w.address.clone()).collect();
        let label = match addrs.len() {
            1 => "Quit".to_string(),
            n => format!("Close {n} Windows"),
        };
        add(
            &label,
            Box::new(move || addrs.iter().for_each(|a| hyprland::close(a))),
        );
    }

    dock.menu_open.set(true);
    let d = dock.clone();
    popover.connect_closed(move |p| {
        let p = p.clone();
        let d = d.clone();
        // After the clicked item's action has run.
        glib::idle_add_local_once(move || {
            p.unparent();
            d.menu_open.set(false);
            refresh(&d);
            d.maybe_hide();
        });
    });
    popover.popup();
}

fn set_pinned(dock: &Rc<Dock>, key: &str, pin: bool) {
    {
        let mut pins = dock.pins.borrow_mut();
        pins.retain(|k| k != key);
        if pin {
            pins.push(key.to_string());
        }
        save_pins(&pins);
    }
    refresh(dock);
}

// ── Pinned apps: ~/.config/lishkara/dock.json ───────────────────────────────

fn pins_path() -> std::path::PathBuf {
    lishkara_config::paths::config_dir().join("dock.json")
}

fn load_pins() -> Vec<String> {
    match std::fs::read_to_string(pins_path()) {
        Ok(text) => parse_pins(&text).unwrap_or_else(|| {
            eprintln!(
                "lishkara-shell: {} is not valid; no apps pinned",
                pins_path().display()
            );
            Vec::new()
        }),
        // First run: pin this machine's browser, file manager and terminal.
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            let pins = apps::default_pins();
            save_pins(&pins);
            pins
        }
        Err(e) => {
            eprintln!("lishkara-shell: cannot read {}: {e}", pins_path().display());
            Vec::new()
        }
    }
}

fn parse_pins(text: &str) -> Option<Vec<String>> {
    let v: serde_json::Value = serde_json::from_str(text).ok()?;
    v["pinned"]
        .as_array()?
        .iter()
        .map(|s| s.as_str().map(String::from))
        .collect()
}

fn save_pins(pins: &[String]) {
    let path = pins_path();
    let text =
        serde_json::to_string_pretty(&serde_json::json!({ "pinned": pins })).expect("serializable");
    let result = std::fs::create_dir_all(path.parent().expect("has parent"))
        .and_then(|()| std::fs::write(&path, text + "\n"));
    if let Err(e) = result {
        eprintln!("lishkara-shell: cannot save {}: {e}", path.display());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn win(address: &str, focus_order: i64, minimized: bool) -> Window {
        Window {
            address: address.into(),
            class: "app".into(),
            title: address.into(),
            workspace_id: if minimized { -99 } else { 1 },
            workspace_name: if minimized {
                hyprland::MINIMIZED.into()
            } else {
                "1".into()
            },
            focused: focus_order == 0 && !minimized,
            focus_order,
        }
    }

    #[test]
    fn click_starts_focuses_minimizes_and_cycles() {
        assert_eq!(on_click(&[]), Click::Start);
        // Not focused: the most recently used window.
        let ws = [win("a", 5, false), win("b", 2, false)];
        assert_eq!(on_click(&ws), Click::Focus("b".into()));
        // Its only window is focused: minimize.
        assert_eq!(on_click(&[win("a", 0, false)]), Click::Minimize("a".into()));
        // Focused with several windows: next one, wrapping around.
        let ws = [win("a", 1, false), win("b", 0, false)];
        assert_eq!(on_click(&ws), Click::Focus("a".into()));
        // A minimized window doesn't count as "several".
        let ws = [win("a", 0, false), win("b", 3, true)];
        assert_eq!(on_click(&ws), Click::Minimize("a".into()));
    }

    #[test]
    fn click_restores_all_minimized_most_recent_last() {
        let ws = [win("old", 7, true), win("new", 2, true)];
        assert_eq!(
            on_click(&ws),
            Click::Restore(vec!["old".into(), "new".into()])
        );
    }

    #[test]
    fn pins_file_format() {
        let text = r#"{ "pinned": ["firefox.desktop", "foot.desktop"] }"#;
        assert_eq!(
            parse_pins(text),
            Some(vec!["firefox.desktop".into(), "foot.desktop".into()])
        );
        assert_eq!(parse_pins(r#"{ "pinned": [1] }"#), None);
        assert_eq!(parse_pins("not json"), None);
    }
}
