// SPDX-License-Identifier: GPL-3.0-or-later
//! Bar modules. Each returns a widget, or None when it can't run here
//! (e.g. workspaces outside Hyprland, battery on a desktop PC).

pub mod battery;
pub mod clock;
pub mod intelligence;
pub mod launcher;
pub mod network;
pub mod taskbar;
pub mod volume;
pub mod workspaces;

/// `monitor`: the connector name ("eDP-1") of the bar's monitor, if known.
pub fn build(
    name: &str,
    config: &lishkara_config::Config,
    monitor: Option<&str>,
) -> Option<gtk::Widget> {
    match name {
        "launcher" => Some(launcher::build()),
        "workspaces" => workspaces::build(monitor),
        "network" => network::build(),
        "volume" => volume::build(),
        "taskbar" => taskbar::build(),
        "clock" => Some(clock::build(&config.shell.clock_format)),
        "battery" => battery::build(),
        "intelligence" => intelligence::build(config),
        other => {
            eprintln!("lishkara-shell: unknown module '{other}' in [shell] modules");
            None
        }
    }
}

/// Which bar section a module goes in.
pub fn section(name: &str) -> Section {
    match name {
        "launcher" | "workspaces" | "taskbar" => Section::Left,
        "clock" => Section::Center,
        _ => Section::Right,
    }
}

pub enum Section {
    Left,
    Center,
    Right,
}

/// Run a Lishkara program, preferring the binary next to this one (dev builds).
pub fn spawn(program: &str, args: &[&str]) {
    let sibling = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.join(program)))
        .filter(|p| p.exists());
    let program = sibling.map_or_else(|| program.into(), |p| p.into_os_string());
    match std::process::Command::new(&program).args(args).spawn() {
        // Reap the child when it exits so it doesn't linger as a zombie.
        Ok(mut child) => {
            std::thread::spawn(move || child.wait());
        }
        Err(e) => eprintln!("lishkara-shell: cannot run {program:?}: {e}"),
    }
}
