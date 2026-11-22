// SPDX-License-Identifier: GPL-3.0-or-later
//! Intelligence status and the Assist menu (copy text, explain).
//!
//! Listens to assistd's EngineStateChanged signal without starting assistd:
//! signal subscriptions don't trigger D-Bus activation, and the initial state
//! is only queried if assistd is already running.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use futures_util::StreamExt;
use gtk::glib;
use gtk::prelude::*;
use noor_config::{Config, dbus, feature};

/// Current state per feature ("ocr" → "ready", ...).
type States = Rc<RefCell<BTreeMap<String, String>>>;

pub fn build(config: &Config) -> Option<gtk::Widget> {
    let ocr = config.feature_enabled(feature::OCR);
    let explain = config.feature_enabled(feature::EXPLAIN);
    if !ocr && !explain {
        return None;
    }
    let dot = gtk::Box::builder()
        .css_classes(["status-dot"])
        .valign(gtk::Align::Center)
        .build();
    let content = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    content.append(&dot);
    content.append(&gtk::Label::new(Some("Assist")));

    let menu = gtk::Box::new(gtk::Orientation::Vertical, 2);
    let popover = gtk::Popover::builder()
        .child(&menu)
        .has_arrow(false)
        .build();
    popover.add_css_class("noor-menu");
    let item = |label: &str, program: &'static str, args: &'static [&'static str]| {
        let b = gtk::Button::builder()
            .label(label)
            .css_classes(["flat"])
            .build();
        if let Some(l) = b.child().and_downcast::<gtk::Label>() {
            l.set_xalign(0.0);
        }
        let popover = popover.clone();
        b.connect_clicked(move |_| {
            popover.popdown();
            spawn(program, args);
        });
        menu.append(&b);
    };
    if ocr {
        item("Copy text from screen", "noorctl", &["ocr"]);
    }
    if explain {
        item("Explain part of the screen", "noor-assist", &["--region"]);
        item("Explain selected text", "noor-assist", &["--selection"]);
        item("Explain clipboard", "noor-assist", &["--clipboard"]);
    }
    let button = gtk::MenuButton::builder()
        .child(&content)
        .popover(&popover)
        .css_classes(["intelligence"])
        .focusable(false)
        .tooltip_text("Noor Assist (nothing loaded)")
        .build();

    let states: States = Rc::default();
    let weak_dot = dot.downgrade();
    let weak_btn = button.downgrade();
    glib::spawn_future_local(async move {
        if let Err(e) = watch(weak_dot, weak_btn, states).await {
            eprintln!("noor-shell: intelligence: {e}");
        }
    });
    Some(button.upcast())
}

/// Show the most important state: error > loading > ready > idle.
fn show(dot: &gtk::Box, button: &gtk::MenuButton, states: &BTreeMap<String, String>) {
    for s in ["loading", "ready", "error"] {
        dot.remove_css_class(s);
    }
    let has = |s: &str| states.values().any(|v| v == s);
    let overall = ["error", "loading", "ready"].into_iter().find(|s| has(s));
    if let Some(s) = overall {
        dot.add_css_class(s);
    }
    let name = |f: &str| {
        match f {
            "ocr" => "Text recognition",
            "explain" => "Text model",
            other => other,
        }
        .to_string()
    };
    let lines: Vec<String> = states
        .iter()
        .filter(|(_, s)| s.as_str() != "unloaded")
        .map(|(f, s)| format!("{}: {}", name(f), s))
        .collect();
    let detail = if lines.is_empty() {
        "nothing loaded".to_string()
    } else {
        lines.join(", ")
    };
    let hint = if has("error") {
        "\nSee: journalctl --user -u noor-assistd"
    } else {
        ""
    };
    button.set_tooltip_text(Some(&format!("Noor Assist ({detail}){hint}")));
}

async fn watch(
    dot: glib::WeakRef<gtk::Box>,
    button: glib::WeakRef<gtk::MenuButton>,
    states: States,
) -> zbus::Result<()> {
    let conn = zbus::Connection::session().await?;
    let bus = zbus::fdo::DBusProxy::new(&conn).await?;
    let refresh = |states: &States| {
        if let (Some(d), Some(b)) = (dot.upgrade(), button.upgrade()) {
            show(&d, &b, &states.borrow());
            true
        } else {
            false
        }
    };

    // Initial state, only if assistd is already running.
    if bus.name_has_owner(dbus::BUS_NAME.try_into()?).await? {
        let reply = conn
            .call_method(
                Some(dbus::BUS_NAME),
                dbus::OBJECT_PATH,
                Some(dbus::INTERFACE),
                "Status",
                &(),
            )
            .await?;
        let json: String = reply.body().deserialize()?;
        if let Ok(v) = serde_json::from_str::<serde_json::Value>(&json) {
            for f in [feature::OCR, feature::EXPLAIN] {
                let loaded = v["engines"][f]["loaded"].as_bool().unwrap_or(false);
                states
                    .borrow_mut()
                    .insert(f.into(), if loaded { "ready" } else { "unloaded" }.into());
            }
        }
        refresh(&states);
    }

    let rule = zbus::MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .interface(dbus::INTERFACE)
        .member("EngineStateChanged")
        .path(dbus::OBJECT_PATH)
        .build()?;
    let mut changes = zbus::MessageStream::for_match_rule(rule, &conn, None)
        .await?
        .fuse();
    // assistd exiting (or crashing) means nothing is loaded any more.
    let mut owners = bus
        .receive_name_owner_changed_with_args(&[(0, dbus::BUS_NAME)])
        .await?
        .fuse();

    loop {
        futures_util::select! {
            msg = changes.next() => match msg {
                Some(Ok(msg)) => {
                    if let Ok((f, s)) = msg.body().deserialize::<(String, String)>() {
                        states.borrow_mut().insert(f, s);
                    }
                }
                _ => break,
            },
            change = owners.next() => match change {
                Some(change) => {
                    if matches!(change.args(), Ok(a) if a.new_owner().is_none()) {
                        states.borrow_mut().clear();
                    }
                }
                None => break,
            },
        };
        if !refresh(&states) {
            break;
        }
    }
    Ok(())
}

/// Run a Noor program, preferring the binary next to this one (dev builds).
fn spawn(program: &str, args: &[&str]) {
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
        Err(e) => eprintln!("noor-shell: cannot run {program:?}: {e}"),
    }
}
