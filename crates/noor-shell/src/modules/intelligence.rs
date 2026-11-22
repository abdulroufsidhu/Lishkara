// SPDX-License-Identifier: GPL-3.0-or-later
//! Intelligence status and OCR button.
//!
//! Listens to assistd's EngineStateChanged signal without starting assistd:
//! signal subscriptions don't trigger D-Bus activation, and the initial state
//! is only queried if assistd is already running.

use futures_util::StreamExt;
use gtk::glib;
use gtk::prelude::*;
use noor_config::{Config, dbus, feature};

pub fn build(config: &Config) -> Option<gtk::Widget> {
    if !config.feature_enabled(feature::OCR) {
        return None;
    }
    let dot = gtk::Box::builder()
        .css_classes(["status-dot"])
        .valign(gtk::Align::Center)
        .build();
    let content = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    content.append(&dot);
    content.append(&gtk::Label::new(Some("OCR")));
    let button = gtk::Button::builder()
        .child(&content)
        .css_classes(["intelligence"])
        .focusable(false)
        .tooltip_text("Copy text from screen (idle)")
        .build();
    button.connect_clicked(|_| run_noorctl_ocr());

    let weak_dot = dot.downgrade();
    let weak_btn = button.downgrade();
    glib::spawn_future_local(async move {
        if let Err(e) = watch(weak_dot, weak_btn).await {
            eprintln!("noor-shell: intelligence: {e}");
        }
    });
    Some(button.upcast())
}

fn set_state(dot: &gtk::Box, button: &gtk::Button, state: &str) {
    for s in ["loading", "ready", "error"] {
        dot.remove_css_class(s);
    }
    if matches!(state, "loading" | "ready" | "error") {
        dot.add_css_class(state);
    }
    let text = match state {
        "loading" => "loading model…",
        "ready" => "model loaded",
        "error" => "error — see journalctl --user -u noor-assistd",
        _ => "idle, nothing loaded",
    };
    button.set_tooltip_text(Some(&format!("Copy text from screen ({text})")));
}

async fn watch(
    dot: glib::WeakRef<gtk::Box>,
    button: glib::WeakRef<gtk::Button>,
) -> zbus::Result<()> {
    let conn = zbus::Connection::session().await?;
    let bus = zbus::fdo::DBusProxy::new(&conn).await?;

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
        let loaded = serde_json::from_str::<serde_json::Value>(&json)
            .map(|v| v["engines"]["ocr"]["loaded"].as_bool().unwrap_or(false))
            .unwrap_or(false);
        if let (Some(d), Some(b)) = (dot.upgrade(), button.upgrade()) {
            set_state(&d, &b, if loaded { "ready" } else { "unloaded" });
        }
    }

    let rule = zbus::MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .interface(dbus::INTERFACE)
        .member("EngineStateChanged")
        .path(dbus::OBJECT_PATH)
        .build()?;
    let mut states = zbus::MessageStream::for_match_rule(rule, &conn, None)
        .await?
        .fuse();
    // assistd exiting (or crashing) means nothing is loaded any more.
    let mut owners = bus
        .receive_name_owner_changed_with_args(&[(0, dbus::BUS_NAME)])
        .await?
        .fuse();

    loop {
        let state: String = futures_util::select! {
            msg = states.next() => match msg {
                Some(Ok(msg)) => match msg.body().deserialize::<(String, String)>() {
                    Ok((f, s)) if f == feature::OCR => s,
                    _ => continue,
                },
                _ => break,
            },
            change = owners.next() => match change {
                Some(change) => match change.args() {
                    Ok(a) if a.new_owner().is_none() => "unloaded".into(),
                    _ => continue,
                },
                None => break,
            },
        };
        let (Some(d), Some(b)) = (dot.upgrade(), button.upgrade()) else {
            break;
        };
        set_state(&d, &b, &state);
    }
    Ok(())
}

/// Run `noorctl ocr`, preferring the binary next to this one (dev builds).
fn run_noorctl_ocr() {
    let sibling = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.join("noorctl")))
        .filter(|p| p.exists());
    let program = sibling.map_or_else(|| "noorctl".into(), |p| p.into_os_string());
    match std::process::Command::new(program).arg("ocr").spawn() {
        // Reap the child when it exits so it doesn't linger as a zombie.
        Ok(mut child) => {
            std::thread::spawn(move || child.wait());
        }
        Err(e) => eprintln!("noor-shell: cannot run noorctl: {e}"),
    }
}
