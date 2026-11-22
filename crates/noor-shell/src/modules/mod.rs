// SPDX-License-Identifier: GPL-3.0-or-later
//! Bar modules. Each returns a widget, or None when it can't run here
//! (e.g. workspaces outside Hyprland, battery on a desktop PC).

pub mod battery;
pub mod clock;
pub mod intelligence;
pub mod workspaces;

pub fn build(name: &str, config: &noor_config::Config) -> Option<gtk::Widget> {
    match name {
        "workspaces" => workspaces::build(),
        "clock" => Some(clock::build(&config.shell.clock_format)),
        "battery" => battery::build(),
        "intelligence" => intelligence::build(config),
        other => {
            eprintln!("noor-shell: unknown module '{other}' in [shell] modules");
            None
        }
    }
}
