// SPDX-License-Identifier: GPL-3.0-or-later
//! Lishkara AI Settings in a window of its own: the page the clipboard
//! history shows from ⚙, for the app launcher and for apps such as Lishkara
//! Viewer to open.

use cosmic::app::{Core, Settings, Task};
use cosmic::iced::{self, Length, Size, Subscription};
use cosmic::{ApplicationExt, Element, theme, widget};
use lishkara_settings::{AiSettings, Msg};

fn main() -> cosmic::iced::Result {
    let settings = Settings::default()
        .size(Size::new(720.0, 760.0))
        .size_limits(iced::Limits::NONE.min_width(420.0).min_height(360.0));
    cosmic::app::run::<App>(settings, ())
}

struct App {
    core: Core,
    page: AiSettings,
}

impl cosmic::Application for App {
    type Executor = cosmic::executor::Default;
    type Flags = ();
    type Message = Msg;
    const APP_ID: &'static str = "io.github.abdulroufsidhu.Lishkara.Settings";

    fn core(&self) -> &Core {
        &self.core
    }

    fn core_mut(&mut self) -> &mut Core {
        &mut self.core
    }

    fn init(core: Core, _: ()) -> (Self, Task<Msg>) {
        let mut app = App {
            core,
            page: AiSettings::new(),
        };
        let title = "Lishkara AI Settings".to_string();
        app.set_header_title(title.clone());
        let task = match app.core.main_window_id() {
            Some(id) => app.set_window_title(title, id),
            None => Task::none(),
        };
        (app, task)
    }

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        self.page.update(msg).map(cosmic::Action::App)
    }

    fn subscription(&self) -> Subscription<Msg> {
        // Key presses, for recording a shortcut (ignored otherwise).
        iced::event::listen_with(|event, _status, _id| match event {
            iced::Event::Keyboard(iced::keyboard::Event::KeyPressed { key, modifiers, .. }) => {
                Some(Msg::Pressed(key, modifiers))
            }
            _ => None,
        })
    }

    fn view(&self) -> Element<'_, Msg> {
        let space = theme::spacing();
        widget::scrollable(
            widget::container(self.page.view())
                .max_width(800)
                .padding([space.space_m, space.space_l]),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
    }
}
