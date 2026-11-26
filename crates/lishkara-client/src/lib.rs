// SPDX-License-Identifier: GPL-3.0-or-later
//! Client side of Lishkara, shared by `lishkaractl`, `lishkara-assist` and `lishkara-shell`:
//! the D-Bus proxy, streaming answers, and screen and clipboard input.
//! The API is documented in `docs/assistd.md`.

use std::collections::HashMap;
use std::io::Write;
use std::process::{Command, Stdio};

use anyhow::{Context, Result, anyhow, bail};
use futures_util::StreamExt;
use lishkara_config::dbus;

#[zbus::proxy(
    interface = "io.github.abdulroufsidhu.Lishkara.Assist1",
    default_service = "io.github.abdulroufsidhu.Lishkara.Assist",
    default_path = "/io/github/abdulroufsidhu/Lishkara/Assist"
)]
pub trait Assist {
    fn ocr(&self, png: &[u8]) -> zbus::Result<(String, Vec<(String, i32, i32, i32, i32)>)>;
    /// Text plus a box per word: (text, x, y, width, height, line).
    fn ocr_words(&self, png: &[u8]) -> zbus::Result<(String, Vec<Word>)>;
    fn prepare(&self, feature: &str) -> zbus::Result<()>;
    fn unload(&self, feature: &str) -> zbus::Result<bool>;
    fn status(&self) -> zbus::Result<String>;
    fn cancel(&self, job: &str) -> zbus::Result<bool>;
    fn calibrate(&self) -> zbus::Result<String>;
}

/// A recognized word: text, x, y, width, height (image pixels), and the
/// index of its line in reading order.
pub type Word = (String, i32, i32, i32, i32, u32);

/// Text actions understood by `Ask`.
pub mod action {
    pub const EXPLAIN: &str = "explain";
    pub const SUMMARIZE: &str = "summarize";
    pub const TRANSLATE: &str = "translate";
    pub const ASK: &str = "ask";
    pub const ALL: [&str; 4] = [EXPLAIN, SUMMARIZE, TRANSLATE, ASK];
}

pub async fn connect() -> Result<zbus::Connection> {
    zbus::Connection::session()
        .await
        .context("cannot connect to the session D-Bus")
}

pub async fn proxy(conn: &zbus::Connection) -> Result<AssistProxy<'static>> {
    Ok(AssistProxy::new(conn).await?)
}

/// Turn common D-Bus failures into actionable messages.
pub fn explain_error(e: zbus::Error) -> anyhow::Error {
    let msg = e.to_string();
    if msg.contains("ServiceUnknown") || msg.contains("NameHasNoOwner") {
        anyhow!(
            "lishkara-assistd is not running and not installed for D-Bus activation.\n\
             Start it with `lishkara-assistd`, or install it with scripts/install-user.sh"
        )
    } else if let Some(rest) = msg
        .split_once("org.freedesktop.DBus.Error.")
        .map(|(_, r)| r)
    {
        // "Failed: model … is not installed" → "model … is not installed"
        anyhow!(rest.split_once(": ").map_or(rest, |(_, m)| m).to_string())
    } else {
        anyhow!(msg)
    }
}

/// One event of a streamed answer.
#[derive(Debug, Clone)]
pub enum Event {
    /// The next piece of the answer.
    Output(String),
    /// Done. Stats as JSON: model, tokens, speeds, whether input was cut.
    Finished(serde_json::Value),
    Failed(String),
}

/// A running `Ask` job. Read events with [`Answer::next`].
pub struct Answer {
    pub job: String,
    service: String,
    stream: zbus::MessageStream,
}

/// Start an action and stream its answer. `options`: `to` (Translate target
/// language), `question` (for Ask).
pub async fn ask(
    conn: &zbus::Connection,
    action: &str,
    text: &str,
    options: &HashMap<&str, &str>,
) -> Result<Answer> {
    // Subscribe before calling, so no early event can be missed.
    let rule = zbus::MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .interface(dbus::INTERFACE)
        .path(dbus::OBJECT_PATH)
        .build()?;
    let stream =
        zbus::MessageStream::for_match_rule(rule, conn, std::num::NonZeroUsize::new(256)).await?;
    let reply = conn
        .call_method(
            Some(dbus::BUS_NAME),
            dbus::OBJECT_PATH,
            Some(dbus::INTERFACE),
            "Ask",
            &(action, text, options),
        )
        .await
        .map_err(explain_error)?;
    // Only trust events from the process that accepted the job.
    let service = reply
        .header()
        .sender()
        .map(|s| s.to_string())
        .context("reply without sender")?;
    let job: String = reply.body().deserialize()?;
    Ok(Answer {
        job,
        service,
        stream,
    })
}

