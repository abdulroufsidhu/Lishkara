// SPDX-License-Identifier: GPL-3.0-or-later
//! Running windows (Hyprland), with minimize.
//!
//! One button per window. Click: focus it; click the focused window:
//! minimize it; click a minimized one: bring it back. Middle-click closes,
//! right-click opens a small menu. Hyprland has no minimize of its own, so
//! minimized windows live on a hidden special workspace (see hyprland.rs).
//! Updates come from Hyprland events; nothing polls.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{gio, glib};

use crate::hyprland::{self, Window};

pub fn build() -> Option<gtk::Widget> {
    if !hyprland::available() {
        return None;
    }
    let row = gtk::Box::builder()
        .orientation(gtk::Orientation::Horizontal)
        .spacing(2)
        .css_classes(["module", "taskbar"])
        .build();
    let shown: Rc<RefCell<Vec<Window>>> = Rc::default();
    refresh(&row, &shown);

    let rx = hyprland::subscribe();
    let weak = row.downgrade();
    glib::spawn_future_local(async move {
        while let Ok(event) = rx.recv().await {
            let relevant = matches!(
                event.as_str(),
                "openwindow"
                    | "closewindow"
                    | "movewindow"
                    | "movewindowv2"
                    | "activewindowv2"
                    | "windowtitlev2"
                    | "changefloatingmode"
                    | "urgent"
            );
            if !relevant {
                continue;
            }
            while rx.try_recv().is_ok() {}
            let Some(row) = weak.upgrade() else { break };
            refresh(&row, &shown);
        }
    });
    Some(row.upcast())
}

fn refresh(row: &gtk::Box, shown: &Rc<RefCell<Vec<Window>>>) {
    let Some(windows) = hyprland::windows() else {
        return;
    };
    if *shown.borrow() == windows {
        return; // nothing visible changed (e.g. a title we don't show)
    }
    while let Some(child) = row.first_child() {
        row.remove(&child);
    }
    for w in &windows {
        row.append(&button(w));
    }
    *shown.borrow_mut() = windows;
}

fn button(w: &Window) -> gtk::Button {
    let content = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    let icon = gtk::Image::from_gicon(&icon_for(&w.class));
    icon.set_pixel_size(16);
    content.append(&icon);
    let label = gtk::Label::builder()
        .label(short_title(w))
        .max_width_chars(16)
        .ellipsize(gtk::pango::EllipsizeMode::End)
        .build();
    content.append(&label);

    let button = gtk::Button::builder()
        .child(&content)
        .css_classes(["task"])
        .focusable(false)
        .tooltip_text(format!(
            "{}{}",
            w.title,
            if w.minimized() { "  (minimized)" } else { "" }
        ))
        .build();
    if w.focused && !w.minimized() {
        button.add_css_class("active");
    }
    if w.minimized() {
        button.add_css_class("minimized");
    }

    let (addr, minimized, focused) = (w.address.clone(), w.minimized(), w.focused);
    button.connect_clicked(move |_| {
        if minimized {
            hyprland::restore(&addr);
        } else if focused {
            hyprland::minimize(&addr);
        } else {
            hyprland::focus_window(&addr);
        }
    });

    let other_clicks = gtk::GestureClick::builder().button(0).build();
    let addr = w.address.clone();
    let weak = button.downgrade();
    other_clicks.connect_pressed(move |g, _, _, _| match g.current_button() {
        2 => hyprland::close(&addr),
        3 => {
            if let Some(b) = weak.upgrade() {
                menu(&b, &addr, minimized);
            }
        }
        _ => {}
    });
    button.add_controller(other_clicks);
    button
}

/// Right-click menu: Minimize/Restore, Close.
fn menu(button: &gtk::Button, addr: &str, minimized: bool) {
    let list = gtk::Box::new(gtk::Orientation::Vertical, 2);
    let popover = gtk::Popover::builder()
        .child(&list)
        .has_arrow(false)
        .build();
    popover.add_css_class("noor-menu");
    popover.set_parent(button);
    let item = |label: &str, action: Box<dyn Fn()>| {
        let b = gtk::Button::builder()
            .label(label)
            .css_classes(["flat"])
            .build();
        if let Some(l) = b.child().and_downcast::<gtk::Label>() {
            l.set_xalign(0.0);
        }
        let p = popover.clone();
        b.connect_clicked(move |_| {
            p.popdown();
            action();
        });
        list.append(&b);
    };
    let a = addr.to_string();
    if minimized {
        item("Restore", Box::new(move || hyprland::restore(&a)));
    } else {
        item("Minimize", Box::new(move || hyprland::minimize(&a)));
    }
    let a = addr.to_string();
    item("Close", Box::new(move || hyprland::close(&a)));
    // The popover is a child of the button; detach it once closed so the
    // button can be freed cleanly when the taskbar is rebuilt.
    popover.connect_closed(|p| {
        let p = p.clone();
        glib::idle_add_local_once(move || p.unparent());
    });
    popover.popup();
}

/// "Document.txt — Text Editor" → "Document.txt". Terminals put the
/// directory in the title; the first part is still the most specific.
fn short_title(w: &Window) -> String {
    let t = w.title.trim();
    let main = t
        .split(" — ")
        .next()
        .and_then(|s| s.split(" - ").next())
        .unwrap_or(t)
        .trim();
    match (main.is_empty(), w.class.is_empty()) {
        (false, _) => main.to_string(),
        (true, false) => w.class.clone(),
        (true, true) => "Window".into(),
    }
}

thread_local! {
    static ICONS: RefCell<HashMap<String, gio::Icon>> = RefCell::default();
}

/// The app icon for a window class, via the app's `.desktop` file.
pub fn icon_for(class: &str) -> gio::Icon {
    ICONS.with(|cache| {
        if let Some(icon) = cache.borrow().get(class) {
            return icon.clone();
        }
        let icon = lookup_icon(class)
            .unwrap_or_else(|| gio::ThemedIcon::new("application-x-executable").upcast());
        cache.borrow_mut().insert(class.to_string(), icon.clone());
        icon
    })
}

fn lookup_icon(class: &str) -> Option<gio::Icon> {
    if class.is_empty() {
        return None;
    }
    // 1. A desktop file named after the class (org.gnome.Nautilus, foot, …).
    for id in [
        format!("{class}.desktop"),
        format!("{}.desktop", class.to_lowercase()),
    ] {
        if let Some(app) = gio_unix::DesktopAppInfo::new(&id)
            && let Some(icon) = app.icon()
        {
            return Some(icon);
        }
    }
    // 2. A desktop file that declares this class (StartupWMClass).
    for app in gio::AppInfo::all() {
        let Ok(app) = app.downcast::<gio_unix::DesktopAppInfo>() else {
            continue;
        };
        let matches = app
            .startup_wm_class()
            .is_some_and(|c| c.eq_ignore_ascii_case(class));
        if matches && let Some(icon) = app.icon() {
            return Some(icon);
        }
    }
    // 3. An icon named like the class.
    let name = class.to_lowercase();
    let theme = gtk::IconTheme::for_display(&gtk::gdk::Display::default()?);
    theme
        .has_icon(&name)
        .then(|| gio::ThemedIcon::new(&name).upcast())
}
