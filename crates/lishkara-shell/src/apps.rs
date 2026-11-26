// SPDX-License-Identifier: GPL-3.0-or-later
//! Installed apps (`.desktop` files) and which app a window belongs to.

use std::cell::RefCell;
use std::collections::HashMap;

use gio_unix::DesktopAppInfo;
use gtk::gio;
use gtk::prelude::*;

thread_local! {
    static BY_CLASS: RefCell<HashMap<String, Option<DesktopAppInfo>>> = RefCell::default();
    static BY_ID: RefCell<HashMap<String, Option<DesktopAppInfo>>> = RefCell::default();
}

/// An app by desktop id (`firefox.desktop`). Cached for the session.
pub fn by_id(id: &str) -> Option<DesktopAppInfo> {
    BY_ID.with(|cache| {
        cache
            .borrow_mut()
            .entry(id.to_string())
            .or_insert_with(|| DesktopAppInfo::new(id))
            .clone()
    })
}

/// The app a window belongs to, from its window class (Wayland app id).
pub fn for_class(class: &str) -> Option<DesktopAppInfo> {
    if class.is_empty() {
        return None;
    }
    BY_CLASS.with(|cache| {
        if let Some(app) = cache.borrow().get(class) {
            return app.clone();
        }
        let app = lookup(class);
        cache.borrow_mut().insert(class.to_string(), app.clone());
        app
    })
}

fn lookup(class: &str) -> Option<DesktopAppInfo> {
    // 1. A desktop file named after the class (org.gnome.Nautilus, foot, …).
    for id in [
        format!("{class}.desktop"),
        format!("{}.desktop", class.to_lowercase()),
    ] {
        if let Some(app) = by_id(&id) {
            return Some(app);
        }
    }
    // 2. A desktop file that declares this class (StartupWMClass).
    gio::AppInfo::all()
        .into_iter()
        .filter_map(|a| a.downcast::<DesktopAppInfo>().ok())
        .find(|a| {
            a.startup_wm_class()
                .is_some_and(|c| c.eq_ignore_ascii_case(class))
        })
}

/// An icon for a window class: its app's icon, else an icon named like the
/// class, else a generic one.
pub fn icon_for_class(class: &str) -> gio::Icon {
    if let Some(icon) = for_class(class).and_then(|a| a.icon()) {
        return icon;
    }
    let name = class.to_lowercase();
    let themed = gtk::gdk::Display::default()
        .is_some_and(|d| gtk::IconTheme::for_display(&d).has_icon(&name));
    let name = if themed {
        name.as_str()
    } else {
        "application-x-executable"
    };
    gio::ThemedIcon::new(name).upcast()
}

fn launch_context() -> Option<gtk::gdk::AppLaunchContext> {
    gtk::gdk::Display::default().map(|d| d.app_launch_context())
}

/// Start an app. Returns false (and logs) on failure.
pub fn launch(app: &DesktopAppInfo) -> bool {
    match app.launch(&[], launch_context().as_ref()) {
        Ok(()) => true,
        Err(e) => {
            eprintln!("lishkara-shell: cannot start {:?}: {e}", app.id());
            false
        }
    }
}

/// Run one of an app's extra actions ("New Private Window", …).
pub fn launch_action(app: &DesktopAppInfo, action: &str) {
    app.launch_action(action, launch_context().as_ref());
}

/// Apps to pin on first run: this machine's default browser, file manager
/// and a terminal, then the default text editor. Only installed ones.
pub fn default_pins() -> Vec<String> {
    let mut ids: Vec<String> = Vec::new();
    let mut add = |app: Option<gio::AppInfo>| {
        if let Some(id) = app.and_then(|a| a.id()).map(|i| i.to_string())
            && !ids.contains(&id)
        {
            ids.push(id);
        }
    };
    add(gio::AppInfo::default_for_uri_scheme("https"));
    add(gio::AppInfo::default_for_type("inode/directory", false));
    let terminal = [
        "org.gnome.Ptyxis.desktop",
        "org.gnome.Console.desktop",
        "com.mitchellh.ghostty.desktop",
        "Alacritty.desktop",
        "kitty.desktop",
        "foot.desktop",
        "org.gnome.Terminal.desktop",
        "org.kde.konsole.desktop",
    ]
    .into_iter()
    .find_map(by_id);
    add(terminal.map(|t| t.upcast()));
    add(gio::AppInfo::default_for_type("text/plain", false));
    ids
}
