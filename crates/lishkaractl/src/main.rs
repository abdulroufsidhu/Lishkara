// SPDX-License-Identifier: GPL-3.0-or-later
//! lishkaractl: command-line client for Lishkara. Bind `lishkaractl ocr` to a hotkey.

use std::collections::HashMap;
use std::io::{IsTerminal, Read, Write};
use std::path::PathBuf;
use std::time::Instant;

use anyhow::{Context, Result, bail};
use clap::{Args, Parser, Subcommand};
use lishkara_client::{Event, action, explain_error};
use lishkara_config::{Config, feature, paths};
use lishkara_models::{Catalog, DownloadPolicy};

#[derive(Parser)]
#[command(
    name = "lishkaractl",
    version,
    about = "Control Lishkara's on-device intelligence"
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
    /// Print the words in a PNG image and where they are, one per line:
    /// x, y, width, height, line number and text, separated by tabs (pixels,
    /// reading order). Used by the image viewer's Live Text. FILE "-" reads
    /// the image from stdin.
    Words { file: PathBuf },
    /// Enhance a photo on this machine and write it as PNG. Used by the
    /// image viewer's Enhance. FILE "-" reads the image from stdin.
    Enhance {
        #[arg(value_enum)]
        mode: EnhanceMode,
        file: PathBuf,
        /// Where to write the PNG ("-": stdout).
        #[arg(short, long, default_value = "-")]
        output: PathBuf,
        /// For upscale: 2 or 4 times bigger.
        #[arg(long, default_value_t = 2)]
        scale: u32,
        /// Print "progress 0.42" lines on stderr while working (for apps).
        #[arg(long)]
        progress: bool,
        /// For erase: a picture the same size, white where to erase.
        #[arg(long)]
        mask: Option<PathBuf>,
    },
    /// Explain text in plain words (what it means, what to do).
    Explain(Input),
    /// Summarize text in a few bullet points.
    Summarize(Input),
    /// Translate text (default language: [llm] translate_to).
    Translate {
        /// Target language, e.g. "Urdu" or "German".
        #[arg(long)]
        to: Option<String>,
        #[command(flatten)]
        input: Input,
    },
    /// Ask a question about text.
    Ask {
        question: String,
        #[command(flatten)]
        input: Input,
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

/// Where the text comes from. Default: standard input.
#[derive(Args)]
struct Input {
    /// Use this text.
    #[arg(long, group = "source")]
    text: Option<String>,
    /// Read a text file, or OCR an image file (.png).
    #[arg(long, group = "source")]
    file: Option<PathBuf>,
    /// Use the clipboard.
    #[arg(long, group = "source")]
    clipboard: bool,
    /// Use the currently selected (highlighted) text.
    #[arg(long, group = "source")]
    selection: bool,
    /// Select a screen region and read its text (OCR).
    #[arg(long, group = "source")]
    region: bool,
    /// Print timing and model details to stderr.
    #[arg(short, long)]
    verbose: bool,
}

#[derive(Clone, Copy, clap::ValueEnum)]
enum EnhanceMode {
    /// Fix dark, flat or washed-out photos (no model).
    Auto,
    /// Make it bigger and sharper, and remove noise (AI, Real-ESRGAN).
    Upscale,
    /// Same size, with noise and JPEG blocks removed (AI, Real-ESRGAN).
    Clean,
    /// The main person or thing alone, transparent around it (AI, U²-Netp).
    Cutout,
    /// Blur everything but the main person or thing (AI, U²-Netp).
    Blur,
    /// Fill in the area painted white in --mask (AI, MI-GAN).
    Erase,
}

#[derive(Subcommand)]
enum ModelsCmd {
    /// List catalog models and whether they're installed.
    List,
    /// Download and verify the models a feature needs on this machine
    /// (e.g. `explain`), or one model by id.
    Install { target: String },
    /// Install from local files (checksum-verified), e.g. models you already
    /// downloaded. The catalog entry is found from the file name or size.
    Import {
        #[arg(required = true)]
        files: Vec<PathBuf>,
    },
    /// Delete the downloaded files for a feature or model id.
    Remove { target: String },
    /// Download models for every enabled feature that are still missing.
    /// Used by the scheduled `lishkara-models-sync` timer.
    Sync {
        /// Also download on metered connections.
        #[arg(long)]
        force: bool,
    },
    /// Measure how fast each text model runs on this machine.
    Calibrate,
}

fn main() {
    let cli = Cli::parse();
    if let Err(e) = run(cli) {
        eprintln!("lishkaractl: {e:#}");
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
        Cmd::Words { file } => cmd_words(&file),
        Cmd::Enhance {
            mode,
            file,
            output,
            scale,
            progress,
            mask,
        } => cmd_enhance(mode, &file, &output, scale, progress, mask.as_deref()),
        Cmd::Explain(input) => cmd_ask(action::EXPLAIN, input, HashMap::new()),
        Cmd::Summarize(input) => cmd_ask(action::SUMMARIZE, input, HashMap::new()),
        Cmd::Translate { to, input } => {
            let mut opts = HashMap::new();
            if let Some(to) = to {
                opts.insert("to", to);
            }
            cmd_ask(action::TRANSLATE, input, opts)
        }
        Cmd::Ask { question, input } => {
            cmd_ask(action::ASK, input, HashMap::from([("question", question)]))
        }
        Cmd::Status => {
            let json = zbus::block_on(async {
                let conn = lishkara_client::connect().await?;
                lishkara_client::proxy(&conn)
                    .await?
                    .status()
                    .await
                    .map_err(explain_error)
            })?;
            let v: serde_json::Value = serde_json::from_str(&json)?;
            println!("{}", serde_json::to_string_pretty(&v)?);
            Ok(())
        }
        Cmd::Prepare { feature } => zbus::block_on(async {
            let conn = lishkara_client::connect().await?;
            lishkara_client::proxy(&conn)
                .await?
                .prepare(&feature)
                .await
                .map_err(explain_error)
        }),
        Cmd::Unload { feature } => {
            let any = zbus::block_on(async {
                let conn = lishkara_client::connect().await?;
                lishkara_client::proxy(&conn)
                    .await?
                    .unload(&feature)
                    .await
                    .map_err(explain_error)
            })?;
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

fn cmd_enhance(
    mode: EnhanceMode,
    file: &std::path::Path,
    output: &std::path::Path,
    scale: u32,
    progress: bool,
    mask: Option<&std::path::Path>,
) -> Result<()> {
    let bytes = if file.as_os_str() == "-" {
        let mut buf = Vec::new();
        std::io::stdin().read_to_end(&mut buf)?;
        buf
    } else {
        std::fs::read(file).with_context(|| format!("cannot read {}", file.display()))?
    };
    let img = lishkara_enhance::load(&bytes)?;
    let catalog = lishkara_models::Catalog::builtin();
    let model_path = |engine: &str, role: &str| -> Result<std::path::PathBuf> {
        let model = catalog
            .by_role(engine, role)
            .with_context(|| format!("the catalog has no {engine} model"))?;
        if !model.is_installed() {
            bail!(
                "the {} model isn't installed: lishkaractl models install {}",
                model.display_name(),
                model.id
            );
        }
        Ok(model.path())
    };
    let png = match mode {
        EnhanceMode::Erase => {
            let mask = mask.context("erase needs --mask (white where to erase)")?;
            let bytes = std::fs::read(mask)
                .with_context(|| format!("cannot read the mask {}", mask.display()))?;
            let mask = lishkara_enhance::load_mask(&bytes)?;
            let eraser = lishkara_enhance::Eraser::load(&model_path("migan", "erase")?)?;
            lishkara_enhance::png(&eraser.erase(&img, &mask)?)?
        }
        EnhanceMode::Cutout | EnhanceMode::Blur => {
            let segmenter = lishkara_enhance::Segmenter::load(&model_path("u2net", "subject")?)?;
            let mask = segmenter.mask(&img)?;
            if !lishkara_enhance::found(&mask) {
                bail!("no clear subject found in this picture");
            }
            if matches!(mode, EnhanceMode::Cutout) {
                lishkara_enhance::png(&lishkara_enhance::cutout(&img, &mask))?
            } else {
                lishkara_enhance::png(&lishkara_enhance::blur_background(&img, &mask))?
            }
        }
        _ => lishkara_enhance::png(&enhance_rgb(mode, &img, scale, progress, &model_path)?)?,
    };
    if output.as_os_str() == "-" {
        std::io::stdout().lock().write_all(&png)?;
    } else {
        std::fs::write(output, png)
            .with_context(|| format!("cannot write {}", output.display()))?;
    }
    Ok(())
}

/// Auto fix, clean up and upscale: a new RGB picture.
fn enhance_rgb(
    mode: EnhanceMode,
    img: &lishkara_enhance::RgbImage,
    scale: u32,
    progress: bool,
    model_path: &dyn Fn(&str, &str) -> Result<std::path::PathBuf>,
) -> Result<lishkara_enhance::RgbImage> {
    Ok(match mode {
        EnhanceMode::Auto => lishkara_enhance::auto(img),
        EnhanceMode::Upscale | EnhanceMode::Clean => {
            let scale = if matches!(mode, EnhanceMode::Clean) {
                1
            } else {
                scale
            };
            let report = |done: f32| {
                if progress {
                    eprintln!("progress {done:.3}");
                }
            };
            lishkara_enhance::Upscaler::load(&model_path("esrgan", "upscale")?)?
                .upscale(img, scale, report)?
        }
        EnhanceMode::Cutout | EnhanceMode::Blur | EnhanceMode::Erase => {
            unreachable!("handled by cmd_enhance")
        }
    })
}

fn cmd_words(file: &std::path::Path) -> Result<()> {
    if !Config::load()?.feature_enabled(feature::OCR) {
        bail!("OCR is turned off in {}", paths::config_file().display());
    }
    let png = if file.as_os_str() == "-" {
        let mut buf = Vec::new();
        std::io::stdin().read_to_end(&mut buf)?;
        buf
    } else {
        std::fs::read(file).with_context(|| format!("cannot read {}", file.display()))?
    };
    let (_, words) = zbus::block_on(async {
        let conn = lishkara_client::connect().await?;
        lishkara_client::proxy(&conn)
            .await?
            .ocr_words(&png)
            .await
            .map_err(explain_error)
    })?;
    let mut out = std::io::stdout().lock();
    for (text, x, y, w, h, line) in words {
        let text = text.replace(['\t', '\n', '\r'], " ");
        writeln!(out, "{x}\t{y}\t{w}\t{h}\t{line}\t{text}")?;
    }
    Ok(())
}

fn cmd_ocr(file: Option<PathBuf>, print: bool, no_copy: bool) -> Result<()> {
    let config = Config::load()?;
    if !config.feature_enabled(feature::OCR) {
        bail!("OCR is turned off in {}", paths::config_file().display());
    }
    let interactive = file.is_none();
    let png = match &file {
        Some(path) => {
            Some(std::fs::read(path).with_context(|| format!("cannot read {}", path.display()))?)
        }
        None => None,
    };
    let Some(text) = ocr(png, std::io::stderr().is_terminal())? else {
        return Ok(()); // selection cancelled
    };
    if print || !interactive {
        println!("{text}");
    }
    if interactive && !no_copy {
        if text.is_empty() {
            if config.ocr.notify {
                lishkara_client::notify("No text found", "Nothing was copied.", "edit-copy");
            }
        } else {
            lishkara_client::copy_to_clipboard(&text)?;
            if config.ocr.notify {
                let n = text.lines().count();
                let preview: String = text.chars().take(120).collect();
                lishkara_client::notify(
                    &format!("Copied {n} line{}", if n == 1 { "" } else { "s" }),
                    &preview,
                    "edit-copy",
                );
            }
        }
    }
    Ok(())
}

/// OCR an image, or a region the user selects when `png` is None.
/// Returns None if the selection was cancelled.
fn ocr(png: Option<Vec<u8>>, verbose: bool) -> Result<Option<String>> {
    zbus::block_on(async {
        let conn = lishkara_client::connect().await?;
        let p = lishkara_client::proxy(&conn).await?;
        let png = match png {
            Some(png) => png,
            None => {
                // Start loading the model while the user is still selecting.
                p.prepare(feature::OCR).await.map_err(explain_error)?;
                match lishkara_client::capture_region()? {
                    Some(png) => png,
                    None => return Ok(None),
                }
            }
        };
        let t = Instant::now();
        let (text, lines) = p.ocr(&png).await.map_err(explain_error)?;
        if verbose {
            eprintln!("{} lines in {} ms", lines.len(), t.elapsed().as_millis());
        }
        Ok(Some(text))
    })
}

fn read_input(input: &Input) -> Result<Option<String>> {
    if let Some(t) = &input.text {
        return Ok(Some(t.clone()));
    }
    if input.clipboard {
        return Ok(Some(lishkara_client::paste(false)?));
    }
    if input.selection {
        return Ok(Some(lishkara_client::paste(true)?));
    }
    if input.region {
        // Load the text model while the user selects and OCR runs.
        let _ = zbus::block_on(async {
            let conn = lishkara_client::connect().await?;
            lishkara_client::proxy(&conn)
                .await?
                .prepare(feature::EXPLAIN)
                .await?;
            anyhow::Ok(())
        });
        return ocr(None, input.verbose);
    }
    if let Some(path) = &input.file {
        let bytes =
            std::fs::read(path).with_context(|| format!("cannot read {}", path.display()))?;
        if bytes.starts_with(b"\x89PNG") {
            return ocr(Some(bytes), input.verbose);
        }
        return Ok(Some(String::from_utf8_lossy(&bytes).into_owned()));
    }
    if std::io::stdin().is_terminal() {
        bail!(
            "no input: pipe text in, or use --text, --file, --clipboard, --selection or --region"
        );
    }
    let mut s = String::new();
    std::io::stdin().read_to_string(&mut s)?;
    Ok(Some(s))
}

fn cmd_ask(action: &str, input: Input, options: HashMap<&str, String>) -> Result<()> {
    let Some(text) = read_input(&input)? else {
        return Ok(()); // selection cancelled
    };
    if text.trim().is_empty() {
        bail!("the input is empty");
    }
    let opts: HashMap<&str, &str> = options.iter().map(|(k, v)| (*k, v.as_str())).collect();
    zbus::block_on(async {
        let conn = lishkara_client::connect().await?;
        let mut answer = lishkara_client::ask(&conn, action, &text, &opts).await?;
        let mut stdout = std::io::stdout();
        let mut ends_with_newline = true;
        while let Some(event) = answer.next().await {
            match event {
                Event::Output(piece) => {
                    stdout.write_all(piece.as_bytes())?;
                    stdout.flush()?;
                    ends_with_newline = piece.ends_with('\n');
                }
                Event::Finished(stats) => {
                    if !ends_with_newline {
                        println!();
                    }
                    if input.verbose {
                        eprintln!("\n{}", lishkara_client::describe_stats(&stats));
                    }
                    return Ok(());
                }
                Event::Failed(msg) => bail!("{msg}"),
            }
        }
        bail!("lost the connection to lishkara-assistd")
    })
}

fn tier(config: &Config) -> lishkara_hwprobe::Tier {
    lishkara_hwprobe::Tier::parse(&config.hardware.tier)
        .unwrap_or_else(|| lishkara_hwprobe::probe().tier())
}

/// A feature name means "what this machine needs for it"; anything else is a model id.
fn targets<'a>(
    catalog: &'a Catalog,
    target: &str,
    tier: lishkara_hwprobe::Tier,
) -> Vec<&'a lishkara_models::Model> {
    if catalog.models.iter().any(|m| m.feature == target) {
        catalog.recommended(target, tier)
    } else {
        catalog.select(target)
    }
}

fn download(models: &[&lishkara_models::Model]) -> Result<()> {
    let policy = DownloadPolicy::default();
    let dir = paths::models_dir();
    let tty = std::io::stderr().is_terminal();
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
            // On a terminal: one updating line. In logs: every 10%.
            if pct != last_pct && (tty || pct.is_multiple_of(10)) {
                last_pct = pct;
                eprint!(
                    "{}{:<16} {:>3}%  {:.1}/{:.1} MB{}",
                    if tty { "\r" } else { "" },
                    m.id,
                    pct,
                    done as f64 / 1e6,
                    total as f64 / 1e6,
                    if tty { "" } else { "\n" }
                );
            }
        };
        let path = lishkara_models::install(m, &dir, &policy, &mut progress)?;
        eprintln!("\r{:<16} done   {}", m.id, path.display());
    }
    Ok(())
}

