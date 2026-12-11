// SPDX-License-Identifier: GPL-3.0-or-later
//! AI agents in the COSMIC panel: start the default agent in the work
//! folder, choose which one that is, and see how much of each plan's limits
//! is used. Built from COSMIC's own applet parts, so it looks like the
//! panel's other menus.

use cosmic::app::{Core, Task};
use cosmic::applet::{menu_button, padded_control};
use cosmic::iced::platform_specific::shell::wayland::commands::popup::{destroy_popup, get_popup};
use cosmic::iced::{Alignment, Length, window};
use cosmic::widget::{self, column, divider, icon, row, space, text, toggler};
use cosmic::{Element, surface};
use lishkara_agents::usage::{self, Usage};
use lishkara_agents::{AGENTS, Agent};

const ICON: &str = "lishkara-agents-symbolic";

fn main() -> cosmic::iced::Result {
    cosmic::applet::run::<Applet>(())
}

struct Applet {
    core: Core,
    popup: Option<window::Id>,
    /// Installed agents, in catalog order.
    installed: Vec<&'static Agent>,
    /// The one Start opens.
    default: Option<&'static str>,
    usage: Vec<Usage>,
    checking: bool,
    crash_help: bool,
    /// Whether the agents that aren't downloaded yet are listed.
    show_more: bool,
}

#[derive(Clone, Debug)]
enum Msg {
    TogglePopup,
    CloseRequested(window::Id),
    /// Start this agent (or the default one).
    Start(Option<&'static str>),
    SetDefault(&'static str),
    /// Run this agent's installer in a terminal.
    Install(&'static str),
    ToggleMore,
    CrashHelp(bool),
    Usage(Vec<Usage>),
    Surface(surface::Action<Msg>),
}

impl Applet {
    fn refresh_agents(&mut self) {
        self.installed = AGENTS.iter().filter(|a| a.installed()).collect();
        self.default = lishkara_agents::default_agent().map(|a| a.id);
        self.crash_help = lishkara_config::Config::load()
            .map(|c| c.agents.crash_help)
            .unwrap_or(true);
    }

    fn check_usage(&mut self) -> Task<Msg> {
        if self.checking || !self.installed.iter().any(|a| a.has_usage && a.ready()) {
            return Task::none();
        }
        self.checking = true;
        cosmic::task::future(async {
            let usage = tokio::task::spawn_blocking(|| usage::all(false))
                .await
                .unwrap_or_default();
            Msg::Usage(usage)
        })
    }

    fn name_of(&self, id: &str) -> &'static str {
        lishkara_agents::catalog::find(id).map_or("", |a| a.name)
    }

    fn popup_view(&self) -> Element<'_, Msg> {
        let mut content: Vec<Element<'_, Msg>> = Vec::new();
        let separator = || -> Element<'_, Msg> {
            padded_control(divider::horizontal::default())
                .padding([4, 12])
                .into()
        };

        if self.installed.is_empty() {
            content.push(
                padded_control(
                    column![
                        text::heading("No AI agents installed"),
                        text::caption(
                            "Install one below, or any other (Codex, Gemini CLI, DeepSeek, …) \
                             your own way, and it shows up here."
                        ),
                    ]
                    .spacing(4),
                )
                .into(),
            );
        } else {
            // Start the default agent.
            let name = self.default.map_or("", |id| self.name_of(id));
            content.push(
                menu_button(
                    row![
                        icon::from_name("utilities-terminal-symbolic").size(16),
                        text::body(format!("Start {name}")),
                        space::horizontal(),
                        text::caption("Super+Shift+A"),
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center),
                )
                .on_press(Msg::Start(None))
                .into(),
            );
            content.push(
                padded_control(text::caption(format!(
                    "Opens in {}",
                    lishkara_agents::launch::workdir().display()
                )))
                .padding([0, 24, 4, 48])
                .into(),
            );
            content.push(separator());

            // Choose the default; each row can also start its agent. Agents
            // that aren't downloaded yet wait behind "More agents".
            content.push(padded_control(text::heading("Default agent")).into());
            let (ready, later): (Vec<&'static Agent>, Vec<&'static Agent>) = self
                .installed
                .iter()
                .partition(|a| a.ready() || self.default == Some(a.id));
            for agent in ready {
                content.push(self.agent_row(agent));
            }
            if !later.is_empty() {
                content.push(
                    menu_button(
                        row![
                            icon::from_name(if self.show_more {
                                "go-down-symbolic"
                            } else {
                                "go-next-symbolic"
                            })
                            .size(16),
                            text::body("More agents"),
                            space::horizontal(),
                            text::caption(later.len().to_string()),
                        ]
                        .spacing(8)
                        .align_y(Alignment::Center),
                    )
                    .on_press(Msg::ToggleMore)
                    .into(),
                );
                if self.show_more {
                    content.push(
                        padded_control(text::caption("Downloaded the first time you start one"))
                            .padding([0, 24, 4, 48])
                            .into(),
                    );
                    for agent in later {
                        content.push(self.agent_row(agent));
                    }
                }
            }
        }

        // Agents Lishkara can install, with their makers' installers.
        let installable: Vec<&'static Agent> = AGENTS
            .iter()
            .filter(|a| a.installer().is_some() && !a.installed())
            .collect();
        if !installable.is_empty() {
            content.push(separator());
            content.push(padded_control(text::heading("Install")).into());
            for agent in installable {
                content.push(
                    menu_button(
                        row![
                            icon::from_name("folder-download-symbolic").size(16),
                            text::body(format!("Install {}", agent.name)),
                        ]
                        .spacing(8)
                        .align_y(Alignment::Center),
                    )
                    .on_press(Msg::Install(agent.id))
                    .into(),
                );
            }
            content.push(
                padded_control(text::caption(
                    "Opens a terminal with its official installer. You sign in with \
                     your own account the first time you start it.",
                ))
                .padding([0, 24, 4, 48])
                .into(),
            );
        }

        // Plan limits.
        if self.installed.iter().any(|a| a.has_usage && a.ready()) {
            content.push(separator());
            content.push(padded_control(text::heading("Usage")).into());
            if self.usage.is_empty() {
                content.push(
                    padded_control(text::caption(if self.checking {
                        "Checking…"
                    } else {
                        "No limits to show"
                    }))
                    .into(),
                );
            }
            for u in &self.usage {
                content.push(self.usage_view(u));
            }
        }

        content.push(separator());
        content.push(
            padded_control(
                toggler(self.crash_help)
                    .label(String::from("Offer help when a program crashes"))
                    .on_toggle(Msg::CrashHelp)
                    .width(Length::Fill),
            )
            .into(),
        );

        self.core
            .applet
            .popup_container(column(content).padding([8, 0]))
            .into()
    }

