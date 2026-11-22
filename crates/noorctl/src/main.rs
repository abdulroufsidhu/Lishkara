// SPDX-License-Identifier: GPL-3.0-or-later
//! noorctl: command-line client for Noor. Bind `noorctl ocr` to a hotkey.

use std::io::{IsTerminal, Write};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::Instant;

use anyhow::{Context, Result, bail};
use clap::{Parser, Subcommand};
use noor_config::{Config, feature, paths};
use noor_models::{Catalog, DownloadPolicy};

#[zbus::proxy(
    interface = "io.github.abdulroufsidhu.Noor.Assist1",
    default_service = "io.github.abdulroufsidhu.Noor.Assist",
    default_path = "/io/github/abdulroufsidhu/Noor/Assist"
)]
trait Assist {
    fn ocr(&self, png: &[u8]) -> zbus::Result<(String, Vec<(String, i32, i32, i32, i32)>)>;
    fn prepare(&self, feature: &str) -> zbus::Result<()>;
    fn unload(&self, feature: &str) -> zbus::Result<bool>;
    fn status(&self) -> zbus::Result<String>;
}

#[derive(Parser)]
#[command(
    name = "noorctl",
    version,
    about = "Control Noor's on-device intelligence"
)]
struct Cli {
    #[command(subcommand)]
    command: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Select a screen region and copy the text in it to the clipboard.
    Ocr {
        /// OCR this PNG file instead of selecting a region (no clipboard).
        #[arg(long)]
        file: Option<PathBuf>,
        /// Print the recognized text to stdout.
        #[arg(long)]
        print: bool,
        /// Don't copy to the clipboard.
        #[arg(long)]
        no_copy: bool,
    },
    /// Show what assistd has loaded.
    Status,
    /// Start loading a feature's model in the background.
    Prepare { feature: String },
    /// Unload a feature's model now ("all" for everything).
    Unload { feature: String },
    /// Manage downloaded models.
    Models {
        #[command(subcommand)]
        action: ModelsCmd,
    },
}

#[derive(Subcommand)]
enum ModelsCmd {
    /// List catalog models and whether they're installed.
    List,
    /// Download and verify models for a feature (e.g. `ocr`) or a model id.
    Install { target: String },
    /// Delete the downloaded files for a feature or model id.
    Remove { target: String },
}

fn main() {
    let cli = Cli::parse();
    if let Err(e) = run(cli) {
        eprintln!("noorctl: {e:#}");
        std::process::exit(1);
    }
}

fn run(cli: Cli) -> Result<()> {
    match cli.command {
        Cmd::Ocr {
            file,
            print,
            no_copy,
        } => cmd_ocr(file, print, no_copy),
        Cmd::Status => {
            let json = zbus::block_on(async { proxy().await?.status().await.map_err(explain) })?;
            let v: serde_json::Value = serde_json::from_str(&json)?;
            println!("{}", serde_json::to_string_pretty(&v)?);
            Ok(())
        }
        Cmd::Prepare { feature } => {
            zbus::block_on(async { proxy().await?.prepare(&feature).await.map_err(explain) })
        }
        Cmd::Unload { feature } => {
            let any =
                zbus::block_on(async { proxy().await?.unload(&feature).await.map_err(explain) })?;
            println!(
                "{}",
                if any {
                    "unloaded"
                } else {
                    "nothing was loaded"
                }
            );
            Ok(())
        }
        Cmd::Models { action } => cmd_models(action),
    }
}

async fn proxy() -> Result<AssistProxy<'static>> {
    let conn = zbus::Connection::session()
        .await
        .context("cannot connect to the session D-Bus")?;
    Ok(AssistProxy::new(&conn).await?)
}

/// Turn common D-Bus failures into actionable messages.
fn explain(e: zbus::Error) -> anyhow::Error {
    let msg = e.to_string();
    if msg.contains("ServiceUnknown") || msg.contains("NameHasNoOwner") {
        anyhow::anyhow!(
            "noor-assistd is not running and not installed for D-Bus activation.\n\
             Start it with `noor-assistd`, or install it with scripts/install-user.sh"
        )
    } else {
        anyhow::anyhow!(msg)
    }
}

