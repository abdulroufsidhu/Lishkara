// SPDX-License-Identifier: GPL-3.0-or-later
//! Engine slots: lazy loading, idle unloading and state signals.
//!
//! Each feature has one slot. Loading happens while holding the slot's lock,
//! so concurrent requests wait for the first load instead of starting their own.

use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, anyhow};
use noor_config::{dbus, feature};
use tokio::sync::Mutex;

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

pub struct Engines {
    ocr: Mutex<Slot<Ocr>>,
    /// Last request of any kind (for the process exit timer).
    last_activity: std::sync::Mutex<Instant>,
    conn: std::sync::OnceLock<zbus::Connection>,
    pub engine_idle: Duration,
    pub exit_idle: Duration,
}

impl Engines {
    pub fn new(engine_idle: Duration, exit_idle: Duration) -> Self {
        Self {
            ocr: Mutex::default(),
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
        if any {
            release_free_memory();
        }
        any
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
        let nothing_loaded = self
            .ocr
            .try_lock()
            .map(|s| s.engine.is_none())
            .unwrap_or(false);
        nothing_loaded && self.idle_for() >= self.exit_idle
    }

    pub async fn status(&self) -> serde_json::Value {
        let ocr = self.ocr.lock().await;
        serde_json::json!({
            "engines": {
                "ocr": {
                    "loaded": ocr.engine.is_some(),
                    "idle_seconds": ocr.last_used.elapsed().as_secs(),
                }
            },
            "engine_idle_seconds": self.engine_idle.as_secs(),
            "exit_idle_seconds": self.exit_idle.as_secs(),
            "process_idle_seconds": self.idle_for().as_secs(),
            "rss_bytes": rss_bytes(),
        })
    }
}

fn load_ocr() -> Result<Ocr> {
    let catalog = noor_models::Catalog::builtin();
    let det = catalog
        .by_role("ocrs", "detection")
        .context("catalog has no OCR detection model")?;
    let rec = catalog
        .by_role("ocrs", "recognition")
        .context("catalog has no OCR recognition model")?;
    for m in [det, rec] {
        if !m.is_installed() {
            return Err(anyhow!(
                "OCR model {} is not installed; run `noorctl models install ocr`",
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
