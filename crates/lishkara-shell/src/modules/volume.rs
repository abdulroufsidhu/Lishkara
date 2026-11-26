// SPDX-License-Identifier: GPL-3.0-or-later
//! Output volume (PipeWire, through `wpctl`), updated from `pactl subscribe`
//! events: no polling.
//!
//! Scroll: ±5%. Middle-click: mute. Click: slider and mute button.

use std::cell::Cell;
use std::io::BufRead;
use std::os::unix::process::CommandExt;
use std::process::{Command, Stdio};
use std::rc::Rc;
use std::sync::{Mutex, OnceLock, mpsc};
use std::time::Duration;

use gtk::prelude::*;
use gtk::{gio, glib};

const SINK: &str = "@DEFAULT_AUDIO_SINK@";
const STEP: u32 = 5;

/// Changes are applied on one worker thread, in order; slider drags are
/// coalesced to the latest value.
enum Change {
    Set(u32),
    Step(i32),
    Mute(Option<bool>),
}

pub fn build() -> Option<gtk::Widget> {
    // No PipeWire tools (or no audio server): no module.
    get_volume()?;

    let image = gtk::Image::from_icon_name("audio-volume-medium-symbolic");
    let slider = gtk::Scale::with_range(gtk::Orientation::Horizontal, 0.0, 100.0, 1.0);
    slider.set_width_request(220);
    slider.set_draw_value(true);
    slider.set_value_pos(gtk::PositionType::Right);
    slider.set_hexpand(true);
    let mute = gtk::ToggleButton::builder()
        .icon_name("audio-volume-muted-symbolic")
        .tooltip_text("Mute")
        .css_classes(["flat", "circular"])
        .build();
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    row.append(&mute);
    row.append(&slider);
    let popover = gtk::Popover::builder().child(&row).build();
    popover.add_css_class("lishkara-menu");
    let button = gtk::MenuButton::builder()
        .child(&image)
        .popover(&popover)
        .css_classes(["volume"])
        .focusable(false)
        .build();

    let (tx, rx) = mpsc::channel::<Change>();
    std::thread::Builder::new()
        .name("volume".into())
        .spawn(move || apply_changes(rx))
        .expect("can spawn thread");

    // True while we update the widgets ourselves, so that doesn't echo back.
    let updating = Rc::new(Cell::new(false));
    {
        let (tx, updating) = (tx.clone(), updating.clone());
        slider.connect_value_changed(move |s| {
            if !updating.get() {
                let _ = tx.send(Change::Set(s.value().round() as u32));
            }
        });
    }
    {
        let (tx, updating) = (tx.clone(), updating.clone());
        mute.connect_toggled(move |m| {
            if !updating.get() {
                let _ = tx.send(Change::Mute(Some(m.is_active())));
            }
        });
    }
    let scroll = gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::VERTICAL);
    {
        let tx = tx.clone();
        scroll.connect_scroll(move |_, _, dy| {
            let step = if dy < 0.0 {
                STEP as i32
            } else {
                -(STEP as i32)
            };
            let _ = tx.send(Change::Step(step));
            glib::Propagation::Stop
        });
    }
    button.add_controller(scroll);
    let middle = gtk::GestureClick::builder().button(2).build();
    middle.connect_pressed(move |_, _, _, _| {
        let _ = tx.send(Change::Mute(None));
    });
    button.add_controller(middle);

    // Show the current state, then follow audio server events.
    let show = {
        let (button, image, slider, mute) = (button.clone(), image, slider, mute);
        move |state: Option<(u32, bool)>| {
            let Some((percent, muted)) = state else {
                return;
            };
            updating.set(true);
            image.set_icon_name(Some(icon_name(percent, muted)));
            slider.set_value(percent as f64);
            mute.set_active(muted);
            updating.set(false);
            button.set_tooltip_text(Some(&match muted {
                true => format!("Volume {percent}% (muted)"),
                false => format!("Volume {percent}%"),
            }));
        }
    };
    show(get_volume());
    let events = subscribe();
    let weak = button.downgrade();
    glib::spawn_future_local(async move {
        while events.recv().await.is_ok() {
            while events.try_recv().is_ok() {}
            if weak.upgrade().is_none() {
                break;
            }
            if let Ok(state) = gio::spawn_blocking(get_volume).await {
                show(state);
            }
        }
    });
    Some(button.upcast())
}

