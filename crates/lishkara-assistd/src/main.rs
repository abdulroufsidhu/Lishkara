// SPDX-License-Identifier: GPL-3.0-or-later
//! lishkara-assistd: the on-demand model service. See `docs/assistd.md`.

mod engines;
mod http;
mod llm;
mod ocr;

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::{Context, Result};
use lishkara_config::{Config, dbus, feature};
use zbus::fdo;

use engines::Engines;

struct Assist {
    engines: Arc<Engines>,
    config: Config,
    /// Running `Ask` jobs, so `Cancel` can stop them.
    jobs: Arc<Mutex<HashMap<String, tokio::task::AbortHandle>>>,
    next_job: AtomicU64,
}

impl Assist {
    fn require(&self, name: &str) -> fdo::Result<()> {
        if self.config.feature_enabled(name) {
            Ok(())
        } else {
            Err(fdo::Error::AccessDenied(format!(
                "feature '{name}' is disabled in {}",
                lishkara_config::config_file().display()
            )))
        }
    }
}

fn failed(e: anyhow::Error) -> fdo::Error {
    tracing::warn!("{e:#}");
    fdo::Error::Failed(format!("{e:#}"))
}

#[zbus::interface(name = "io.github.abdulroufsidhu.Lishkara.Assist1")]
impl Assist {
    /// Recognize text in a PNG image.
    #[zbus(out_args("text", "lines"))]
    async fn ocr(&self, png: Vec<u8>) -> fdo::Result<(String, Vec<ocr::Line>)> {
        self.require(feature::OCR)?;
        let engine = self.engines.ocr().await.map_err(failed)?;
        let result = tokio::task::spawn_blocking(move || engine.recognize_png(&png))
            .await
            .map_err(|e| fdo::Error::Failed(format!("OCR task crashed: {e}")))?
            .map_err(failed);
        self.engines.touch();
        result
    }

    /// Recognize text in a PNG image, with a box for every word (for Live
    /// Text: selecting text on the image). Each word is (text, x, y, width,
    /// height, line), where `line` numbers the lines in reading order.
    #[zbus(out_args("text", "words"))]
    async fn ocr_words(&self, png: Vec<u8>) -> fdo::Result<(String, Vec<ocr::Word>)> {
        self.require(feature::OCR)?;
        let engine = self.engines.ocr().await.map_err(failed)?;
        let result = tokio::task::spawn_blocking(move || engine.recognize_words(&png))
            .await
            .map_err(|e| fdo::Error::Failed(format!("OCR task crashed: {e}")))?
            .map_err(failed);
        self.engines.touch();
        result
    }

    /// Explain, summarize, translate or ask about `text`. Returns a job id at
    /// once; the answer arrives as `Output` signals, then `Finished` (stats
    /// JSON) or `Failed` (message), sent only to the caller.
    /// Options: "to" (Translate target language), "question" (for "ask").
    async fn ask(
        &self,
        action: String,
        text: String,
        options: HashMap<String, String>,
        #[zbus(header)] header: zbus::message::Header<'_>,
        #[zbus(connection)] conn: &zbus::Connection,
    ) -> fdo::Result<String> {
        self.require(feature::EXPLAIN)?;
        let action = llm::Action::parse(&action).ok_or_else(|| {
            fdo::Error::InvalidArgs(format!(
                "unknown action '{action}' (explain, summarize, translate, ask)"
            ))
        })?;
        if text.trim().is_empty() {
            return Err(fdo::Error::InvalidArgs(
                "there is no text to work with".into(),
            ));
        }
        let question = options.get("question").cloned().unwrap_or_default();
        if action == llm::Action::Ask && question.trim().is_empty() {
            return Err(fdo::Error::InvalidArgs(
                "\"ask\" needs a question option".into(),
            ));
        }
        let req = llm::Request {
            action,
            text,
            to: options
                .get("to")
                .filter(|t| !t.trim().is_empty())
                .cloned()
                .unwrap_or_else(|| self.config.llm.translate_to.clone()),
            question,
        };
        let caller = header
            .sender()
            .map(|s| s.to_owned())
            .ok_or_else(|| fdo::Error::Failed("message without sender".into()))?;
        let job = format!("j{}", self.next_job.fetch_add(1, Ordering::Relaxed));

        let (engines, jobs, conn, id) = (
            self.engines.clone(),
            self.jobs.clone(),
            conn.clone(),
            job.clone(),
        );
        let task = tokio::spawn(async move {
            let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<String>();
            // Forward answer pieces as they come, in order.
            let forward = {
                let (conn, caller, id) = (conn.clone(), caller.clone(), id.clone());
                tokio::spawn(async move {
                    while let Some(piece) = rx.recv().await {
                        send(&conn, &caller, "Output", &id, &piece).await;
                    }
                })
            };
            let result = engines.generate(req, tx).await;
            let _ = forward.await;
            match result {
                Ok(stats) => send(&conn, &caller, "Finished", &id, &stats.to_string()).await,
                Err(e) => {
                    tracing::warn!("job {id}: {e:#}");
                    send(&conn, &caller, "Failed", &id, &format!("{e:#}")).await;
                }
            }
            jobs.lock().expect("not poisoned").remove(&id);
        });
        self.jobs
            .lock()
            .expect("not poisoned")
            .insert(job.clone(), task.abort_handle());
        Ok(job)
    }

