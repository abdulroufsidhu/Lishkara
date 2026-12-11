// SPDX-License-Identifier: GPL-3.0-or-later
//! A clipboard button for the COSMIC panel: click it to open the clipboard
//! history (or close it when it's open), like its shortcut.

use std::process::{Command, Stdio};

use cosmic::app::{Core, Task};
use cosmic::iced::window;
use cosmic::{Element, surface};

fn main() -> cosmic::iced::Result {
    cosmic::applet::run::<Applet>(())
}

struct Applet {
    core: Core,
    /// "Lishkara Clipboard (Super+V)", with the shortcut set in COSMIC.
    tooltip: String,
}

fn tooltip() -> String {
    match lishkara_config::shortcut::get("lishkara-clipboard") {
        Some(s) => format!("Lishkara Clipboard ({})", s.label()),
        None => "Lishkara Clipboard".to_string(),
    }
}

#[derive(Clone, Debug)]
enum Msg {
    Open,
    /// Read the shortcut again; it can be changed in settings at any time.
    Refresh,
    Surface(surface::Action<Msg>),
}

impl cosmic::Application for Applet {
    type Executor = cosmic::executor::Default;
    type Flags = ();
    type Message = Msg;
    const APP_ID: &'static str = "io.github.abdulroufsidhu.Lishkara.ClipboardApplet";

    fn core(&self) -> &Core {
        &self.core
    }

    fn core_mut(&mut self) -> &mut Core {
        &mut self.core
    }

    fn init(core: Core, _: ()) -> (Self, Task<Msg>) {
        (
            Applet {
                core,
                tooltip: tooltip(),
            },
            Task::none(),
        )
    }

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Open => open_history(),
            Msg::Refresh => {
                let t = tooltip();
                if t != self.tooltip {
                    self.tooltip = t;
                }
            }
            Msg::Surface(a) => {
                return cosmic::task::message(cosmic::Action::Surface(a));
            }
        }
        Task::none()
    }

    fn subscription(&self) -> cosmic::iced::Subscription<Msg> {
        cosmic::iced::time::every(std::time::Duration::from_secs(10)).map(|_| Msg::Refresh)
    }

    fn view(&self) -> Element<'_, Msg> {
        let button = self
            .core
            .applet
            .icon_button("edit-paste-symbolic")
            .on_press(Msg::Open);
        self.core
            .applet
            .applet_tooltip::<Msg>(button, self.tooltip.clone(), false, Msg::Surface, None)
            .into()
    }

    fn view_window(&self, _id: window::Id) -> Element<'_, Msg> {
        cosmic::widget::text("").into()
    }

    fn style(&self) -> Option<cosmic::iced::theme::Style> {
        Some(cosmic::applet::style())
    }
}

/// Start `lishkara-clipboard`, preferring the one next to this binary. Starting
/// it while it's open closes it.
fn open_history() {
    let sibling = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.join("lishkara-clipboard")))
        .filter(|p| p.is_file());
    let mut cmd = match sibling {
        Some(path) => Command::new(path),
        None => Command::new("lishkara-clipboard"),
    };
    let _ = cmd
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
}
