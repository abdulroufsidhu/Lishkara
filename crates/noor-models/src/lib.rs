// SPDX-License-Identifier: GPL-3.0-or-later
//! Model catalog and downloader. See `docs/models.md`.
//!
//! Downloads resume from `<file>.part`, abort and retry on stalls, and are
//! verified against the catalog's SHA-256 before the final rename, so a model
//! file under its real name is always complete and correct.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use serde::Deserialize;
use sha2::{Digest, Sha256};

/// The catalog shipped with this build (`data/catalog.toml`).
pub const BUILTIN_CATALOG: &str = include_str!("../../../data/catalog.toml");

#[derive(Debug, Clone, Deserialize)]
pub struct Model {
    pub id: String,
    pub feature: String,
    pub engine: String,
    #[serde(default)]
    pub role: String,
    pub url: String,
    pub file: String,
    pub sha256: String,
    pub size_bytes: u64,
    pub ram_mb: u64,
    pub license: String,
    #[serde(default)]
    pub gated: bool,
    pub min_tier: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Catalog {
    #[serde(rename = "model")]
    pub models: Vec<Model>,
}

impl Catalog {
    pub fn builtin() -> Self {
        Self::parse(BUILTIN_CATALOG).expect("built-in catalog is valid (tested)")
    }

    pub fn parse(text: &str) -> Result<Self> {
        Ok(toml::from_str(text)?)
    }

    /// Models selected by a feature name (`ocr`) or a model id.
    pub fn select(&self, feature_or_id: &str) -> Vec<&Model> {
        self.models
            .iter()
            .filter(|m| m.feature == feature_or_id || m.id == feature_or_id)
            .collect()
    }

    pub fn by_role(&self, engine: &str, role: &str) -> Option<&Model> {
        self.models
            .iter()
            .find(|m| m.engine == engine && m.role == role)
    }
}

impl Model {
    /// `~/.local/share/noor/models/<engine>/<file>`
    pub fn path(&self) -> PathBuf {
        self.path_in(&noor_config::paths::models_dir())
    }

    pub fn path_in(&self, models_dir: &Path) -> PathBuf {
        models_dir.join(&self.engine).join(&self.file)
    }

    /// Present with the expected size. (Checksums are verified at download
    /// time; re-hashing every file on every status call would be wasteful.)
    pub fn is_installed(&self) -> bool {
        fs::metadata(self.path()).is_ok_and(|m| m.len() == self.size_bytes)
    }
}

/// Progress callback: (bytes done, total bytes).
pub type Progress<'a> = &'a mut dyn FnMut(u64, u64);

#[derive(Debug, Clone)]
pub struct DownloadPolicy {
    pub max_attempts: u32,
    /// Abort an attempt if fewer than `stall_min_bytes` arrive in `stall_window`.
    pub stall_window: Duration,
    pub stall_min_bytes: u64,
}

impl Default for DownloadPolicy {
    fn default() -> Self {
        Self {
            max_attempts: 10,
            stall_window: Duration::from_secs(30),
            stall_min_bytes: 20 * 30 * 1024, // 20 KB/s over 30 s
        }
    }
}

/// Download and verify one model into `models_dir`. Returns the final path.
/// Already-installed models (right size) are skipped.
pub fn install(
    model: &Model,
    models_dir: &Path,
    policy: &DownloadPolicy,
    progress: Progress,
) -> Result<PathBuf> {
    let dest = model.path_in(models_dir);
    if fs::metadata(&dest).is_ok_and(|m| m.len() == model.size_bytes) {
        progress(model.size_bytes, model.size_bytes);
        return Ok(dest);
    }
    let dir = dest.parent().expect("model path has a parent");
    fs::create_dir_all(dir).with_context(|| format!("cannot create {}", dir.display()))?;
    let part = dest.with_extension(format!(
        "{}.part",
        dest.extension().and_then(|e| e.to_str()).unwrap_or("")
    ));

    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(20)))
        .timeout_per_read(Some(policy.stall_window))
        .build()
        .into();

    let mut last_err = None;
    for attempt in 1..=policy.max_attempts {
        match download_attempt(&agent, model, &part, policy, progress) {
            Ok(()) => {
                last_err = None;
                break;
            }
            Err(e) => {
                last_err = Some(e);
                if attempt < policy.max_attempts {
                    std::thread::sleep(Duration::from_secs(u64::from(attempt.min(5))));
                }
            }
        }
    }
    if let Some(e) = last_err {
        return Err(e.context(format!(
            "download of {} failed after {} attempts",
            model.file, policy.max_attempts
        )));
    }

    let actual = sha256_file(&part)?;
    if actual != model.sha256 {
        // A corrupt partial file would otherwise be resumed forever.
        let _ = fs::remove_file(&part);
        bail!(
            "checksum mismatch for {}: expected {}, got {actual}",
            model.file,
            model.sha256
        );
    }
    fs::rename(&part, &dest).with_context(|| format!("cannot move into {}", dest.display()))?;
    Ok(dest)
}