fn wpctl(args: &[&str]) -> Option<String> {
    let out = Command::new("wpctl").args(args).output().ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

/// (percent, muted) of the default output.
fn get_volume() -> Option<(u32, bool)> {
    parse_volume(&wpctl(&["get-volume", SINK])?)
}

/// `Volume: 0.60 [MUTED]` → (60, true).
fn parse_volume(text: &str) -> Option<(u32, bool)> {
    let rest = text.trim().strip_prefix("Volume:")?.trim();
    let number = rest.split_whitespace().next()?;
    let value: f64 = number.parse().ok()?;
    Some(((value * 100.0).round() as u32, rest.contains("[MUTED]")))
}

fn icon_name(percent: u32, muted: bool) -> &'static str {
    match (muted, percent) {
        (true, _) | (_, 0) => "audio-volume-muted-symbolic",
        (_, 1..=33) => "audio-volume-low-symbolic",
        (_, 34..=66) => "audio-volume-medium-symbolic",
        _ => "audio-volume-high-symbolic",
    }
}

fn apply_changes(rx: mpsc::Receiver<Change>) {
    while let Ok(first) = rx.recv() {
        let mut batch = vec![first];
        batch.extend(rx.try_iter());
        for (i, change) in batch.iter().enumerate() {
            match change {
                // A later absolute value makes this one pointless.
                Change::Set(_) if batch[i + 1..].iter().any(|c| matches!(c, Change::Set(_))) => {}
                Change::Set(p) => {
                    wpctl(&["set-volume", SINK, &format!("{:.2}", *p as f64 / 100.0)]);
                }
                Change::Step(s) => {
                    let arg = format!("{}%{}", s.unsigned_abs(), if *s > 0 { '+' } else { '-' });
                    // -l 1.0: never above 100% by scrolling.
                    wpctl(&["set-volume", "-l", "1.0", SINK, &arg]);
                }
                Change::Mute(m) => {
                    let arg = match m {
                        Some(true) => "1",
                        Some(false) => "0",
                        None => "toggle",
                    };
                    wpctl(&["set-mute", SINK, arg]);
                }
            }
        }
    }
}

static SUBSCRIBERS: OnceLock<Mutex<Vec<async_channel::Sender<()>>>> = OnceLock::new();

/// A unit per audio server change (sink, default device or server). One
/// `pactl subscribe` serves every bar; it runs for the life of the shell and
/// is restarted if the audio server restarts.
fn subscribe() -> async_channel::Receiver<()> {
    let (tx, rx) = async_channel::unbounded();
    let mut first = false;
    let subs = SUBSCRIBERS.get_or_init(|| {
        first = true;
        Mutex::new(Vec::new())
    });
    subs.lock().expect("not poisoned").push(tx);
    if first {
        start_listener();
    }
    rx
}

/// Tell every live subscriber; forget the ones whose bar is gone.
fn notify() {
    let subs = SUBSCRIBERS.get().expect("initialized before start");
    subs.lock()
        .expect("not poisoned")
        .retain(|tx| tx.send_blocking(()).is_ok());
}

fn start_listener() {
    std::thread::Builder::new()
        .name("volume-events".into())
        .spawn(move || {
            loop {
                let child = unsafe {
                    Command::new("pactl")
                        .arg("subscribe")
                        .stdout(Stdio::piped())
                        .stderr(Stdio::null())
                        // Die with the shell.
                        .pre_exec(|| {
                            libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGTERM);
                            Ok(())
                        })
                        .spawn()
                };
                let Ok(mut child) = child else {
                    eprintln!("lishkara-shell: volume: pactl not found; no live updates");
                    return;
                };
                let stdout = child.stdout.take().expect("piped");
                for line in std::io::BufReader::new(stdout).lines() {
                    let Ok(line) = line else { break };
                    let relevant = (line.contains("sink") && !line.contains("sink-input"))
                        || line.contains("server");
                    if relevant {
                        notify();
                    }
                }
                let _ = child.wait();
                std::thread::sleep(Duration::from_secs(2));
                // The server may have changed while we weren't listening.
                notify();
            }
        })
        .expect("can spawn thread");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_wpctl() {
        assert_eq!(parse_volume("Volume: 0.60 [MUTED]\n"), Some((60, true)));
        assert_eq!(parse_volume("Volume: 1.00"), Some((100, false)));
        assert_eq!(parse_volume("Volume: 0.33"), Some((33, false)));
        assert_eq!(parse_volume("nope"), None);
    }

    #[test]
    fn icons() {
        assert_eq!(icon_name(50, true), "audio-volume-muted-symbolic");
        assert_eq!(icon_name(0, false), "audio-volume-muted-symbolic");
        assert_eq!(icon_name(20, false), "audio-volume-low-symbolic");
        assert_eq!(icon_name(90, false), "audio-volume-high-symbolic");
    }
}
