// SPDX-License-Identifier: GPL-3.0-or-later
//! noor-shell: the Noor desktop bar and dock (GTK4 + libadwaita + gtk4-layer-shell).
//! See docs/shell.md.

mod apps;
mod dock;
mod hyprland;
mod modules;
mod style;

use adw::prelude::*;
use clap::Parser;
use gtk::glib;
use gtk4_layer_shell::{Edge, Layer, LayerShell};
use noor_config::{Config, Position};

const APP_ID: &str = "io.github.abdulroufsidhu.Noor.Shell";

#[derive(Parser, Debug)]
#[command(name = "noor-shell", version, about = "Noor desktop bar")]
struct Args {
    /// Screen edge for the bar (overrides [shell] position).
    #[arg(long, value_parser = ["top", "bottom"])]
    position: Option<String>,
}

fn main() -> glib::ExitCode {
    let args = Args::parse();
    let mut config = Config::load().unwrap_or_else(|e| {
        eprintln!("noor-shell: {e:#}; using defaults");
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
    app.connect_activate(move |app| {
        build_bar(app, &config);
        if config.dock.enabled {
            dock::build(app, &config);
        }
    });
    // clap already parsed our arguments; don't let GTK parse them again.
    app.run_with_args::<&str>(&[])
}

fn build_bar(app: &adw::Application, config: &Config) {
    let window = gtk::ApplicationWindow::builder()
        .application(app)
        .title("Noor bar")
        .css_classes(["noor-bar"])
        .default_height(config.shell.height)
        .build();

    window.init_layer_shell();
    window.set_namespace(Some("noor-bar"));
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

    let monitor = style::install(
        &gtk::prelude::WidgetExt::display(&window),
        config.shell.animations,
    );
    // Keep the CSS file monitor alive as long as the window.
    // SAFETY: the key is only ever read back as the same type.
    unsafe { window.set_data("noor-css-monitor", monitor) };

    // Three sections: apps, workspaces and windows left; clock centered;
    // status right.
    let (mut left, mut center, mut right) = (Vec::new(), Vec::new(), Vec::new());
    for name in &config.shell.modules {
        let Some(widget) = modules::build(name, config) else {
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
}