fn download_attempt(
    agent: &ureq::Agent,
    model: &Model,
    part: &Path,
    policy: &DownloadPolicy,
    progress: Progress,
) -> Result<()> {
    let mut have = fs::metadata(part).map(|m| m.len()).unwrap_or(0);
    if have > model.size_bytes {
        fs::remove_file(part)?;
        have = 0;
    }
    if have == model.size_bytes {
        return Ok(());
    }

    let mut req = agent.get(&model.url);
    if have > 0 {
        req = req.header("Range", format!("bytes={have}-"));
    }
    let resp = req
        .call()
        .with_context(|| format!("request for {} failed", model.url))?;

    // 206 = resumed. 200 = server ignored Range: start over.
    let mut file = if resp.status() == 206 {
        OpenOptions::new().append(true).open(part)?
    } else {
        have = 0;
        File::create(part)?
    };

    let mut reader = resp.into_body().into_reader();
    let mut buf = vec![0u8; 64 * 1024];
    let mut window_start = Instant::now();
    let mut window_bytes = 0u64;
    progress(have, model.size_bytes);
    loop {
        let n = match reader.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e).context("connection error while downloading"),
        };
        file.write_all(&buf[..n])?;
        have += n as u64;
        window_bytes += n as u64;
        progress(have, model.size_bytes);
        if window_start.elapsed() >= policy.stall_window {
            if window_bytes < policy.stall_min_bytes {
                bail!(
                    "download stalled ({window_bytes} bytes in {:?})",
                    policy.stall_window
                );
            }
            window_start = Instant::now();
            window_bytes = 0;
        }
    }
    file.sync_all()?;
    if have != model.size_bytes {
        bail!("incomplete download: {have} of {} bytes", model.size_bytes);
    }
    Ok(())
}

pub fn sha256_file(path: &Path) -> Result<String> {
    let mut f = File::open(path).with_context(|| format!("cannot open {}", path.display()))?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 256 * 1024];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect())
}

/// Remove a model's files (installed and partial).
pub fn remove(model: &Model, models_dir: &Path) -> Result<bool> {
    let dest = model.path_in(models_dir);
    let mut removed = false;
    for p in [
        dest.clone(),
        dest.with_extension(format!(
            "{}.part",
            dest.extension().and_then(|e| e.to_str()).unwrap_or("")
        )),
    ] {
        match fs::remove_file(&p) {
            Ok(()) => removed = true,
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e).with_context(|| format!("cannot remove {}", p.display())),
        }
    }
    Ok(removed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtin_catalog_is_valid() {
        let c = Catalog::builtin();
        let ocr = c.select("ocr");
        assert_eq!(ocr.len(), 2);
        for m in &c.models {
            assert_eq!(m.sha256.len(), 64, "{} sha256", m.id);
            assert!(m.size_bytes > 0);
            assert!(m.url.starts_with("https://"), "{} must use https", m.id);
        }
        assert!(c.by_role("ocrs", "detection").is_some());
        assert!(c.by_role("ocrs", "recognition").is_some());
    }

    #[test]
    fn select_by_id() {
        let c = Catalog::builtin();
        assert_eq!(c.select("ocrs-detection").len(), 1);
        assert!(c.select("nope").is_empty());
    }

    #[test]
    fn sha256_of_known_input() {
        let dir = std::env::temp_dir().join(format!("noor-test-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let p = dir.join("abc");
        fs::write(&p, b"abc").unwrap();
        assert_eq!(
            sha256_file(&p).unwrap(),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        fs::remove_dir_all(&dir).unwrap();
    }
}
