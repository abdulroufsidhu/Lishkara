// SPDX-License-Identifier: GPL-3.0-or-later
//! Lishkara Sound Tuning: better, safe sound from whatever is playing it.
//!
//! The first page offers the goals for the output device in use (Max bass,
//! Max quality, Max volume, Max speaker life but not for headphones, and
//! Safest for ears), tuned to that device (`profile`). Advanced changes the
//! tuning by hand, with the live sound drawn behind the controls: on top as
//! the apps play it, below as it leaves for the device.
//!
//! Without a window, it's what does the tuning (`lishkara-sound` and the
//! COSMIC sound menu use it):
//!
//!   lishkara-sound-tuning goal [GOAL]   the device's goal; or tune it for GOAL
//!   lishkara-sound-tuning goals         the goals for this device: id, tab, name
//!   lishkara-sound-tuning device        the device, and what its tuning is based on
//!   lishkara-sound-tuning watch         tune each device as it starts playing
//!                                       (lishkara-sound-watch.service)
//!
//! The sound work is PipeWire's own filter-chain, in a small engine process
//! (`tuning`); this is its face.

mod device;
mod profile;
mod tuning;
mod wave;

use std::time::{Duration, Instant};

use cosmic::app::{Core, Settings, Task};
use cosmic::iced::{self, Alignment, Background, Border, Color, Length, Size, Subscription};
use cosmic::widget::{self, settings, text};
use cosmic::{ApplicationExt, Element, theme};

use device::{Class, Device};
use tuning::Tuning;
use wave::Wave;

fn main() -> std::process::ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let cli = match args.first().map(String::as_str) {
        Some("goal") => Some(cli_goal(args.get(1).map(String::as_str))),
        Some("goals") => Some(
            device::current()
                .map(|d| {
                    for &id in profile::goals(d.class) {
                        println!("{id}\t{}", profile::goal_text(d.class, id).0);
                    }
                })
                .ok_or_else(|| anyhow::anyhow!("no output device")),
        ),
        Some("device") => Some(
            device::current()
                .map(|d| {
                    println!("{}\n{}", d.name(), profile::basis(&d));
                })
                .ok_or_else(|| anyhow::anyhow!("no output device")),
        ),
        Some("watch") => Some(tuning::watch()),
        _ => None,
    };
    match cli {
        Some(Ok(())) => std::process::ExitCode::SUCCESS,
        Some(Err(e)) => {
            eprintln!("lishkara-sound-tuning: {e:#}");
            std::process::ExitCode::FAILURE
        }
        None => match window() {
            Ok(()) => std::process::ExitCode::SUCCESS,
            Err(_) => std::process::ExitCode::FAILURE,
        },
    }
}

/// `goal`: print the device's goal; `goal GOAL`: tune the device for it.
fn cli_goal(goal: Option<&str>) -> anyhow::Result<()> {
    let d = device::current().ok_or_else(|| anyhow::anyhow!("no output device"))?;
    match goal {
        Some(goal) => println!("{}", tuning::apply(&d, Some(goal))?),
        None => println!("{}", tuning::goal(&d)),
    }
    Ok(())
}

