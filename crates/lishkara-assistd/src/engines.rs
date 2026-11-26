// SPDX-License-Identifier: GPL-3.0-or-later
//! Engine slots: lazy loading, idle unloading and state signals.
//!
//! Each feature has one slot. Loading happens while holding the slot's lock,
//! so concurrent requests wait for the first load instead of starting their own.

use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, anyhow};
use lishkara_config::{Config, dbus, feature};
use lishkara_hwprobe::Tier;
use lishkara_models::{Catalog, Model};
use serde_json::{Value, json};
use tokio::sync::{Mutex, mpsc};

use crate::llm::{self, Piece, Server, Speeds};
use crate::ocr::Ocr;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Loading,
    Ready,
    Unloaded,
    Error,
}

impl State {
    pub fn as_str(self) -> &'static str {
        match self {
            State::Loading => "loading",
            State::Ready => "ready",
            State::Unloaded => "unloaded",
            State::Error => "error",
        }
    }
}

struct Slot<T> {
    engine: Option<Arc<T>>,
    last_used: Instant,
}

impl<T> Default for Slot<T> {
    fn default() -> Self {
        Self {
            engine: None,
            last_used: Instant::now(),
        }
    }
}

/// The text model slot. Unlike OCR the engine isn't shared: a request holds
/// the lock while it generates, so requests run one after another (the
/// server has a single slot) and a busy slot is never swept as idle.
struct LlmSlot {
    server: Option<Server>,
    last_used: Instant,
}

pub struct Engines {
    ocr: Mutex<Slot<Ocr>>,
    llm: Mutex<LlmSlot>,
    speeds: std::sync::Mutex<Speeds>,
    config: Config,
    tier: Tier,
    threads: usize,
    catalog: Catalog,
    /// Last request of any kind (for the process exit timer).
    last_activity: std::sync::Mutex<Instant>,
    conn: std::sync::OnceLock<zbus::Connection>,
    pub engine_idle: Duration,
    pub exit_idle: Duration,
}

impl Engines {
    pub fn new(config: Config, tier: Tier, threads: usize) -> Self {
        let engine_idle = Duration::from_secs(config.assist.engine_idle_seconds);
        let exit_idle = Duration::from_secs(config.assist.exit_idle_seconds);
        Self {
            ocr: Mutex::default(),
            llm: Mutex::new(LlmSlot {
                server: None,
                last_used: Instant::now(),
            }),
            speeds: std::sync::Mutex::new(Speeds::load()),
            config,
            tier,
            threads,
            catalog: Catalog::builtin(),
            last_activity: std::sync::Mutex::new(Instant::now()),
            conn: std::sync::OnceLock::new(),
            engine_idle,
            exit_idle,
        }
    }

    pub fn set_connection(&self, conn: zbus::Connection) {
        let _ = self.conn.set(conn);
    }

    pub fn touch(&self) {
        *self.last_activity.lock().expect("not poisoned") = Instant::now();
    }

    fn idle_for(&self) -> Duration {
        self.last_activity.lock().expect("not poisoned").elapsed()
    }

    async fn emit(&self, feature: &str, state: State) {
        tracing::debug!(feature, state = state.as_str(), "engine state");
        if let Some(conn) = self.conn.get()
            && let Err(e) = conn
                .emit_signal(
                    None::<&str>,
                    dbus::OBJECT_PATH,
                    dbus::INTERFACE,
                    "EngineStateChanged",
                    &(feature, state.as_str()),
                )
                .await
        {
            tracing::warn!("cannot emit EngineStateChanged: {e}");
        }
    }

