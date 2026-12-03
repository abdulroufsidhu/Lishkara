// SPDX-License-Identifier: GPL-3.0-or-later
//! lishkara-clipboard: a clipboard history with text recognition in images.
//!
//! - `lishkara-clipboard watch` runs in the background (started with the
//!   session) and records every copy through `wl-paste --watch`.
//! - `lishkara-clipboard` opens the history (Super+V); running it again closes it.
//!
//! Copied images are read with the local OCR model, so their text can be
//! searched, copied or sent to Lishkara. See `docs/clipboard.md`.

mod history;
mod ui;
mod viewer;

use std::io::Read;
use std::process::{Command, ExitCode, Stdio};

use anyhow::{Context, Result};
use clap::{Parser, Subcommand};
use history::{Added, Store};
use lishkara_config::{Config, feature};

#[derive(Parser)]
#[command(
    name = "lishkara-clipboard",
    version,
    about = "Clipboard history with text recognition"
)]
struct Args {
    #[command(subcommand)]
    command: Option<Cmd>,
}

#[derive(Subcommand)]
enum Cmd {
    /// Open the history (the default). Running it again closes it.
    Show,
    /// Record copies in the background (run once per session).
    Watch,
    /// Save the current clipboard (called by `wl-paste --watch`).
    Store,
    /// Read the text in an image item.
    Ocr { id: u64 },
    /// Print the history, newest first.
    List,
    /// Delete everything except pinned items.
    Clear,
}

fn main() -> ExitCode {
    let args = Args::parse();
    let result = match args.command.unwrap_or(Cmd::Show) {
        Cmd::Show => return ui::run(),
        Cmd::Watch => watch(),
        Cmd::Store => store(),
        Cmd::Ocr { id } => ocr(id),
        Cmd::List => list(),
        Cmd::Clear => Store::default_location().clear(),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("lishkara-clipboard: {e:#}");
            ExitCode::FAILURE
        }
    }
}

/// Become `wl-paste --watch lishkara-clipboard store` for the life of the
/// session. Replacing this process (rather than starting a child) means
/// stopping the watcher stops wl-paste too.
fn watch() -> Result<()> {
    use std::os::unix::process::CommandExt;
    let me = std::env::current_exe().context("cannot find this program")?;
    let err = Command::new("wl-paste")
        .arg("--watch")
        .arg(me)
        .arg("store")
        .exec();
    Err(err).context("cannot run `wl-paste` (install the `wl-clipboard` package)")
}

fn wl_paste(args: &[&str]) -> Option<Vec<u8>> {
    let out = Command::new("wl-paste")
        .args(args)
        .stderr(Stdio::null())
        .output()
        .ok()?;
    out.status.success().then_some(out.stdout)
}

/// Save what was just copied. Called once per copy by `wl-paste --watch`,
/// with that copy's content on stdin. Using stdin (not asking again) means a
/// quick second copy can't be saved in place of the first.
fn store() -> Result<()> {
    let mut data = Vec::new();
    std::io::stdin().read_to_end(&mut data)?;
    // wl-paste says when the clipboard was cleared, or holds a password.
    if let Ok("nil" | "clear" | "sensitive") = std::env::var("CLIPBOARD_STATE").as_deref() {
        return Ok(());
    }
    let config = Config::load().unwrap_or_default();
    if !config.clipboard.enabled || data.is_empty() {
        return Ok(());
    }
    let types = String::from_utf8(wl_paste(&["--list-types"]).unwrap_or_default())?;
    let types: Vec<&str> = types.lines().map(str::trim).collect();
    if types.iter().any(|t| is_secret(t)) {
        return Ok(());
    }

    // wl-paste hands us text when there is any. Apps that copy an image
    // usually offer HTML or a link with it; then the image is what counts.
    let png = if data.starts_with(PNG_MAGIC) {
        Some(data)
    } else if types.contains(&"image/png") {
        wl_paste(&["--type", "image/png"]).filter(|d| d.starts_with(PNG_MAGIC))
    } else {
        let text = String::from_utf8_lossy(&data);
        if !text.trim().is_empty() && data.len() <= history::MAX_TEXT_BYTES {
            Store::default_location().add_text(&text, config.clipboard.max_items)?;
        }
        return Ok(());
    };
    let Some(png) = png.filter(|p| p.len() <= history::MAX_IMAGE_BYTES) else {
        return Ok(());
    };
    let ocr = config.clipboard.ocr && config.feature_enabled(feature::OCR);
    let added = Store::default_location().add_image(&png, config.clipboard.max_items, ocr)?;
    if let Added::New(id) = added
        && ocr
    {
        // Read the text in the background; the copy is saved already.
        Command::new(std::env::current_exe()?)
            .args(["ocr", &id.to_string()])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()?;
    }
    Ok(())
}

const PNG_MAGIC: &[u8] = b"\x89PNG\r\n\x1a\n";

/// Password managers mark secrets so clipboard histories skip them.
fn is_secret(mime: &str) -> bool {
    mime == "x-kde-passwordManagerHint" || mime.contains("secret")
}

/// Read the text in image `id` with lishkara-assistd and save it.
fn ocr(id: u64) -> Result<()> {
    let store = Store::default_location();
    let png = std::fs::read(store.image_path(id))?;
    let result = zbus::block_on(async {
        let conn = lishkara_client::connect().await?;
        let proxy = lishkara_client::proxy(&conn).await?;
        match proxy.ocr_words(&png).await {
            Ok(found) => anyhow::Ok(found),
            // An older lishkara-assistd without OcrWords: one box per line.
            Err(zbus::Error::MethodError(name, ..))
                if name.as_str() == "org.freedesktop.DBus.Error.UnknownMethod" =>
            {
                let (text, lines) = proxy
                    .ocr(&png)
                    .await
                    .map_err(lishkara_client::explain_error)?;
                let words = lines
                    .into_iter()
                    .enumerate()
                    .map(|(i, (t, x, y, w, h))| (t, x, y, w, h, i as u32))
                    .collect();
                Ok((text, words))
            }
            Err(e) => Err(lishkara_client::explain_error(e)),
        }
    });
    match result {
        Ok(found) => store.set_ocr(id, Ok(found)),
        Err(e) => {
            store.set_ocr(id, Err(()))?;
            Err(e)
        }
    }
}

fn list() -> Result<()> {
    let store = Store::default_location();
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)?
        .as_secs();
    for item in store.load().items {
        let what = match item.kind {
            history::Kind::Text => item.preview.chars().take(60).collect::<String>(),
            history::Kind::Image => format!(
                "[image] {}",
                item.ocr_text.chars().take(52).collect::<String>()
            ),
        };
        println!(
            "{:>4} {:>12} {}{}",
            item.id,
            history::age(item.time, now),
            if item.pinned { "★ " } else { "" },
            what.replace('\n', " ⏎ ")
        );
    }
    Ok(())
}
