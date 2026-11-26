// SPDX-License-Identifier: GPL-3.0-or-later
//! Network status from NetworkManager (system D-Bus), updated on
//! PropertiesChanged signals: no polling. Icon only, details in the tooltip;
//! click opens network settings.

use futures_util::{FutureExt, StreamExt, stream::LocalBoxStream};
use gtk::glib;
use gtk::prelude::*;
use zbus::OwnedObjectPath;

#[zbus::proxy(
    interface = "org.freedesktop.NetworkManager",
    default_service = "org.freedesktop.NetworkManager",
    default_path = "/org/freedesktop/NetworkManager"
)]
trait NetworkManager {
    #[zbus(property)]
    fn primary_connection(&self) -> zbus::Result<OwnedObjectPath>;
    #[zbus(property)]
    fn state(&self) -> zbus::Result<u32>;
    #[zbus(property)]
    fn connectivity(&self) -> zbus::Result<u32>;
}

#[zbus::proxy(
    interface = "org.freedesktop.NetworkManager.Connection.Active",
    default_service = "org.freedesktop.NetworkManager"
)]
trait Active {
    #[zbus(property, name = "Type")]
    fn kind(&self) -> zbus::Result<String>;
    #[zbus(property)]
    fn id(&self) -> zbus::Result<String>;
    /// For Wi-Fi: the access point.
    #[zbus(property)]
    fn specific_object(&self) -> zbus::Result<OwnedObjectPath>;
}

#[zbus::proxy(
    interface = "org.freedesktop.NetworkManager.AccessPoint",
    default_service = "org.freedesktop.NetworkManager"
)]
trait AccessPoint {
    #[zbus(property)]
    fn strength(&self) -> zbus::Result<u8>;
    #[zbus(property)]
    fn ssid(&self) -> zbus::Result<Vec<u8>>;
}

// NetworkManager states and connectivity values.
const NM_STATE_CONNECTING: u32 = 40;
const NM_STATE_CONNECTED_LOCAL: u32 = 50;
const NM_CONNECTIVITY_FULL: u32 = 4;
const NM_CONNECTIVITY_UNKNOWN: u32 = 0;

#[derive(Debug, Clone, Copy, PartialEq)]
enum Kind {
    Wifi,
    Wired,
    Vpn,
    Other,
    None,
}

#[derive(Debug, Clone, PartialEq)]
struct Status {
    kind: Kind,
    name: String,
    strength: u8,
    state: u32,
    connectivity: u32,
    access_point: Option<OwnedObjectPath>,
}

pub fn build() -> Option<gtk::Widget> {
    let image = gtk::Image::from_icon_name("network-offline-symbolic");
    let button = gtk::Button::builder()
        .child(&image)
        .css_classes(["network"])
        .focusable(false)
        .tooltip_text("Network")
        .build();
    button.connect_clicked(|_| open_settings());
    button.set_visible(false); // until NetworkManager answers

    let weak = button.downgrade();
    glib::spawn_future_local(async move {
        if let Err(e) = watch(weak).await {
            eprintln!("lishkara-shell: network: {e}");
        }
    });
    Some(button.upcast())
}

async fn watch(button: glib::WeakRef<gtk::Button>) -> zbus::Result<()> {
    let conn = zbus::Connection::system().await?;
    let nm = NetworkManagerProxy::new(&conn).await?;
    let mut nm_changes = futures_util::stream::select_all([
        nm.receive_primary_connection_changed()
            .await
            .map(|_| ())
            .boxed_local(),
        nm.receive_state_changed().await.map(|_| ()).boxed_local(),
        nm.receive_connectivity_changed()
            .await
            .map(|_| ())
            .boxed_local(),
    ]);
    let mut access_point: Option<OwnedObjectPath> = None;
    let mut strength_changes: Option<LocalBoxStream<'static, ()>> = None;
    let mut shown: Option<Status> = None;
    loop {
        let status = status(&conn, &nm).await?;
        // Follow the signal strength of the access point in use.
        if status.access_point != access_point {
            access_point = status.access_point.clone();
            strength_changes = match &access_point {
                Some(path) => Some(
                    AccessPointProxy::builder(&conn)
                        .path(path.clone())
                        .build()
                        .await?
                        .receive_strength_changed()
                        .await
                        .map(|_| ())
                        .boxed_local(),
                ),
                None => None,
            };
        }
        let Some(button) = button.upgrade() else {
            break;
        };
        if shown.as_ref() != Some(&status) {
            show(&button, &status);
            shown = Some(status);
        }
        drop(button);

        let strength = async {
            match strength_changes.as_mut() {
                Some(s) => s.next().await,
                None => std::future::pending().await,
            }
        };
        futures_util::select! {
            c = nm_changes.next().fuse() => if c.is_none() { break },
            _ = strength.fuse() => {}
        }
    }
    Ok(())
}

