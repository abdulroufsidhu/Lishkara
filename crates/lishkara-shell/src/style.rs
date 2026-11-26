// SPDX-License-Identifier: GPL-3.0-or-later
//! CSS loading: built-in stylesheet, optional no-animations sheet, and the
//! user's ~/.config/lishkara/style.css with live reload.

use gtk::gio;
use gtk::prelude::*;

const BUILTIN_CSS: &str = include_str!("../../../data/css/lishkara.css");
const NO_ANIMATIONS_CSS: &str = include_str!("../../../data/css/no-animations.css");

pub fn install(display: &gtk::gdk::Display, animations: bool) -> Option<gio::FileMonitor> {
    let add = |css: &str, priority: u32| {
        let provider = gtk::CssProvider::new();
        provider.load_from_string(css);
        gtk::style_context_add_provider_for_display(display, &provider, priority);
        provider
    };
    add(BUILTIN_CSS, gtk::STYLE_PROVIDER_PRIORITY_APPLICATION);
    if !animations {
        add(
            NO_ANIMATIONS_CSS,
            gtk::STYLE_PROVIDER_PRIORITY_APPLICATION + 1,
        );
    }

    // User overrides win over everything above.
    let user = gtk::CssProvider::new();
    user.connect_parsing_error(|_, section, error| {
        eprintln!(
            "lishkara-shell: style.css:{}: {error}",
            section.start_location().lines() + 1
        );
    });
    gtk::style_context_add_provider_for_display(display, &user, gtk::STYLE_PROVIDER_PRIORITY_USER);
    let path = lishkara_config::paths::user_css();
    let load = {
        let user = user.clone();
        let path = path.clone();
        move || match std::fs::read_to_string(&path) {
            Ok(css) => user.load_from_string(&css),
            Err(_) => user.load_from_string(""),
        }
    };
    load();

    // Watch the file so edits apply instantly. Returned so the caller keeps it alive.
    let monitor = gio::File::for_path(&path)
        .monitor_file(gio::FileMonitorFlags::WATCH_MOVES, gio::Cancellable::NONE)
        .ok()?;
    monitor.connect_changed(move |_, _, _, event| {
        use gio::FileMonitorEvent as E;
        if matches!(
            event,
            E::ChangesDoneHint | E::Created | E::Deleted | E::Renamed | E::MovedIn
        ) {
            load();
        }
    });
    Some(monitor)
}