    /// Get the OCR engine, loading it first if needed.
    pub async fn ocr(&self) -> Result<Arc<Ocr>> {
        self.touch();
        let mut slot = self.ocr.lock().await;
        slot.last_used = Instant::now();
        if let Some(engine) = &slot.engine {
            return Ok(engine.clone());
        }
        self.emit(feature::OCR, State::Loading).await;
        let loaded = tokio::task::spawn_blocking(load_ocr)
            .await
            .map_err(|e| anyhow!("OCR loader crashed: {e}"))
            .and_then(|r| r);
        match loaded {
            Ok(engine) => {
                let engine = Arc::new(engine);
                slot.engine = Some(engine.clone());
                slot.last_used = Instant::now();
                drop(slot);
                self.emit(feature::OCR, State::Ready).await;
                Ok(engine)
            }
            Err(e) => {
                drop(slot);
                self.emit(feature::OCR, State::Error).await;
                Err(e)
            }
        }
    }

    pub async fn unload(&self, which: &str) -> bool {
        let mut any = false;
        if which == feature::OCR || which == "all" {
            let mut slot = self.ocr.lock().await;
            if slot.engine.take().is_some() {
                any = true;
                drop(slot);
                self.emit(feature::OCR, State::Unloaded).await;
            }
        }
        if which == feature::EXPLAIN || which == "all" {
            let mut slot = self.llm.lock().await;
            if slot.server.take().is_some() {
                any = true;
                drop(slot);
                self.emit(feature::EXPLAIN, State::Unloaded).await;
            }
        }
        if any {
            release_free_memory();
        }
        any
    }

    /// The models configured for short and long input on this machine.
    fn llm_models(&self) -> Result<(&Model, &Model)> {
        let cfg = &self.config.llm;
        Ok((
            self.catalog
                .resolve("llama", "short", &cfg.short_model, self.tier)?,
            self.catalog
                .resolve("llama", "long", &cfg.long_model, self.tier)?,
        ))
    }

    /// Make sure `model` is the one running, (re)starting the server if not.
    async fn ensure_model(&self, slot: &mut LlmSlot, model: &Model) -> Result<()> {
        if slot.server.as_ref().is_some_and(|s| s.model_id == model.id) {
            return Ok(());
        }
        if !model.is_installed() {
            return Err(anyhow!(
                "{} is not installed; run `lishkaractl models install {}`",
                model.display_name(),
                model.id
            ));
        }
        // One model at a time: stop the old server before starting the new.
        slot.server = None;
        self.emit(feature::EXPLAIN, State::Loading).await;
        match Server::start(model, &self.config.llm, self.threads).await {
            Ok(server) => {
                slot.server = Some(server);
                self.emit(feature::EXPLAIN, State::Ready).await;
                Ok(())
            }
            Err(e) => {
                self.emit(feature::EXPLAIN, State::Error).await;
                Err(e)
            }
        }
    }

    /// Start the short-input model in the background (latency hiding).
    pub async fn prepare_llm(&self) -> Result<()> {
        self.touch();
        let (short, _) = self.llm_models()?;
        let mut slot = self.llm.lock().await;
        slot.last_used = Instant::now();
        self.ensure_model(&mut slot, short).await
    }