    /// Stop a running `Ask` job. Returns false if it already ended.
    async fn cancel(&self, job: String) -> bool {
        match self.jobs.lock().expect("not poisoned").remove(&job) {
            Some(handle) => {
                handle.abort();
                tracing::info!("job {job} cancelled");
                true
            }
            None => false,
        }
    }

    /// Measure each text model's speed on this machine (JSON result).
    async fn calibrate(&self) -> fdo::Result<String> {
        self.require(feature::EXPLAIN)?;
        let v = self.engines.calibrate().await.map_err(failed)?;
        Ok(v.to_string())
    }

    /// Start loading a feature's engine in the background; returns at once.
    async fn prepare(&self, feature: String) -> fdo::Result<()> {
        self.require(&feature)?;
        let engines = self.engines.clone();
        match feature.as_str() {
            feature::OCR => {
                tokio::spawn(async move {
                    if let Err(e) = engines.ocr().await {
                        tracing::warn!("prepare ocr: {e:#}");
                    }
                });
                Ok(())
            }
            feature::EXPLAIN => {
                tokio::spawn(async move {
                    if let Err(e) = engines.prepare_llm().await {
                        tracing::warn!("prepare explain: {e:#}");
                    }
                });
                Ok(())
            }
            other => Err(fdo::Error::NotSupported(format!(
                "feature '{other}' is not available yet"
            ))),
        }
    }

    /// Unload a feature's engine now ("all" for everything).
    async fn unload(&self, feature: String) -> bool {
        self.engines.unload(&feature).await
    }

    /// JSON status: loaded engines, idle timers, memory.
    async fn status(&self) -> String {
        let mut v = self.engines.status().await;
        v["features"] = serde_json::json!({
            "intelligence": self.config.intelligence.enabled,
            "ocr": self.config.feature_enabled(feature::OCR),
            "explain": self.config.feature_enabled(feature::EXPLAIN),
        });
        v.to_string()
    }

    /// A piece of an answer (unicast to the caller of `Ask`).
    #[zbus(signal)]
    async fn output(
        emitter: &zbus::object_server::SignalEmitter<'_>,
        job: &str,
        text: &str,
    ) -> zbus::Result<()>;

    /// An answer is complete; `stats` is JSON.
    #[zbus(signal)]
    async fn finished(
        emitter: &zbus::object_server::SignalEmitter<'_>,
        job: &str,
        stats: &str,
    ) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn failed(
        emitter: &zbus::object_server::SignalEmitter<'_>,
        job: &str,
        message: &str,
    ) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn engine_state_changed(
        emitter: &zbus::object_server::SignalEmitter<'_>,
        feature: &str,
        state: &str,
    ) -> zbus::Result<()>;
}

fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "lishkara_assistd=info".into()),
        )
        .with_target(false)
        .init();

    let config = Config::load()?;
    let hw = lishkara_hwprobe::probe();
    let threads = match config.assist.threads {
        0 => hw.default_threads(),
        n => n,
    };
    // Must happen before any thread exists: the inference thread pool reads
    // it once, on first use.
    // SAFETY: single-threaded at this point (no runtime started yet).
    unsafe { std::env::set_var("RTEN_NUM_THREADS", threads.to_string()) };
    tracing::info!(threads, tier = hw.tier().as_str(), "starting");

    let tier = lishkara_hwprobe::Tier::parse(&config.hardware.tier).unwrap_or_else(|| hw.tier());
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?
        .block_on(run(config, tier, threads))
}

async fn run(config: Config, tier: lishkara_hwprobe::Tier, threads: usize) -> Result<()> {
    let engines = Arc::new(Engines::new(config.clone(), tier, threads));
    let assist = Assist {
        engines: engines.clone(),
        config,
        jobs: Arc::default(),
        next_job: AtomicU64::new(1),
    };
    let conn = zbus::connection::Builder::session()
        .name(dbus::BUS_NAME)
        .serve_at(dbus::OBJECT_PATH, assist)
        .build()
        .await
        .context("cannot claim the D-Bus name (is another lishkara-assistd running?)")?;
    engines.set_connection(conn.clone());
    tracing::info!(name = dbus::BUS_NAME, "ready");

    let mut tick = tokio::time::interval(Duration::from_secs(15));
    let mut term = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())?;
    loop {
        tokio::select! {
            _ = tick.tick() => {
                if engines.sweep().await {
                    tracing::info!("idle; exiting");
                    break;
                }
            }
            _ = term.recv() => break,
            _ = tokio::signal::ctrl_c() => break,
        }
    }
    engines.unload("all").await;
    Ok(())
}

/// Send a job event to the caller only (unicast signal).
async fn send(
    conn: &zbus::Connection,
    to: &zbus::names::UniqueName<'_>,
    member: &str,
    job: &str,
    payload: &str,
) {
    if let Err(e) = conn
        .emit_signal(
            Some(to),
            dbus::OBJECT_PATH,
            dbus::INTERFACE,
            member,
            &(job, payload),
        )
        .await
    {
        tracing::debug!("cannot send {member} for {job}: {e}");
    }
}
