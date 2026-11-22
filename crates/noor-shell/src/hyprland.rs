// SPDX-License-Identifier: GPL-3.0-or-later
//! Minimal Hyprland IPC: one-shot requests on `.socket.sock` and an event
//! stream from `.socket2.sock`. No polling: the event thread blocks on the socket.

use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;

fn socket_dir() -> Option<PathBuf> {
    let sig = std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE")?;
    let runtime = std::env::var_os("XDG_RUNTIME_DIR")?;
    Some(PathBuf::from(runtime).join("hypr").join(sig))
}

pub fn available() -> bool {
    socket_dir().is_some_and(|d| d.join(".socket.sock").exists())
}

/// Send a request (e.g. `j/workspaces`, `dispatch workspace 2`) and return the reply.
pub fn request(cmd: &str) -> std::io::Result<String> {
    let dir = socket_dir().ok_or_else(|| std::io::Error::other("not running under Hyprland"))?;
    let mut stream = UnixStream::connect(dir.join(".socket.sock"))?;
    stream.write_all(cmd.as_bytes())?;
    let mut reply = String::new();
    stream.read_to_string(&mut reply)?;
    Ok(reply)
}

/// Spawn a thread that forwards event names (e.g. `workspace`,
/// `createworkspace`) to `tx`. Ends when the receiver is dropped.
pub fn spawn_event_reader(tx: async_channel::Sender<String>) {
    let Some(dir) = socket_dir() else { return };
    std::thread::Builder::new()
        .name("hypr-events".into())
        .spawn(move || {
            let Ok(stream) = UnixStream::connect(dir.join(".socket2.sock")) else {
                eprintln!("noor-shell: cannot connect to Hyprland event socket");
                return;
            };
            for line in BufReader::new(stream).lines() {
                let Ok(line) = line else { break };
                let event = line
                    .split_once(">>")
                    .map_or(line.as_str(), |(e, _)| e)
                    .to_string();
                if tx.send_blocking(event).is_err() {
                    break;
                }
            }
        })
        .expect("can spawn thread");
}