fn window() -> cosmic::iced::Result {
    let settings = Settings::default()
        .size(Size::new(760.0, 680.0))
        .size_limits(iced::Limits::NONE.min_width(440.0).min_height(420.0));
    // `--advanced`: open on Advanced.
    let advanced = std::env::args().any(|a| a == "--advanced");
    cosmic::app::run::<App>(settings, advanced)
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Control {
    LowCut,
    Band(usize),
    Bass,
    Boost,
    Ceiling,
}

#[derive(Debug, Clone)]
enum Msg {
    /// Effects on/off/unavailable, the device playing and its goal.
    State(Option<bool>, Option<Device>, Option<String>),
    /// Look again for the device playing.
    Poll,
    Effects(bool),
    Goal(&'static str),
    /// A `lishkara-sound` command finished.
    Done(Result<(), String>),
    Advanced(bool),
    Set(Control, f32),
    Reset,
    Tick,
    DismissError,
}

struct App {
    core: Core,
    /// Sound effects on or off; `None` when the engine can't run (no limiter).
    effects: Option<bool>,
    goal: Option<String>,
    /// The device the sound goes to now.
    device: Option<Device>,
    /// Advanced is open, with the tuning being changed.
    advanced: Option<Tuning>,
    /// Changed by hand and not saved yet (saved once the slider rests).
    changed_at: Option<Instant>,
    /// The live sound: as played, and after tuning.
    waves: Option<(Wave, Wave)>,
    /// What the waves listen to: the device and whether the effects are on.
    waves_for: Option<(String, bool)>,
    /// `--advanced`: open Advanced once the device is known.
    open_advanced: bool,
    before: Vec<f32>,
    after: Vec<f32>,
    busy: bool,
    error: Option<String>,
}

/// Look up the current state, in the background.
fn refresh() -> Task<Msg> {
    cosmic::task::future(async {
        let state = tokio::task::spawn_blocking(|| {
            let on = match tuning::lishkara_sound(&["status"]).as_deref() {
                Ok("on") => Some(true),
                Ok("off") => Some(false),
                _ => None,
            };
            let device = device::current();
            let goal = device.as_ref().map(tuning::goal);
            (on, device, goal)
        })
        .await
        .unwrap_or((None, None, None));
        Msg::State(state.0, state.1, state.2)
    })
}

/// Tune `d` for `goal`, then turn the effects on to hear it.
fn choose(d: Device, goal: &'static str) -> Task<Msg> {
    cosmic::task::future(async move {
        let result = tokio::task::spawn_blocking(move || {
            tuning::apply(&d, Some(goal)).map_err(|e| format!("{e:#}"))?;
            tuning::lishkara_sound(&["on"]).map_err(|e| e.to_string())?;
            Ok(())
        })
        .await
        .unwrap_or_else(|e| Err(e.to_string()));
        Msg::Done(result)
    })
}

/// Run `lishkara-sound ARGS…` in turn, in the background.
fn run(commands: Vec<Vec<&'static str>>) -> Task<Msg> {
    cosmic::task::future(async move {
        let result = tokio::task::spawn_blocking(move || {
            for args in commands {
                tuning::lishkara_sound(&args).map_err(|e| e.to_string())?;
            }
            Ok(())
        })
        .await
        .unwrap_or_else(|e| Err(e.to_string()));
        Msg::Done(result)
    })
}

impl cosmic::Application for App {
    type Executor = cosmic::executor::Default;
    type Flags = bool;
    type Message = Msg;
    const APP_ID: &'static str = "io.github.abdulroufsidhu.Lishkara.SoundTuning";

    fn core(&self) -> &Core {
        &self.core
    }

    fn core_mut(&mut self) -> &mut Core {
        &mut self.core
    }

    fn init(core: Core, advanced: bool) -> (Self, Task<Msg>) {
        let mut app = App {
            core,
            effects: None,
            goal: None,
            device: None,
            advanced: None,
            changed_at: None,
            waves: None,
            waves_for: None,
            open_advanced: advanced,
            before: Vec::new(),
            after: Vec::new(),
            busy: true,
            error: None,
        };
        let title = "Lishkara Sound Tuning".to_string();
        app.set_header_title(title.clone());
        let task = match app.core.main_window_id() {
            Some(id) => app.set_window_title(title, id),
            None => Task::none(),
        };
        (app, Task::batch([task, refresh()]))
    }

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::State(effects, device, goal) => {
                self.effects = effects;
                self.busy = false;
                let other =
                    device.as_ref().map(Device::key) != self.device.as_ref().map(Device::key);
                self.device = device;
                // While changing by hand, the goal shown stays "custom".
                if self.changed_at.is_none() {
                    self.goal = goal;
                }
                self.follow_waves();
                if self.open_advanced && self.device.is_some() {
                    self.open_advanced = false;
                    return self.update(Msg::Advanced(true));
                }
                // Another device: Advanced shows its tuning instead.
                if other && self.advanced.is_some() {
                    self.changed_at = None;
                    return self.update(Msg::Advanced(true));
                }
            }
            Msg::Poll => {
                if self.changed_at.is_none() && !self.busy {
                    return refresh();
                }
            }
            Msg::Effects(on) => {
                self.effects = Some(on);
                self.busy = true;
                return run(vec![vec![if on { "on" } else { "off" }]]);
            }
            Msg::Goal(goal) => {
                let Some(d) = self.device.clone() else {
                    return Task::none();
                };
                self.goal = Some(goal.to_string());
                self.busy = true;
                // Choosing a goal also turns the effects on, to hear it.
                return choose(d, goal);
            }
            Msg::Done(result) => {
                if let Err(e) = result {
                    self.error = Some(e);
                }
                return refresh();
            }
            Msg::Advanced(true) => {
                let Some(d) = self.device.clone() else {
                    return Task::none();
                };
                // A device not tuned yet starts from its goal.
                let tuned = tuning::load(&d).or_else(|_| {
                    tuning::apply(&d, None)?;
                    tuning::load(&d)
                });
                match tuned {
                    Ok(t) => self.advanced = Some(t),
                    Err(e) => self.error = Some(format!("Couldn't read the tuning: {e:#}")),
                }
            }
            Msg::Advanced(false) => {
                self.save_now();
                self.advanced = None;
                return refresh();
            }
            Msg::Set(control, value) => {
                if let Some(t) = self.advanced.as_mut() {
                    match control {
                        Control::LowCut => t.low_cut = value,
                        Control::Band(i) => {
                            if let Some(b) = t.bands.get_mut(i) {
                                b.1 = value;
                            }
                        }
                        Control::Bass => t.bass = value,
                        Control::Boost => t.boost = value,
                        Control::Ceiling => t.ceiling = value,
                    }
                    self.changed_at = Some(Instant::now());
                    self.goal = Some("custom".into());
                }
            }
            Msg::Reset => {
                self.changed_at = None;
                self.busy = true;
                let Some(d) = self.device.clone() else {
                    return Task::none();
                };
                let reload = cosmic::task::future(async move {
                    let _ = tokio::task::spawn_blocking(move || tuning::apply(&d, Some("quality")))
                        .await;
                    Msg::Advanced(true)
                });
                return Task::batch([reload, refresh()]);
            }
            Msg::Tick => {
                if let Some((before, after)) = &self.waves {
                    self.before = before.peaks();
                    self.after = after.peaks();
                }
                // Save once the slider has rested a moment, not on every
                // step of a drag.
                if self
                    .changed_at
                    .is_some_and(|t| t.elapsed() > Duration::from_millis(250))
                {
                    self.save_now();
                }
            }
            Msg::DismissError => self.error = None,
        }
        Task::none()
    }

    fn subscription(&self) -> Subscription<Msg> {
        // Follow the output device as it changes.
        let poll = iced::time::every(Duration::from_secs(2)).map(|_| Msg::Poll);
        if self.waves.is_some() || self.changed_at.is_some() {
            Subscription::batch([
                poll,
                iced::time::every(Duration::from_millis(40)).map(|_| Msg::Tick),
            ])
        } else {
            poll
        }
    }

    fn view(&self) -> Element<'_, Msg> {
        let page = match &self.advanced {
            Some(t) => self.advanced_page(t),
            None => self.goals_page(),
        };
        let mut column = widget::column::with_capacity(2);
        if let Some(e) = &self.error {
            column = column.push(
                widget::container(widget::warning(e.as_str()).on_close(Msg::DismissError))
                    .padding([0, theme::spacing().space_l]),
            );
        }
        column.push(page).into()
    }
}

