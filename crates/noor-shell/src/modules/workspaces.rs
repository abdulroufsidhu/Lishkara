// SPDX-License-Identifier: GPL-3.0-or-later
//! Hyprland workspaces: event-driven, no polling.

use gtk::glib;
use gtk::prelude::*;
use serde_json::Value;

use crate::hyprland;

pub fn build() -> Option<gtk::Widget> {
    if !hyprland::available() {
        return None;
    }
    let row = gtk::Box::builder()
        .orientation(gtk::Orientation::Horizontal)
        .css_classes(["module", "workspaces"])
        .build();
    refresh(&row);

    let (tx, rx) = async_channel::unbounded::<String>();
    hyprland::spawn_event_reader(tx);
    let weak = row.downgrade();
    glib::spawn_future_local(async move {
        while let Ok(event) = rx.recv().await {
            let relevant = matches!(
                event.as_str(),
                "workspace"
                    | "workspacev2"
                    | "focusedmon"
                    | "createworkspace"
                    | "createworkspacev2"
                    | "destroyworkspace"
                    | "destroyworkspacev2"
                    | "openwindow"
                    | "closewindow"
                    | "movewindow"
                    | "movewindowv2"
                    | "renameworkspace"
            );
            if !relevant {
                continue;
            }
            // Coalesce bursts (e.g. switching emits several events).
            while rx.try_recv().is_ok() {}
            let Some(row) = weak.upgrade() else { break };
            refresh(&row);
        }
    });
    Some(row.upcast())
}

struct Ws {
    id: i64,
    name: String,
    windows: i64,
}

fn query() -> Option<(Vec<Ws>, i64)> {
    let list: Value = serde_json::from_str(&hyprland::request("j/workspaces").ok()?).ok()?;
    let active: Value = serde_json::from_str(&hyprland::request("j/activeworkspace").ok()?).ok()?;
    let mut ws: Vec<Ws> = list
        .as_array()?
        .iter()
        .filter_map(|w| {
            let id = w["id"].as_i64()?;
            // Negative ids are special workspaces (scratchpads).
            (id > 0).then(|| Ws {
                id,
                name: w["name"].as_str().unwrap_or_default().to_string(),
                windows: w["windows"].as_i64().unwrap_or(0),
            })
        })
        .collect();
    ws.sort_by_key(|w| w.id);
    Some((ws, active["id"].as_i64().unwrap_or(0)))
}

fn refresh(row: &gtk::Box) {
    let Some((workspaces, active)) = query() else {
        return;
    };
    while let Some(child) = row.first_child() {
        row.remove(&child);
    }
    for ws in workspaces {
        let button = gtk::Button::builder()
            .label(&ws.name)
            .css_classes(["workspace"])
            .focusable(false)
            .build();
        if ws.windows > 0 {
            button.add_css_class("occupied");
        }
        if ws.id == active {
            button.add_css_class("active");
        }
        let id = ws.id;
        button.connect_clicked(move |_| {
            let _ = hyprland::request(&format!("dispatch workspace {id}"));
        });
        row.append(&button);
    }
}