    /// Run one request, sending answer pieces to `out` as they arrive.
    /// Returns stats as JSON.
    pub async fn generate(
        &self,
        req: llm::Request,
        out: mpsc::UnboundedSender<String>,
    ) -> Result<Value> {
        self.touch();
        let started = Instant::now();
        let cfg = &self.config.llm;
        let prompt = llm::build_prompt(&req, cfg);
        let input_tokens =
            llm::estimate_tokens(&prompt.user) + llm::estimate_tokens(&prompt.system);
        let (short, long) = self.llm_models()?;

        let mut slot = self.llm.lock().await;
        let loaded = slot.server.as_ref().map(|s| s.model_id.clone());
        let choice = {
            let speeds = self.speeds.lock().expect("not poisoned");
            llm::choose(
                short,
                long,
                loaded.as_deref(),
                &speeds,
                req.action,
                input_tokens,
                cfg,
            )?
        };
        tracing::info!(
            model = choice.model.id,
            reason = choice.reason,
            input_tokens,
            "request"
        );
        let reloaded = loaded.as_deref() != Some(choice.model.id.as_str());
        self.ensure_model(&mut slot, choice.model).await?;
        let server = slot.server.as_ref().expect("just ensured");
        let load_ms = if reloaded { server.load_ms } else { 0 };
        let max_tokens = cfg
            .max_output_tokens
            .min(cfg.context.saturating_sub(input_tokens + 64))
            .max(64);

        let mut chat = server.chat(&prompt, max_tokens).await?;
        let mut final_stats = Value::Null;
        while let Some(piece) = chat.next().await? {
            match piece {
                Piece::Text(t) => {
                    slot.last_used = Instant::now();
                    self.touch();
                    if out.send(t).is_err() {
                        break; // job cancelled
                    }
                }
                Piece::Done(v) => final_stats = v,
            }
        }
        slot.last_used = Instant::now();
        let t = &final_stats["timings"];
        let (prompt_n, predicted_n) = (t["prompt_n"].as_f64(), t["predicted_n"].as_f64());
        let read = t["prompt_per_second"]
            .as_f64()
            .filter(|_| prompt_n >= Some(32.0));
        let write = t["predicted_per_second"]
            .as_f64()
            .filter(|_| predicted_n >= Some(16.0));
        if read.is_some() || write.is_some() {
            self.speeds
                .lock()
                .expect("not poisoned")
                .record(&choice.model.id, read, write);
        }
        Ok(json!({
            "model": choice.model.id,
            "model_name": choice.model.display_name(),
            "reason": choice.reason,
            "load_ms": load_ms,
            "prompt_tokens": final_stats["usage"]["prompt_tokens"],
            "output_tokens": final_stats["usage"]["completion_tokens"],
            "prompt_per_second": t["prompt_per_second"],
            "output_per_second": t["predicted_per_second"],
            "total_ms": started.elapsed().as_millis() as u64,
            "truncated": prompt.truncated,
        }))
    }

    /// Measure reading and writing speed of each configured text model with a
    /// fixed text, so routing is right from the first real request.
    pub async fn calibrate(&self) -> Result<Value> {
        self.touch();
        let (short, long) = self.llm_models()?;
        let mut models = vec![short];
        if long.id != short.id {
            models.push(long);
        }
        let mut results = serde_json::Map::new();
        for model in models {
            if !model.is_installed() {
                results.insert(model.id.clone(), json!({"skipped": "not installed"}));
                continue;
            }
            let mut slot = self.llm.lock().await;
            self.ensure_model(&mut slot, model).await?;
            let server = slot.server.as_ref().expect("just ensured");
            let load_ms = server.load_ms;
            let prompt = llm::Prompt {
                system: "Summarize the text in three short bullet points.".into(),
                user: llm::CALIBRATION_TEXT.into(),
                temperature: 0.0,
                truncated: false,
            };
            let mut chat = server.chat(&prompt, 64).await?;
            let mut timings = Value::Null;
            while let Some(piece) = chat.next().await? {
                if let Piece::Done(v) = piece {
                    timings = v["timings"].clone();
                }
            }
            slot.last_used = Instant::now();
            let (read, write) = (
                timings["prompt_per_second"].as_f64(),
                timings["predicted_per_second"].as_f64(),
            );
            self.speeds
                .lock()
                .expect("not poisoned")
                .record(&model.id, read, write);
            results.insert(
                model.id.clone(),
                json!({"read_per_second": read, "write_per_second": write,
                       "load_ms": load_ms}),
            );
        }
        Ok(Value::Object(results))
    }