    fn agent_row(&self, agent: &'static Agent) -> Element<'_, Msg> {
        let mark: Element<'_, Msg> = if self.default == Some(agent.id) {
            icon::from_name("object-select-symbolic").size(16).into()
        } else {
            space::horizontal().width(Length::Fixed(16.0)).into()
        };
        let start = widget::button::icon(icon::from_name("utilities-terminal-symbolic"))
            .extra_small()
            .on_press(Msg::Start(Some(agent.id)));
        menu_button(
            row![
                mark,
                text::body(agent.name),
                space::horizontal(),
                widget::tooltip(
                    start,
                    text::caption(format!("Start {}", agent.name)),
                    widget::tooltip::Position::Left,
                ),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        )
        .on_press(Msg::SetDefault(agent.id))
        .into()
    }

    fn usage_view<'a>(&'a self, u: &'a Usage) -> Element<'a, Msg> {
        let mut title = self.name_of(&u.agent).to_string();
        if !u.plan.is_empty() {
            title += &format!(" · {}", u.plan);
        }
        let mut col = column![text::body(title)].spacing(6);
        for l in &u.limits {
            let reset = usage::until(l.resets_at);
            let detail = if reset.is_empty() {
                format!("{:.0}%", l.used * 100.0)
            } else {
                format!("{:.0}% · resets {reset}", l.used * 100.0)
            };
            col = col.push(
                column![
                    row![
                        text::caption(l.label.as_str()),
                        space::horizontal(),
                        text::caption(detail),
                    ],
                    widget::progress_bar::determinate_linear(l.used as f32)
                        .girth(4)
                        .width(Length::Fill),
                ]
                .spacing(4),
            );
        }
        if !u.note.is_empty() {
            col = col.push(text::caption(u.note.as_str()));
        }
        padded_control(col).padding([4, 24]).into()
    }
}

impl cosmic::Application for Applet {
    type Executor = cosmic::executor::Default;
    type Flags = ();
    type Message = Msg;
    const APP_ID: &'static str = "io.github.abdulroufsidhu.Lishkara.AgentsApplet";

