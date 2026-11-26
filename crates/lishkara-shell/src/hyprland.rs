// SPDX-License-Identifier: GPL-3.0-or-later
//! Minimal Hyprland IPC: requests on `.socket.sock` and an event stream from
//! `.socket2.sock`. No polling: one thread blocks on the event socket and
//! fans events out to every subscribed module.
//!
//! Hyprland 0.55+ with a Lua config evaluates `dispatch` arguments as Lua
//! (`hl.dsp.focus({ workspace = 2 })`); older versions and hyprlang configs
//! take the classic syntax (`workspace 2`). Every action here knows both; the
//! first one that works is remembered. See `docs/shell.md`.

use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Mutex, OnceLock};

use serde_json::Value;

/// The hidden special workspace minimized windows live on.
pub const MINIMIZED: &str = "special:minimized";

fn socket_dir() -> Option<PathBuf> {
    let sig = std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE")?;
    let runtime = std::env::var_os("XDG_RUNTIME_DIR")?;
    Some(PathBuf::from(runtime).join("hypr").join(sig))
}

pub fn available() -> bool {
    socket_dir().is_some_and(|d| d.join(".socket.sock").exists())
}

/// Send a request (e.g. `j/clients`) and return the reply.
pub fn request(cmd: &str) -> std::io::Result<String> {
    let dir = socket_dir().ok_or_else(|| std::io::Error::other("not running under Hyprland"))?;
    let mut stream = UnixStream::connect(dir.join(".socket.sock"))?;
    stream.write_all(cmd.as_bytes())?;
    let mut reply = String::new();
    stream.read_to_string(&mut reply)?;
    Ok(reply)
}

pub fn json(cmd: &str) -> Option<Value> {
    serde_json::from_str(&request(cmd).ok()?).ok()
}

// 0 = unknown, 1 = Lua, 2 = classic.
static DIALECT: AtomicU8 = AtomicU8::new(0);

/// Run a dispatcher, given in both syntaxes.
fn dispatch(lua: &str, classic: &str) {
    let try_one = |cmd: &str| request(&format!("dispatch {cmd}")).is_ok_and(|r| r.trim() == "ok");
    match DIALECT.load(Ordering::Relaxed) {
        1 => {
            try_one(lua);
        }
        2 => {
            try_one(classic);
        }
        _ => {
            // A command in the wrong syntax fails without side effects.
            if try_one(lua) {
                DIALECT.store(1, Ordering::Relaxed);
            } else if try_one(classic) {
                DIALECT.store(2, Ordering::Relaxed);
            } else {
                eprintln!("lishkara-shell: Hyprland rejected dispatch `{classic}`");
            }
        }
    }
}

pub fn focus_workspace(id: i64) {
    dispatch(
        &format!("hl.dsp.focus({{ workspace = {id} }})"),
        &format!("workspace {id}"),
    );
}

pub fn focus_window(address: &str) {
    dispatch(
        &format!("hl.dsp.focus({{ window = 'address:{address}' }})"),
        &format!("focuswindow address:{address}"),
    );
}

pub fn minimize(address: &str) {
    dispatch(
        &format!(
            "hl.dsp.window.move({{ workspace = '{MINIMIZED}', window = 'address:{address}', follow = false }})"
        ),
        &format!("movetoworkspacesilent {MINIMIZED},address:{address}"),
    );
}

/// Bring a minimized window back to the current workspace and focus it.
pub fn restore(address: &str) {
    let ws = json("j/activeworkspace")
        .and_then(|v| v["id"].as_i64())
        .unwrap_or(1);
    dispatch(
        &format!(
            "hl.dsp.window.move({{ workspace = '{ws}', window = 'address:{address}', follow = false }})"
        ),
        &format!("movetoworkspacesilent {ws},address:{address}"),
    );
    focus_window(address);
}

pub fn close(address: &str) {
    dispatch(
        &format!("hl.dsp.window.close({{ window = 'address:{address}' }})"),
        &format!("closewindow address:{address}"),
    );
}

