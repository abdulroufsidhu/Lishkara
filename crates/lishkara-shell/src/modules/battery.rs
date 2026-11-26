// SPDX-License-Identifier: GPL-3.0-or-later
//! Battery from UPower's DisplayDevice, updated on PropertiesChanged signals.

use futures_util::StreamExt;
use gtk::glib;
use gtk::prelude::*;

#[zbus::proxy(
    interface = "org.freedesktop.UPower.Device",
    default_service = "org.freedesktop.UPower",
    default_path = "/org/freedesktop/UPower/devices/DisplayDevice"
)]
trait Device {
    #[zbus(property)]
    fn percentage(&self) -> zbus::Result<f64>;
    #[zbus(property)]
    fn state(&self) -> zbus::Result<u32>;
    #[zbus(property)]
    fn is_present(&self) -> zbus::Result<bool>;
}

// UPower device states.
const CHARGING: u32 = 1;
const FULLY_CHARGED: u32 = 4;
const PENDING_CHARGE: u32 = 5;

pub fn build() -> Option<gtk::Widget> {
    let has_battery = std::fs::read_dir("/sys/class/power_supply")
        .ok()?
        .filter_map(|e| e.ok())
        .any(|e| e.file_name().to_string_lossy().starts_with("BAT"));
    if !has_battery {
        return None;
    }
    let label = gtk::Label::builder()
        .css_classes(["module", "battery"])
        .build();
    let weak = label.downgrade();
    glib::spawn_future_local(async move {
        if let Err(e) = watch(weak).await {
            eprintln!("lishkara-shell: battery: {e}");
        }
    });
    Some(label.upcast())
}

async fn watch(label: glib::WeakRef<gtk::Label>) -> zbus::Result<()> {
    let conn = zbus::Connection::system().await?;
    let dev = DeviceProxy::new(&conn).await?;
    let update = |pct: f64, state: u32| {
        let Some(label) = label.upgrade() else {
            return false;
        };
        let charging = matches!(state, CHARGING | FULLY_CHARGED | PENDING_CHARGE);
        let icon = if charging { "⚡" } else { "▮" };
        label.set_label(&format!("{icon} {:.0}%", pct));
        label.set_css_classes(&["module", "battery"]);
        if charging {
            label.add_css_class("charging");
        } else if pct <= 15.0 {
            label.add_css_class("low");
        }
        label.set_tooltip_text(Some(if charging { "Charging" } else { "On battery" }));
        true
    };
    let (mut pct, mut state) = (dev.percentage().await?, dev.state().await?);
    update(pct, state);
    let mut pct_changes = dev.receive_percentage_changed().await.fuse();
    let mut state_changes = dev.receive_state_changed().await.fuse();
    loop {
        futures_util::select! {
            c = pct_changes.next() => match c { Some(c) => pct = c.get().await?, None => break },
            c = state_changes.next() => match c { Some(c) => state = c.get().await?, None => break },
        }
        if !update(pct, state) {
            break;
        }
    }
    Ok(())
}