impl App {
    fn save_now(&mut self) {
        if self.changed_at.take().is_some()
            && let Some(t) = &self.advanced
            && let Some(d) = &self.device
            && let Err(e) = tuning::save_custom(d, t)
        {
            self.error = Some(format!("Couldn't save the tuning: {e:#}"));
        }
    }

    /// Listen to the sound of the device playing, as played and after
    /// tuning, for the waves; again when the device or the effects change.
    /// With the effects off nothing is tuned: both show the device.
    fn follow_waves(&mut self) {
        let wanted = self
            .device
            .as_ref()
            .map(|d| (d.key(), self.effects == Some(true)));
        if wanted == self.waves_for {
            return;
        }
        self.waves_for = wanted;
        self.waves = self.device.as_ref().and_then(|d| {
            let before = if self.effects == Some(true) {
                tuning::ENGINE_NODE
            } else {
                d.sink.as_str()
            };
            Wave::start(before).zip(Wave::start(&d.sink))
        });
        if self.waves.is_none() {
            self.before.clear();
            self.after.clear();
        }
    }

    fn goals_page(&self) -> Element<'_, Msg> {
        let space = theme::spacing();
        let mut page = widget::column::with_capacity(6).spacing(space.space_m);

        let Some(on) = self.effects else {
            let note = if self.busy {
                "Checking the sound…"
            } else {
                "Sound tuning needs its limiter: install the swh-plugins package, then \
                 run lishkara-setup."
            };
            return widget::container(text::body(note))
                .padding(space.space_l)
                .into();
        };