    /// Unload engines idle longer than `engine_idle`. Returns true when the
    /// whole process has been idle long enough to exit.
    pub async fn sweep(&self) -> bool {
        // try_lock: a slot busy loading or recognizing is by definition not idle.
        let expired = self
            .ocr
            .try_lock()
            .map(|s| s.engine.is_some() && s.last_used.elapsed() >= self.engine_idle)
            .unwrap_or(false);
        if expired {
            tracing::info!("unloading idle OCR engine");
            self.unload(feature::OCR).await;
        }
        let llm_expired = self
            .llm
            .try_lock()
            .map(|s| s.server.is_some() && s.last_used.elapsed() >= self.engine_idle)
            .unwrap_or(false);
        if llm_expired {
            tracing::info!("stopping idle text model");
            self.unload(feature::EXPLAIN).await;
        }
        let nothing_loaded = self
            .ocr
            .try_lock()
            .map(|s| s.engine.is_none())
            .unwrap_or(false)
            && self
                .llm
                .try_lock()
                .map(|s| s.server.is_none())
                .unwrap_or(false);
        nothing_loaded && self.idle_for() >= self.exit_idle
    }

    pub async fn status(&self) -> serde_json::Value {
        let ocr = self.ocr.lock().await;
        // A busy text slot is generating; don't wait for it to finish.
        let llm = match self.llm.try_lock() {
            Ok(slot) => {
                let server = slot.server.as_ref();
                json!({
                    "loaded": server.is_some(),
                    "busy": false,
                    "model": server.map(|s| s.model_id.clone()),
                    "idle_seconds": slot.last_used.elapsed().as_secs(),
                    "server_rss_bytes": server.and_then(|s| s.pid()).map(llm::rss_of),
                })
            }
            Err(_) => json!({"loaded": true, "busy": true}),
        };
        let (short, long) = match self.llm_models() {
            Ok((s, l)) => (Value::from(s.id.clone()), Value::from(l.id.clone())),
            Err(e) => (Value::from(format!("{e:#}")), Value::Null),
        };
        serde_json::json!({
            "engines": {
                "ocr": {
                    "loaded": ocr.engine.is_some(),
                    "idle_seconds": ocr.last_used.elapsed().as_secs(),
                },
                "explain": llm,
            },
            "tier": self.tier.as_str(),
            "threads": self.threads,
            "models": {"short": short, "long": long},
            "learned_speeds": self.speeds.lock().expect("not poisoned").as_json(),
            "engine_idle_seconds": self.engine_idle.as_secs(),
            "exit_idle_seconds": self.exit_idle.as_secs(),
            "process_idle_seconds": self.idle_for().as_secs(),
            "rss_bytes": rss_bytes(),
        })
    }
}

fn load_ocr() -> Result<Ocr> {
    let catalog = lishkara_models::Catalog::builtin();
    let det = catalog
        .by_role("ocrs", "detection")
        .context("catalog has no OCR detection model")?;
    let rec = catalog
        .by_role("ocrs", "recognition")
        .context("catalog has no OCR recognition model")?;
    for m in [det, rec] {
        if !m.is_installed() {
            return Err(anyhow!(
                "OCR model {} is not installed; run `lishkaractl models install ocr`",
                m.file
            ));
        }
    }
    Ocr::load(&det.path(), &rec.path())
}

/// Resident memory of this process, from /proc/self/statm.
pub fn rss_bytes() -> u64 {
    std::fs::read_to_string("/proc/self/statm")
        .ok()
        .and_then(|s| s.split_whitespace().nth(1)?.parse::<u64>().ok())
        .map(|pages| pages * rustix::param::page_size() as u64)
        .unwrap_or(0)
}

/// glibc keeps freed heap memory for reuse instead of returning it to the OS,
/// so an unloaded model would still count against the system (measured: RSS
/// stayed at ~67 MB after unloading OCR). Ask the allocator to give it back.
fn release_free_memory() {
    let before = rss_bytes();
    // SAFETY: malloc_trim has no preconditions; it only releases free pages.
    unsafe { libc::malloc_trim(0) };
    tracing::debug!(before, after = rss_bytes(), "released free memory");
}