fn cmd_models(action: ModelsCmd) -> Result<()> {
    let catalog = Catalog::builtin();
    let dir = paths::models_dir();
    let config = Config::load()?;
    let tier = tier(&config);
    match action {
        ModelsCmd::List => {
            println!(
                "{:<17} {:<22} {:<8} {:>8}  {:<10} LICENSE",
                "ID", "NAME", "FEATURE", "SIZE", "STATE"
            );
            for m in &catalog.models {
                let state = if m.is_installed() {
                    "installed"
                } else if m.optional {
                    "optional"
                } else if !m.suits(tier) {
                    "too big"
                } else {
                    "-"
                };
                println!(
                    "{:<17} {:<22} {:<8} {:>6.0}MB  {:<10} {}",
                    m.id,
                    m.display_name(),
                    m.feature,
                    m.size_bytes as f64 / 1e6,
                    state,
                    m.license
                );
            }
            println!(
                "\nThis machine: tier {}. Models directory: {}",
                tier.as_str(),
                dir.display()
            );
        }
        ModelsCmd::Install { target } => {
            let models = targets(&catalog, &target, tier);
            if models.is_empty() {
                bail!(
                    "no model or feature named '{target}', or none suits this machine (see `lishkaractl models list`)"
                );
            }
            download(&models)?;
        }
        ModelsCmd::Import { files } => {
            for f in files {
                let m = catalog
                    .identify(&f)
                    .with_context(|| format!("{} doesn't match any catalog model", f.display()))?;
                eprint!("{:<16} verifying…", m.id);
                let path = lishkara_models::import(m, &f, &dir)?;
                eprintln!("\r{:<16} imported  {}", m.id, path.display());
            }
        }
        ModelsCmd::Remove { target } => {
            let models = catalog.select(&target);
            if models.is_empty() {
                bail!("no model or feature named '{target}'");
            }
            for m in models {
                let removed = lishkara_models::remove(m, &dir)?;
                println!(
                    "{:<16} {}",
                    m.id,
                    if removed { "removed" } else { "not installed" }
                );
            }
        }
        ModelsCmd::Sync { force } => {
            if !force && lishkara_client::network_is_metered() {
                eprintln!("lishkaractl: metered connection; skipping downloads (use --force)");
                return Ok(());
            }
            let missing: Vec<_> = [feature::OCR, feature::ENHANCE, feature::EXPLAIN]
                .into_iter()
                .filter(|f| config.feature_enabled(f))
                .flat_map(|f| catalog.recommended(f, tier))
                .filter(|m| !m.is_installed())
                .collect();
            if missing.is_empty() {
                eprintln!("All models for enabled features are installed.");
            }
            download(&missing)?;
        }
        ModelsCmd::Calibrate => {
            eprintln!("Measuring each text model (about 10–30 s)…");
            let json = zbus::block_on(async {
                let conn = lishkara_client::connect().await?;
                lishkara_client::proxy(&conn)
                    .await?
                    .calibrate()
                    .await
                    .map_err(explain_error)
            })?;
            let v: serde_json::Value = serde_json::from_str(&json)?;
            for (id, r) in v.as_object().into_iter().flatten() {
                match r.get("skipped") {
                    Some(why) => println!("{id:<16} skipped: {}", why.as_str().unwrap_or("")),
                    None => println!(
                        "{id:<16} reads {:>5.0} tok/s   writes {:>4.1} tok/s   loads in {} ms",
                        r["read_per_second"].as_f64().unwrap_or(0.0),
                        r["write_per_second"].as_f64().unwrap_or(0.0),
                        r["load_ms"]
                    ),
                }
            }
        }
    }
    Ok(())
}