        page = page.push(
            settings::section().add(
                settings::item::builder("Sound effects")
                    .description(
                        "Lishkara's tuning for the device playing: the speakers, headphones \
                         or anything else, each tuned on its own. Off: the sound is left as \
                         it is.",
                    )
                    .toggler(on, Msg::Effects),
            ),
        );

        let Some(d) = &self.device else {
            page = page.push(text::body("No output device found."));
            return page.into();
        };
        page = page.push(text::heading(format!("Tuned for {}", d.name())));
        page = page.push(text::caption(format!(
            "Based on {}. Plug in headphones or connect another device and it gets a tuning \
             of its own; this page follows it.",
            profile::basis(d)
        )));

        // The goals, two to a row; one left over keeps half the width.
        let mut grid = widget::column::with_capacity(3).spacing(space.space_s);
        for pair in profile::goals(d.class).chunks(2) {
            let mut row = widget::row::with_capacity(2).spacing(space.space_s);
            for &id in pair {
                row = row.push(self.goal_card(id));
            }
            if pair.len() == 1 {
                row = row.push(widget::space::horizontal().width(Length::Fill));
            }
            grid = grid.push(row);
        }
        page = page.push(grid);

        if self.goal.as_deref() == Some("custom") {
            page = page.push(text::caption(
                "Your own tuning from Advanced is in use. Choosing a goal replaces it.",
            ));
        }
        page = page.push(
            widget::row::with_capacity(2)
                .push(text::caption(
                    "Every goal ends in a limiter, so none can push the sound past full level.",
                ))
                .push(widget::space::horizontal())
                .push(
                    widget::button::standard("Advanced")
                        .trailing_icon(widget::icon::from_name("go-next-symbolic"))
                        .on_press(Msg::Advanced(true)),
                )
                .align_y(Alignment::Center)
                .spacing(space.space_s),
        );