async fn status(conn: &zbus::Connection, nm: &NetworkManagerProxy<'_>) -> zbus::Result<Status> {
    let state = nm.state().await?;
    let connectivity = nm.connectivity().await.unwrap_or(NM_CONNECTIVITY_UNKNOWN);
    let mut status = Status {
        kind: Kind::None,
        name: String::new(),
        strength: 0,
        state,
        connectivity,
        access_point: None,
    };
    let primary = nm.primary_connection().await?;
    if primary.as_str() == "/" {
        return Ok(status);
    }
    let active = ActiveProxy::builder(conn).path(primary).build().await?;
    let kind = active.kind().await.unwrap_or_default();
    status.name = active.id().await.unwrap_or_default();
    status.kind = match kind.as_str() {
        "802-11-wireless" => Kind::Wifi,
        "802-3-ethernet" => Kind::Wired,
        "vpn" | "wireguard" => Kind::Vpn,
        _ => Kind::Other,
    };
    if status.kind == Kind::Wifi
        && let Ok(path) = active.specific_object().await
        && path.as_str() != "/"
    {
        let ap = AccessPointProxy::builder(conn)
            .path(path.clone())
            .build()
            .await?;
        status.strength = ap.strength().await.unwrap_or(0);
        if let Ok(ssid) = ap.ssid().await
            && !ssid.is_empty()
        {
            status.name = String::from_utf8_lossy(&ssid).into_owned();
        }
        status.access_point = Some(path);
    }
    Ok(status)
}

fn show(button: &gtk::Button, s: &Status) {
    button.set_visible(true);
    if let Some(image) = button.child().and_downcast::<gtk::Image>() {
        image.set_icon_name(Some(icon_name(s)));
    }
    let limited = s.kind != Kind::None
        && s.connectivity != NM_CONNECTIVITY_FULL
        && s.connectivity != NM_CONNECTIVITY_UNKNOWN;
    let what = match s.kind {
        Kind::Wifi => format!("Wi-Fi: {} ({}%)", s.name, s.strength),
        Kind::Wired => format!("Wired: {}", s.name),
        Kind::Vpn => format!("VPN: {}", s.name),
        Kind::Other => s.name.clone(),
        Kind::None if s.state == NM_STATE_CONNECTING => "Connecting…".into(),
        Kind::None => "Not connected".into(),
    };
    let tip = if limited {
        format!("{what}\nNo internet access")
    } else {
        what
    };
    button.set_tooltip_text(Some(&tip));
    button.set_css_classes(&["network"]);
    if s.kind == Kind::None || limited {
        button.add_css_class("offline");
    }
}

fn icon_name(s: &Status) -> &'static str {
    let limited = s.connectivity != NM_CONNECTIVITY_FULL
        && s.connectivity != NM_CONNECTIVITY_UNKNOWN
        && s.state >= NM_STATE_CONNECTED_LOCAL;
    match s.kind {
        Kind::Wifi if limited => "network-wireless-no-route-symbolic",
        Kind::Wifi => match s.strength {
            80.. => "network-wireless-signal-excellent-symbolic",
            55..=79 => "network-wireless-signal-good-symbolic",
            30..=54 => "network-wireless-signal-ok-symbolic",
            _ => "network-wireless-signal-weak-symbolic",
        },
        Kind::Wired if limited => "network-wired-no-route-symbolic",
        Kind::Wired => "network-wired-symbolic",
        Kind::Vpn => "network-vpn-symbolic",
        Kind::Other => "network-transmit-receive-symbolic",
        Kind::None if s.state == NM_STATE_CONNECTING => "network-wireless-acquiring-symbolic",
        Kind::None => "network-offline-symbolic",
    }
}

/// The first network settings app that's installed.
fn open_settings() {
    let candidates: [&[&str]; 4] = [
        &["gnome-control-center", "wifi"],
        &["nm-connection-editor"],
        &["xdg-terminal-exec", "nmtui"],
        &["foot", "nmtui"],
    ];
    for cmd in candidates {
        let found = std::env::var_os("PATH")
            .is_some_and(|p| std::env::split_paths(&p).any(|d| d.join(cmd[0]).is_file()));
        if found {
            super::spawn(cmd[0], &cmd[1..]);
            return;
        }
    }
    eprintln!("lishkara-shell: network: no network settings app found");
}

#[cfg(test)]
mod tests {
    use super::*;

    fn st(kind: Kind, strength: u8, state: u32, connectivity: u32) -> Status {
        Status {
            kind,
            name: "x".into(),
            strength,
            state,
            connectivity,
            access_point: None,
        }
    }

    #[test]
    fn icons() {
        assert_eq!(
            icon_name(&st(Kind::Wifi, 90, 70, 4)),
            "network-wireless-signal-excellent-symbolic"
        );
        assert_eq!(
            icon_name(&st(Kind::Wifi, 40, 70, 4)),
            "network-wireless-signal-ok-symbolic"
        );
        assert_eq!(
            icon_name(&st(Kind::Wifi, 90, 60, 3)),
            "network-wireless-no-route-symbolic"
        );
        assert_eq!(
            icon_name(&st(Kind::Wired, 0, 70, 4)),
            "network-wired-symbolic"
        );
        assert_eq!(
            icon_name(&st(Kind::None, 0, 20, 1)),
            "network-offline-symbolic"
        );
        assert_eq!(
            icon_name(&st(Kind::None, 0, 40, 0)),
            "network-wireless-acquiring-symbolic"
        );
    }
}
