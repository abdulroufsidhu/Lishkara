// SPDX-License-Identifier: GPL-3.0-or-later
//! lishkara-shell: the Lishkara desktop bar and dock (GTK4 + libadwaita + gtk4-layer-shell).
//! See docs/shell.md.

mod apps;
mod dock;
mod hyprland;
mod modules;
mod style;

use std::cell::RefCell;
use std::rc::Rc;

use adw::prelude::*;
use clap::Parser;
use gtk::glib;
use gtk4_layer_shell::{Edge, Layer, LayerShell};
use lishkara_config::{Config, Position};

const APP_ID: &str = "io.github.abdulroufsidhu.Lishkara.Shell";

#[derive(Parser, Debug)]
#[command(name = "lishkara-shell", version, about = "Lishkara desktop bar")]
struct Args {
    /// Screen edge for the bar (overrides [shell] position).
    #[arg(long, value_parser = ["top", "bottom"])]
    position: Option<String>,
}

fn main() -> glib::ExitCode {
    let args = Args::parse();
    let mut config = Config::load().unwrap_or_else(|e| {
        eprintln!("lishkara-shell: {e:#}; using defaults");
        Config::default()
    });
    match args.position.as_deref() {
        Some("top") => config.shell.position = Position::Top,
        Some("bottom") => config.shell.position = Position::Bottom,
        _ => {}
    }

    let app = adw::Application::builder()
        .application_id(APP_ID)
        // Allow a dev build to run next to an installed one.
        .flags(gtk::gio::ApplicationFlags::NON_UNIQUE)
        .build();
    app.connect_activate(move |app| activate(app, &config));
    // clap already parsed our arguments; don't let GTK parse them again.
    app.run_with_args::<&str>(&[])
}

type PerMonitor = Vec<(gtk::gdk::Monitor, Vec<gtk::ApplicationWindow>)>;

struct Shell {
    app: adw::Application,
    config: Config,
    windows: RefCell<PerMonitor>,
    /// Monitors whose name we're waiting for. GTK learns a new monitor's
    /// connector name ("HDMI-A-1") a moment after the monitor appears, and
    /// the workspace buttons need it to show that monitor's workspaces.
    waiting: RefCell<Vec<gtk::gdk::Monitor>>,
}

/// One bar (and dock) per monitor, following monitors as they come and go.
fn activate(app: &adw::Application, config: &Config) {
    let Some(display) = gtk::gdk::Display::default() else {
        eprintln!("lishkara-shell: no display");
        return;
    };
    // Stylesheets are per display: install once, for every window.
    let css_monitor = style::install(&display, config.shell.animations);
    // Keep running with zero monitors (e.g. while the only screen is replugged).
    let hold = app.hold();

    let shell = Rc::new(Shell {
        app: app.clone(),
        config: config.clone(),
        windows: RefCell::default(),
        waiting: RefCell::default(),
    });
    let monitors = display.monitors();
    sync(&shell, &monitors);
    monitors.connect_items_changed(move |list, _, _, _| {
        // Keep these alive as long as the handler.
        let _ = (&css_monitor, &hold);
        sync(&shell, list);
    });
}

fn sync(shell: &Rc<Shell>, monitors: &gtk::gio::ListModel) {
    let current: Vec<gtk::gdk::Monitor> = (0..monitors.n_items())
        .filter_map(|i| monitors.item(i).and_downcast())
        .collect();
    shell.waiting.borrow_mut().retain(|m| current.contains(m));
    let mut windows = shell.windows.borrow_mut();
    windows.retain(|(monitor, ws)| {
        let keep = current.contains(monitor);
        if !keep {
            ws.iter().for_each(|w| w.close());
        }
        keep
    });
    for monitor in current {
        if windows.iter().any(|(m, _)| *m == monitor) {
            continue;
        }
        if monitor.connector().is_none() {
            let mut waiting = shell.waiting.borrow_mut();
            if !waiting.contains(&monitor) {
                waiting.push(monitor.clone());
                let (shell, list) = (shell.clone(), monitors.clone());
                monitor.connect_connector_notify(move |_| sync(&shell, &list));
            }
            continue;
        }
        let mut ws = vec![build_bar(&shell.app, &shell.config, &monitor)];
        if shell.config.dock.enabled {
            ws.push(dock::build(&shell.app, &shell.config, &monitor));
        }
        windows.push((monitor, ws));
    }
}

fn build_bar(
    app: &adw::Application,
    config: &Config,
    monitor: &gtk::gdk::Monitor,
) -> gtk::ApplicationWindow {
    let window = gtk::ApplicationWindow::builder()
        .application(app)
        .title("Lishkara bar")
        .css_classes(["lishkara-bar"])
        .default_height(config.shell.height)
        .build();

    window.init_layer_shell();
    window.set_monitor(Some(monitor));
    window.set_namespace(Some("lishkara-bar"));
    window.set_layer(Layer::Top);
    let edge = match config.shell.position {
        Position::Top => Edge::Top,
        Position::Bottom => Edge::Bottom,
    };
    for e in [edge, Edge::Left, Edge::Right] {
        window.set_anchor(e, true);
    }
    // Reserve space so windows don't go under the bar.
    window.auto_exclusive_zone_enable();

    // Three sections: apps, workspaces and windows left; clock centered;
    // status right.
    let (mut left, mut center, mut right) = (Vec::new(), Vec::new(), Vec::new());
    for name in &config.shell.modules {
        let connector = monitor.connector();
        let Some(widget) = modules::build(name, config, connector.as_deref()) else {
            continue;
        };
        match modules::section(name) {
            modules::Section::Left => left.push(widget),
            modules::Section::Center => center.push(widget),
            modules::Section::Right => right.push(widget),
        }
    }
    let section = |widgets: Vec<gtk::Widget>| {
        let b = gtk::Box::builder()
            .orientation(gtk::Orientation::Horizontal)
            .spacing(4)
            .css_classes(["section"])
            .valign(gtk::Align::Center)
            .build();
        for w in widgets {
            b.append(&w);
        }
        b
    };
    let bar = gtk::CenterBox::new();
    bar.set_start_widget(Some(&section(left)));
    bar.set_center_widget(Some(&section(center)));
    bar.set_end_widget(Some(&section(right)));
    bar.set_height_request(config.shell.height);
    window.set_child(Some(&bar));
    window.present();
    window
}