        let goals = widget::scrollable(
            widget::container(page)
                .max_width(820)
                .padding([space.space_m, space.space_l]),
        )
        .height(Length::Fill);
        // The live sound, always in view below the goals.
        widget::column::with_capacity(2)
            .push(goals)
            .push(
                widget::container(self.waves_view())
                    .max_width(820)
                    .padding([space.space_s, space.space_l, space.space_m, space.space_l]),
            )
            .into()
    }

    fn goal_card(&self, id: &'static str) -> Element<'_, Msg> {
        let class = self.device.as_ref().map_or(Class::Speakers, |d| d.class);
        let (name, about) = profile::goal_text(class, id);
        let selected = self.goal.as_deref() == Some(id);
        let space = theme::spacing();
        let mark: Element<Msg> = if selected {
            widget::icon::from_name("object-select-symbolic")
                .size(16)
                .into()
        } else {
            widget::space::horizontal()
                .width(Length::Fixed(16.0))
                .into()
        };
        let content = widget::column::with_capacity(2)
            .spacing(space.space_xxs)
            .push(
                widget::row::with_capacity(3)
                    .push(text::title4(name))
                    .push(widget::space::horizontal())
                    .push(mark)
                    .align_y(Alignment::Center),
            )
            .push(text::body(about));
        let card = widget::container(content)
            .padding(space.space_m)
            .width(Length::Fill)
            .height(Length::Fixed(132.0))
            .class(theme::Container::custom(move |theme| {
                let cosmic = theme.cosmic();
                let component = &cosmic.background(false).component;
                widget::container::Style {
                    background: Some(Background::Color(if selected {
                        Color::from(cosmic.accent_color()).scale_alpha(0.15)
                    } else {
                        component.base.into()
                    })),
                    border: Border {
                        radius: cosmic.radius_m().into(),
                        width: if selected { 2.0 } else { 1.0 },
                        color: if selected {
                            cosmic.accent_color().into()
                        } else {
                            component.divider.into()
                        },
                    },
                    ..Default::default()
                }
            }));
        widget::mouse_area(card)
            .interaction(iced::mouse::Interaction::Pointer)
            .on_press(Msg::Goal(id))
            .into()
    }

    fn advanced_page<'a>(&'a self, t: &'a Tuning) -> Element<'a, Msg> {
        let space = theme::spacing();
        let slider = |label: String,
                      about: &'static str,
                      (lo, hi): (f32, f32),
                      step: f32,
                      value: f32,
                      shown: String,
                      control: Control| {
            settings::item::builder(label).description(about).control(
                widget::row::with_capacity(2)
                    .spacing(space.space_s)
                    .align_y(Alignment::Center)
                    .push(
                        widget::slider(lo..=hi, value, move |v| Msg::Set(control, v))
                            .step(step)
                            .width(Length::Fixed(200.0)),
                    )
                    .push(text::body(shown).width(Length::Fixed(64.0))),
            )
        };
        let db = |v: f32| format!("{v:+.1} dB");
        let class = self.device.as_ref().map_or(Class::Speakers, |d| d.class);
        let name = self.device.as_ref().map(Device::name).unwrap_or_default();

        let speakers = settings::section()
            .title(name)
            .add(slider(
                "Low cut".into(),
                "Nothing below this is played. Higher is safer, lower has more bass.",
                tuning::low_cut_range(class),
                5.0,
                t.low_cut,
                format!("{:.0} Hz", t.low_cut),
                Control::LowCut,
            ))
            .add(slider(
                "Bass".into(),
                "Lifts the lowest bass the device plays, just above the low cut.",
                tuning::BASS,
                0.5,
                t.bass,
                if t.bass <= 0.0 {
                    "Off".into()
                } else {
                    format!("{:+.1} dB", t.bass)
                },
                Control::Bass,
            ))
            .add(slider(
                "Loudness".into(),
                "Extra level into the limiter: louder, with the peaks held under the ceiling.",
                tuning::BOOST,
                0.5,
                t.boost,
                db(t.boost),
                Control::Boost,
            ))
            .add(slider(
                "Ceiling".into(),
                "The limiter keeps everything under this. Lower is gentler on the speakers.",
                tuning::CEILING,
                0.5,
                t.ceiling,
                format!("{:.1} dB", t.ceiling),
                Control::Ceiling,
            ));

        let mut eq = settings::section().title("Equalizer");
        for (i, (hz, gain)) in t.bands.iter().enumerate() {
            let label = if *hz >= 1000.0 {
                format!("{:.0} kHz", hz / 1000.0)
            } else {
                format!("{hz:.0} Hz")
            };
            eq = eq.add(slider(
                label,
                "",
                tuning::BAND_GAIN,
                0.5,
                *gain,
                db(*gain),
                Control::Band(i),
            ));
        }

        let header = widget::row::with_capacity(3)
            .spacing(space.space_s)
            .align_y(Alignment::Center)
            .push(
                widget::button::icon(widget::icon::from_name("go-previous-symbolic"))
                    .on_press(Msg::Advanced(false)),
            )
            .push(text::title3("Advanced"))
            .push(widget::space::horizontal())
            .push(widget::button::standard("Reset to Max quality").on_press(Msg::Reset));
        let hint = if self.effects != Some(true) {
            "Sound effects are off, so both waves are the same. Turn them on to hear the tuning."
        } else {
            "Play something: above, the sound as played and after tuning. Changes are heard \
             at once."
        };

        let controls = widget::column::with_capacity(4)
            .spacing(space.space_m)
            .push(header)
            .push(text::caption(hint))
            .push(speakers)
            .push(eq);
        let card = widget::container(controls)
            .padding([space.space_s, space.space_l])
            .max_width(720);
        let front = widget::scrollable(
            widget::container(card)
                .width(Length::Fill)
                .center_x(Length::Fill),
        )
        .height(Length::Fill);

        // The live sound, always in view above the controls.
        widget::column::with_capacity(2)
            .push(
                widget::container(
                    widget::container(self.waves_view())
                        .max_width(720)
                        .padding([space.space_s, space.space_l, 0, space.space_l]),
                )
                .center_x(Length::Fill),
            )
            .push(front)
            .into()
    }

    /// The live sound: as played on top, after tuning below; a strip that
    /// stays in view.
    fn waves_view(&self) -> Element<'_, Msg> {
        const HEIGHT: f32 = 48.0;
        let strip = |peaks: &[f32], label: &'static str, tuned: bool| {
            let mut bars = widget::row::with_capacity(wave::SLICES)
                .spacing(1)
                .align_y(Alignment::Center)
                .height(Length::Fixed(HEIGHT));
            for &p in peaks {
                // Square root: quiet passages still show.
                let h = (p.sqrt().min(1.0) * HEIGHT * 0.95).max(1.0);
                bars = bars.push(
                    widget::container(widget::space::horizontal())
                        .width(Length::FillPortion(1))
                        .height(Length::Fixed(h))
                        .class(theme::Container::custom(move |theme| {
                            let cosmic = theme.cosmic();
                            let color: Color = if tuned {
                                cosmic.accent_color().into()
                            } else {
                                cosmic.palette.neutral_6.into()
                            };
                            widget::container::Style {
                                background: Some(Background::Color(color.scale_alpha(0.8))),
                                ..Default::default()
                            }
                        })),
                );
            }
            widget::row::with_capacity(2)
                .spacing(8)
                .align_y(Alignment::Center)
                .push(widget::container(text::caption(label)).width(Length::Fixed(64.0)))
                .push(bars)
        };
        let blank = vec![0.0; wave::SLICES];
        let before = if self.before.is_empty() {
            &blank
        } else {
            &self.before
        };
        let after = if self.after.is_empty() {
            &blank
        } else {
            &self.after
        };
        {
            widget::container(
                widget::column::with_capacity(2)
                    .spacing(4)
                    .push(strip(before, "Original", false))
                    .push(strip(after, "Tuned", true)),
            )
            .padding(8)
            .width(Length::Fill)
            .class(theme::Container::Card)
            .into()
        }
    }
}