impl Answer {
    /// The next event, or None if the connection closed.
    pub async fn next(&mut self) -> Option<Event> {
        while let Some(msg) = self.stream.next().await {
            let Ok(msg) = msg else { continue };
            let header = msg.header();
            if header.sender().map(|s| s.as_str()) != Some(self.service.as_str()) {
                continue;
            }
            let member = header.member().map(|m| m.to_string()).unwrap_or_default();
            let Ok((job, payload)) = msg.body().deserialize::<(String, String)>() else {
                continue;
            };
            if job != self.job {
                continue;
            }
            return Some(match member.as_str() {
                "Output" => Event::Output(payload),
                "Finished" => Event::Finished(serde_json::from_str(&payload).unwrap_or_default()),
                "Failed" => Event::Failed(payload),
                _ => continue,
            });
        }
        None
    }
}

/// Let the user drag a region (slurp), then capture it as PNG (grim).
/// Returns None if the selection was cancelled. Never written to disk.
pub fn capture_region() -> Result<Option<Vec<u8>>> {
    let slurp = Command::new("slurp")
        .output()
        .context("cannot run `slurp` (install the `slurp` package)")?;
    if !slurp.status.success() {
        return Ok(None);
    }
    let geometry = String::from_utf8(slurp.stdout)?.trim().to_string();
    if geometry.is_empty() {
        return Ok(None);
    }
    let grim = Command::new("grim")
        .args(["-t", "png", "-g", &geometry, "-"])
        .output()
        .context("cannot run `grim` (install the `grim` package)")?;
    if !grim.status.success() {
        bail!(
            "grim failed: {}",
            String::from_utf8_lossy(&grim.stderr).trim()
        );
    }
    Ok(Some(grim.stdout))
}

/// Text from the clipboard, or from the current selection (`primary`).
pub fn paste(primary: bool) -> Result<String> {
    let mut cmd = Command::new("wl-paste");
    cmd.args(["--no-newline", "--type", "text"]);
    if primary {
        cmd.arg("--primary");
    }
    let out = cmd
        .output()
        .context("cannot run `wl-paste` (install the `wl-clipboard` package)")?;
    if !out.status.success() {
        // wl-paste exits non-zero when the clipboard is empty.
        return Ok(String::new());
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

pub fn copy_to_clipboard(text: &str) -> Result<()> {
    let mut child = Command::new("wl-copy")
        .stdin(Stdio::piped())
        .spawn()
        .context("cannot run `wl-copy` (install the `wl-clipboard` package)")?;
    child
        .stdin
        .take()
        .expect("piped")
        .write_all(text.as_bytes())?;
    if !child.wait()?.success() {
        bail!("wl-copy failed");
    }
    Ok(())
}

/// Best-effort desktop notification; a missing notification daemon is fine.
pub fn notify(summary: &str, body: &str, icon: &str) {
    let _ = Command::new("notify-send")
        .args([
            "--app-name=Lishkara",
            &format!("--icon={icon}"),
            "--expire-time=3000",
            summary,
            body,
        ])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

/// "Qwen3 1.7B · 120 → 84 tokens · 23 tok/s · 4.1 s"
pub fn describe_stats(stats: &serde_json::Value) -> String {
    let get = |k: &str| stats.get(k).and_then(|v| v.as_f64()).unwrap_or(0.0);
    let mut s = format!(
        "{} · {:.0} → {:.0} tokens · {:.0} tok/s · {:.1} s",
        stats
            .get("model_name")
            .and_then(|v| v.as_str())
            .unwrap_or("?"),
        get("prompt_tokens"),
        get("output_tokens"),
        get("output_per_second"),
        get("total_ms") / 1000.0
    );
    if stats.get("truncated").and_then(|v| v.as_bool()) == Some(true) {
        s.push_str(" · input was shortened");
    }
    s
}

/// Whether NetworkManager says the current connection is metered (mobile
/// data, a phone hotspot). Unknown or no NetworkManager = not metered.
pub fn network_is_metered() -> bool {
    let metered = zbus::block_on(async {
        let conn = zbus::Connection::system().await?;
        let nm = zbus::Proxy::new(
            &conn,
            "org.freedesktop.NetworkManager",
            "/org/freedesktop/NetworkManager",
            "org.freedesktop.NetworkManager",
        )
        .await?;
        nm.get_property::<u32>("Metered").await
    });
    // NMMetered: 1 = yes, 3 = guessed yes.
    matches!(metered, Ok(1 | 3))
}