    fn core(&self) -> &Core {
        &self.core
    }

    fn core_mut(&mut self) -> &mut Core {
        &mut self.core
    }

    fn init(core: Core, _: ()) -> (Self, Task<Msg>) {
        let mut applet = Applet {
            core,
            popup: None,
            installed: Vec::new(),
            default: None,
            usage: Vec::new(),
            checking: false,
            crash_help: true,
            show_more: false,
        };
        applet.refresh_agents();
        (applet, Task::none())
    }

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::TogglePopup => {
                if let Some(p) = self.popup.take() {
                    return destroy_popup(p);
                }
                // An agent installed since last time shows up now.
                self.refresh_agents();
                let new_id = window::Id::unique();
                self.popup = Some(new_id);
                let settings = self.core.applet.get_popup_settings(
                    self.core.main_window_id().unwrap(),
                    new_id,
                    None,
                    None,
                    None,
                );
                return Task::batch([get_popup(settings), self.check_usage()]);
            }
            Msg::CloseRequested(id) => {
                if self.popup == Some(id) {
                    self.popup = None;
                }
            }
            Msg::Start(id) => {
                let agent = match id {
                    Some(id) => lishkara_agents::catalog::find(id),
                    None => lishkara_agents::default_agent(),
                };
                if let Some(agent) = agent
                    && let Err(e) = lishkara_agents::launch::start(agent, None)
                {
                    lishkara_agents::launch::notify(
                        &format!("Couldn't start {}", agent.name),
                        &e.to_string(),
                    );
                }
                if let Some(p) = self.popup.take() {
                    return destroy_popup(p);
                }
            }
            Msg::SetDefault(id) => {
                if let Some(agent) = lishkara_agents::catalog::find(id)
                    && lishkara_agents::set_default(agent).is_ok()
                {
                    self.default = Some(agent.id);
                }
            }
            Msg::Install(id) => {
                if let Some(agent) = lishkara_agents::catalog::find(id)
                    && let Err(e) = lishkara_agents::launch::install(agent)
                {
                    lishkara_agents::launch::notify(
                        &format!("Couldn't install {}", agent.name),
                        &e.to_string(),
                    );
                }
                if let Some(p) = self.popup.take() {
                    return destroy_popup(p);
                }
            }
            Msg::ToggleMore => self.show_more = !self.show_more,
            Msg::CrashHelp(on) => {
                if lishkara_config::Config::set(&[("agents", "crash_help", on.into())]).is_ok() {
                    self.crash_help = on;
                }
            }
            Msg::Usage(usage) => {
                self.checking = false;
                self.usage = usage;
            }
            Msg::Surface(a) => {
                return cosmic::task::message(cosmic::Action::Surface(a));
            }
        }
        Task::none()
    }

    fn view(&self) -> Element<'_, Msg> {
        let button = self
            .core
            .applet
            .icon_button(ICON)
            .on_press_down(Msg::TogglePopup);
        self.core
            .applet
            .applet_tooltip::<Msg>(
                button,
                "AI agents",
                self.popup.is_some(),
                Msg::Surface,
                None,
            )
            .into()
    }

    fn view_window(&self, id: window::Id) -> Element<'_, Msg> {
        if self.popup == Some(id) {
            self.popup_view()
        } else {
            text("").into()
        }
    }

    fn on_close_requested(&self, id: window::Id) -> Option<Msg> {
        Some(Msg::CloseRequested(id))
    }

    fn style(&self) -> Option<cosmic::iced::theme::Style> {
        Some(cosmic::applet::style())
    }
}
