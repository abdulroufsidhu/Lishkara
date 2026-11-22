// SPDX-License-Identifier: GPL-3.0-or-later
//! Clock. Wakes once per minute, aligned to the minute boundary (once per
//! second only if the format shows seconds).

use std::time::Duration;

use gtk::glib;
use gtk::prelude::*;

pub fn build(format: &str) -> gtk::Widget {
    let label = gtk::Label::builder()
        .css_classes(["module", "clock"])
        .build();
    let format = format.to_string();
    let with_seconds = format.contains("%S") || format.contains("%T") || format.contains("%s");
    tick(label.clone(), format, with_seconds);
    label.upcast()
}

fn tick(label: gtk::Label, format: String, with_seconds: bool) {
    let now = chrono::Local::now();
    label.set_label(&now.format(&format).to_string());
    let next = if with_seconds {
        Duration::from_millis(1000 - u64::from(now.timestamp_subsec_millis()))
    } else {
        let into_minute = u64::from(now.format("%S").to_string().parse::<u32>().unwrap_or(0))
            * 1000
            + u64::from(now.timestamp_subsec_millis());
        Duration::from_millis(60_000 - into_minute)
    };
    let weak = label.downgrade();
    glib::timeout_add_local_once(next + Duration::from_millis(20), move || {
        if let Some(label) = weak.upgrade() {
            tick(label, format, with_seconds);
        }
    });
}
