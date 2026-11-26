// SPDX-License-Identifier: GPL-3.0-or-later
//! The Apps button: opens the app launcher (`lishkara-launcher`).

use gtk::prelude::*;

pub fn build() -> gtk::Widget {
    let button = gtk::Button::builder()
        .icon_name("view-app-grid-symbolic")
        .css_classes(["module", "launcher"])
        .focusable(false)
        .tooltip_text("Apps")
        .build();
    button.connect_clicked(|_| super::spawn("lishkara-launcher", &[]));
    button.upcast()
}
