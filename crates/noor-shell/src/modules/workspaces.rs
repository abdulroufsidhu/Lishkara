// SPDX-License-Identifier: GPL-3.0-or-later
//! Hyprland workspaces: event-driven, no polling. Each bar shows the
//! workspaces of its own monitor.

use gtk::glib;
use gtk::prelude::*;
use serde_json::Value;

use crate::hyprland;

pub fn build(monitor: Option<&str>) -> Option<gtk::Widget> {
    if !hyprland::available() {
        return None;
    }
    let row = gtk::Box::builder()
        .orientation(gtk::Orientation::Horizontal)
        .css_classes(["module", "workspaces"])
        .build();
    let monitor = monitor.map(String::from);
    refresh(&row, monitor.as_deref());

    let rx = hyprland::subscribe();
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
                    | "moveworkspace"
                    | "moveworkspacev2"
                    | "monitoradded"
                    | "monitorremoved"
            );
            if !relevant {
                continue;
            }
            // Coalesce bursts (e.g. switching emits several events).
            while rx.try_recv().is_ok() {}
            let Some(row) = weak.upgrade() else { break };
            refresh(&row, monitor.as_deref());
        }
    });
    Some(row.upcast())
}

struct Ws {
    id: i64,
    name: String,
    windows: i64,
}

/// Workspaces on `monitor` (all, if None) and the one it shows.
fn query(monitor: Option<&str>) -> Option<(Vec<Ws>, i64)> {
    let list: Value = hyprland::json("j/workspaces")?;
    let active = match monitor {
        Some(m) => hyprland::json("j/monitors")?
            .as_array()?
            .iter()
            .find(|mon| mon["name"].as_str() == Some(m))
            .and_then(|mon| mon["activeWorkspace"]["id"].as_i64()),
        None => hyprland::json("j/activeworkspace")?["id"].as_i64(),
    };
    // A monitor Hyprland doesn't know (yet): show everything.
    let monitor = monitor.filter(|_| active.is_some());
    let mut ws: Vec<Ws> = list
        .as_array()?
        .iter()
        .filter(|w| monitor.is_none() || w["monitor"].as_str() == monitor)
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
    Some((ws, active.unwrap_or(0)))
}

fn refresh(row: &gtk::Box, monitor: Option<&str>) {
    let Some((workspaces, active)) = query(monitor) else {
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
        button.connect_clicked(move |_| hyprland::focus_workspace(id));
        row.append(&button);
    }
}
