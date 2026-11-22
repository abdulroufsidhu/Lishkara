// SPDX-License-Identifier: GPL-3.0-or-later
//! noor-assistd: the on-demand model service. See `docs/assistd.md`.

mod engines;
mod ocr;

use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context, Result};
use noor_config::{Config, dbus, feature};
use zbus::fdo;

use engines::Engines;

struct Assist {
    engines: Arc<Engines>,
    config: Config,
}

impl Assist {
    fn require(&self, name: &str) -> fdo::Result<()> {
        if self.config.feature_enabled(name) {
            Ok(())
        } else {
            Err(fdo::Error::AccessDenied(format!(
                "feature '{name}' is disabled in {}",
                noor_config::config_file().display()
            )))
        }
    }
}

fn failed(e: anyhow::Error) -> fdo::Error {
    tracing::warn!("{e:#}");
    fdo::Error::Failed(format!("{e:#}"))
}

#[zbus::interface(name = "io.github.abdulroufsidhu.Noor.Assist1")]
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
        });
        v.to_string()
    }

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
                .unwrap_or_else(|_| "noor_assistd=info".into()),
        )
        .with_target(false)
        .init();

    let config = Config::load()?;
    let hw = noor_hwprobe::probe();
    let threads = match config.assist.threads {
        0 => hw.default_threads(),
        n => n,
    };
    // Must happen before any thread exists: the inference thread pool reads
    // it once, on first use.
    // SAFETY: single-threaded at this point (no runtime started yet).
    unsafe { std::env::set_var("RTEN_NUM_THREADS", threads.to_string()) };
    tracing::info!(threads, tier = hw.tier().as_str(), "starting");

    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?
        .block_on(run(config))
}

async fn run(config: Config) -> Result<()> {
    let engines = Arc::new(Engines::new(
        Duration::from_secs(config.assist.engine_idle_seconds),
        Duration::from_secs(config.assist.exit_idle_seconds),
    ));
    let assist = Assist {
        engines: engines.clone(),
        config,
    };
    let conn = zbus::connection::Builder::session()
        .name(dbus::BUS_NAME)
        .serve_at(dbus::OBJECT_PATH, assist)
        .build()
        .await
        .context("cannot claim the D-Bus name (is another noor-assistd running?)")?;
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