fn cmd_ocr(file: Option<PathBuf>, print: bool, no_copy: bool) -> Result<()> {
    let config = Config::load()?;
    if !config.feature_enabled(feature::OCR) {
        bail!("OCR is turned off in {}", paths::config_file().display());
    }
    let interactive = file.is_none();

    let text = zbus::block_on(async {
        let p = proxy().await?;
        let png = match &file {
            Some(path) => {
                std::fs::read(path).with_context(|| format!("cannot read {}", path.display()))?
            }
            None => {
                // Start loading the model while the user is still selecting.
                p.prepare(feature::OCR).await.map_err(explain)?;
                match capture_region()? {
                    Some(png) => png,
                    None => return Ok(None), // selection cancelled
                }
            }
        };
        let t = Instant::now();
        let (text, lines) = p.ocr(&png).await.map_err(explain)?;
        if std::io::stderr().is_terminal() {
            eprintln!("{} lines in {} ms", lines.len(), t.elapsed().as_millis());
        }
        Ok::<_, anyhow::Error>(Some(text))
    })?;

    let Some(text) = text else { return Ok(()) };
    if print || !interactive {
        println!("{text}");
    }
    if interactive && !no_copy {
        if text.is_empty() {
            notify(&config, "No text found", "Nothing was copied.");
        } else {
            copy_to_clipboard(&text)?;
            let n = text.lines().count();
            let preview: String = text.chars().take(120).collect();
            notify(
                &config,
                &format!("Copied {n} line{}", if n == 1 { "" } else { "s" }),
                &preview,
            );
        }
    }
    Ok(())
}

/// Let the user drag a region (slurp), then capture it as PNG (grim).
/// Returns None if the selection was cancelled. The image is never written
/// to disk.
fn capture_region() -> Result<Option<Vec<u8>>> {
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

fn copy_to_clipboard(text: &str) -> Result<()> {
    let mut child = Command::new("wl-copy")
        .stdin(Stdio::piped())
        .spawn()
        .context("cannot run `wl-copy` (install the `wl-clipboard` package)")?;
    child
        .stdin
        .take()
        .expect("piped")
        .write_all(text.as_bytes())?;
    let status = child.wait()?;
    if !status.success() {
        bail!("wl-copy failed");
    }
    Ok(())
}

fn notify(config: &Config, summary: &str, body: &str) {
    if !config.ocr.notify {
        return;
    }
    // Best effort: a missing notification daemon must not fail the copy.
    let _ = Command::new("notify-send")
        .args([
            "--app-name=Noor",
            "--icon=edit-copy",
            "--expire-time=3000",
            summary,
            body,
        ])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

fn cmd_models(action: ModelsCmd) -> Result<()> {
    let catalog = Catalog::builtin();
    let dir = paths::models_dir();
    match action {
        ModelsCmd::List => {
            println!(
                "{:<20} {:<8} {:>9}  {:<10} LICENSE",
                "ID", "FEATURE", "SIZE", "STATE"
            );
            for m in &catalog.models {
                let state = if m.is_installed() { "installed" } else { "-" };
                println!(
                    "{:<20} {:<8} {:>7.1}MB  {:<10} {}",
                    m.id,
                    m.feature,
                    m.size_bytes as f64 / 1e6,
                    state,
                    m.license
                );
            }
            println!("\nModels directory: {}", dir.display());
        }
        ModelsCmd::Install { target } => {
            let models = catalog.select(&target);
            if models.is_empty() {
                bail!("no model or feature named '{target}' (see `noorctl models list`)");
            }
            let policy = DownloadPolicy::default();
            for m in models {
                if m.gated {
                    bail!(
                        "{} requires accepting its license terms first (not supported yet)",
                        m.id
                    );
                }
                let mut last_pct = u64::MAX;
                let mut progress = |done: u64, total: u64| {
                    let pct = done * 100 / total.max(1);
                    if pct != last_pct {
                        last_pct = pct;
                        eprint!(
                            "\r{:<20} {:>3}%  {:.1}/{:.1} MB",
                            m.id,
                            pct,
                            done as f64 / 1e6,
                            total as f64 / 1e6
                        );
                    }
                };
                let path = noor_models::install(m, &dir, &policy, &mut progress)?;
                eprintln!("\r{:<20} done   {}", m.id, path.display());
            }
        }
        ModelsCmd::Remove { target } => {
            let models = catalog.select(&target);
            if models.is_empty() {
                bail!("no model or feature named '{target}'");
            }
            for m in models {
                let removed = noor_models::remove(m, &dir)?;
                println!(
                    "{:<20} {}",
                    m.id,
                    if removed { "removed" } else { "not installed" }
                );
            }
        }
    }
    Ok(())
}