/// An application window, from `j/clients`.
#[derive(Debug, Clone, PartialEq)]
pub struct Window {
    pub address: String,
    pub class: String,
    pub title: String,
    pub workspace_id: i64,
    pub workspace_name: String,
    pub focused: bool,
    /// 0 = focused now, 1 = the one before, …; never focused = i64::MAX.
    pub focus_order: i64,
}

impl Window {
    pub fn minimized(&self) -> bool {
        self.workspace_name == MINIMIZED
    }

    /// "Document.txt — Text Editor" → "Document.txt". Terminals put the
    /// directory in the title; the first part is still the most specific.
    pub fn short_title(&self) -> String {
        let t = self.title.trim();
        let main = t
            .split(" — ")
            .next()
            .and_then(|s| s.split(" - ").next())
            .unwrap_or(t)
            .trim();
        match (main.is_empty(), self.class.is_empty()) {
            (false, _) => main.to_string(),
            (true, false) => self.class.clone(),
            (true, true) => "Window".into(),
        }
    }
}

/// Windows on normal workspaces plus minimized ones, in a stable order
/// (workspace, then position), so buttons don't jump around.
pub fn windows() -> Option<Vec<Window>> {
    let list = json("j/clients")?;
    let mut out: Vec<(Window, i64, i64)> = list
        .as_array()?
        .iter()
        .filter(|c| c["mapped"].as_bool() != Some(false) && c["hidden"].as_bool() != Some(true))
        .filter_map(|c| {
            let w = Window {
                address: c["address"].as_str()?.to_string(),
                class: c["class"].as_str().unwrap_or_default().to_string(),
                title: c["title"].as_str().unwrap_or_default().to_string(),
                workspace_id: c["workspace"]["id"].as_i64().unwrap_or(0),
                workspace_name: c["workspace"]["name"]
                    .as_str()
                    .unwrap_or_default()
                    .to_string(),
                focused: c["focusHistoryID"].as_i64() == Some(0),
                focus_order: c["focusHistoryID"]
                    .as_i64()
                    .filter(|&n| n >= 0)
                    .unwrap_or(i64::MAX),
            };
            // Other special workspaces (scratchpads) are deliberately hidden.
            if w.workspace_id < 0 && !w.minimized() {
                return None;
            }
            let x = c["at"][0].as_i64().unwrap_or(0);
            let y = c["at"][1].as_i64().unwrap_or(0);
            Some((w, x, y))
        })
        .collect();
    // Minimized windows last; otherwise by workspace, then left to right.
    out.sort_by_key(|(w, x, y)| (w.minimized(), w.workspace_id, *x, *y));
    Some(out.into_iter().map(|(w, ..)| w).collect())
}

static SUBSCRIBERS: OnceLock<Mutex<Vec<async_channel::Sender<String>>>> = OnceLock::new();

/// Receive Hyprland event names (`workspace`, `openwindow`, …). The first
/// subscriber starts the single reader thread.
pub fn subscribe() -> async_channel::Receiver<String> {
    let (tx, rx) = async_channel::unbounded();
    let mut first = false;
    let subs = SUBSCRIBERS.get_or_init(|| {
        first = true;
        Mutex::new(Vec::new())
    });
    subs.lock().expect("not poisoned").push(tx);
    if first {
        start_reader();
    }
    rx
}

fn start_reader() {
    let Some(dir) = socket_dir() else { return };
    std::thread::Builder::new()
        .name("hypr-events".into())
        .spawn(move || {
            let Ok(stream) = UnixStream::connect(dir.join(".socket2.sock")) else {
                eprintln!("lishkara-shell: cannot connect to Hyprland event socket");
                return;
            };
            for line in BufReader::new(stream).lines() {
                let Ok(line) = line else { break };
                let event = line
                    .split_once(">>")
                    .map_or(line.as_str(), |(e, _)| e)
                    .to_string();
                let subs = SUBSCRIBERS.get().expect("initialized before start");
                let mut subs = subs.lock().expect("not poisoned");
                // Drop subscribers whose module is gone.
                subs.retain(|tx| tx.send_blocking(event.clone()).is_ok());
            }
        })
        .expect("can spawn thread");
}
