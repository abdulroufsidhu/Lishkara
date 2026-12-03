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
use lishkara_hwprobe::Tier;
use serde::Deserialize;
use sha2::{Digest, Sha256};

/// The catalog shipped with this build (`data/catalog.toml`).
pub const BUILTIN_CATALOG: &str = include_str!("../../../data/catalog.toml");

#[derive(Debug, Clone, Deserialize)]
pub struct Model {
    pub id: String,
    /// Human-readable name; empty in the catalog means "use the id".
    #[serde(default)]
    pub name: String,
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
    /// Never installed automatically; the user selects it explicitly.
    #[serde(default)]
    pub optional: bool,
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

    pub fn by_id(&self, id: &str) -> Option<&Model> {
        self.models.iter().find(|m| m.id == id)
    }

    /// What installing a whole feature means on a machine of `tier`: every
    /// non-optional model of the feature that the tier can run.
    pub fn recommended(&self, feature: &str, tier: Tier) -> Vec<&Model> {
        self.models
            .iter()
            .filter(|m| m.feature == feature && !m.optional && m.suits(tier))
            .collect()
    }

    /// Resolve a model setting such as `[llm] short_model`: a model id, or
    /// "auto" = the first non-optional model with this role that suits `tier`.
    pub fn resolve(&self, engine: &str, role: &str, setting: &str, tier: Tier) -> Result<&Model> {
        if setting != "auto" {
            return self
                .by_id(setting)
                .with_context(|| format!("model '{setting}' is not in the catalog"));
        }
        self.models
            .iter()
            .find(|m| m.engine == engine && m.role == role && !m.optional && m.suits(tier))
            .with_context(|| {
                format!(
                    "no {role} model suits this machine (tier {}); \
                     choose one explicitly in lishkara.toml",
                    tier.as_str()
                )
            })
    }

    /// The catalog model a local file is a copy of (by file name, else size).
    pub fn identify(&self, path: &Path) -> Option<&Model> {
        let name = path.file_name()?.to_str()?;
        let len = fs::metadata(path).ok()?.len();
        self.models
            .iter()
            .find(|m| m.file == name)
            .or_else(|| self.models.iter().find(|m| m.size_bytes == len))
    }
}

impl Model {
    /// `~/.local/share/lishkara/models/<engine>/<file>`
    pub fn path(&self) -> PathBuf {
        self.path_in(&lishkara_config::paths::models_dir())
    }

    pub fn path_in(&self, models_dir: &Path) -> PathBuf {
        models_dir.join(&self.engine).join(&self.file)
    }

    /// Present with the expected size. (Checksums are verified at download
    /// time; re-hashing every file on every status call would be wasteful.)
    pub fn is_installed(&self) -> bool {
        fs::metadata(self.path()).is_ok_and(|m| m.len() == self.size_bytes)
    }

    pub fn display_name(&self) -> &str {
        if self.name.is_empty() {
            &self.id
        } else {
            &self.name
        }
    }

    /// Whether a machine of `tier` can run this model.
    pub fn suits(&self, tier: Tier) -> bool {
        Tier::parse(&self.min_tier).is_none_or(|min| tier >= min)
    }
}

/// Install a model from a local copy (e.g. a file downloaded earlier or from
/// a USB stick) after verifying its checksum. Never touches the network.
pub fn import(model: &Model, src: &Path, models_dir: &Path) -> Result<PathBuf> {
    let len = fs::metadata(src)
        .with_context(|| format!("cannot read {}", src.display()))?
        .len();
    if len != model.size_bytes {
        bail!(
            "{} has {len} bytes, but {} has {}",
            src.display(),
            model.id,
            model.size_bytes
        );
    }
    let actual = sha256_file(src)?;
    if actual != model.sha256 {
        bail!("{} is not {}: checksum mismatch", src.display(), model.id);
    }
    let dest = model.path_in(models_dir);
    let dir = dest.parent().expect("model path has a parent");
    fs::create_dir_all(dir).with_context(|| format!("cannot create {}", dir.display()))?;
    let tmp = dest.with_extension("import");
    // fs::copy uses copy_file_range, which shares blocks on btrfs/XFS instead
    // of duplicating gigabytes.
    fs::copy(src, &tmp).with_context(|| format!("cannot copy to {}", tmp.display()))?;
    fs::rename(&tmp, &dest)?;
    Ok(dest)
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
    if model.url.is_empty() {
        bail!(
            "{} can't be downloaded yet; make the file as docs/models.md describes, then `lishkaractl models import FILE`",
            model.id
        );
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
            // Empty: not hosted yet, import only (see install()).
            assert!(
                m.url.is_empty() || m.url.starts_with("https://"),
                "{} must use https",
                m.id
            );
        }
        assert!(c.by_role("ocrs", "detection").is_some());
        assert!(c.by_role("ocrs", "recognition").is_some());
        assert!(c.by_role("esrgan", "upscale").is_some());
    }

    #[test]
    fn enhance_installs_all_three_models_on_any_machine() {
        let c = Catalog::builtin();
        let ids: Vec<_> = c
            .recommended("enhance", Tier::Essential)
            .iter()
            .map(|m| m.id.as_str())
            .collect();
        assert_eq!(ids, ["realesr-general-x4v3", "u2netp", "migan-pipeline-v2"]);
    }

    #[test]
    fn explain_models_resolve_per_tier() {
        let c = Catalog::builtin();
        let full = c.recommended("explain", Tier::Full);
        assert_eq!(full.len(), 2, "optional models are not recommended");
        assert!(full.iter().all(|m| !m.optional));
        assert!(c.recommended("explain", Tier::Essential).is_empty());
        assert_eq!(
            c.resolve("llama", "short", "auto", Tier::Full).unwrap().id,
            "bonsai-1.7b"
        );
        assert_eq!(
            c.resolve("llama", "long", "auto", Tier::Lite).unwrap().id,
            "qwen3-1.7b"
        );
        assert_eq!(
            c.resolve("llama", "short", "bonsai-4b", Tier::Essential)
                .unwrap()
                .id,
            "bonsai-4b",
            "an explicit choice overrides the tier"
        );
        assert!(
            c.resolve("llama", "short", "auto", Tier::Essential)
                .is_err()
        );
        assert!(c.resolve("llama", "short", "nope", Tier::Full).is_err());
    }

    #[test]
    fn select_by_id() {
        let c = Catalog::builtin();
        assert_eq!(c.select("ocrs-detection").len(), 1);
        assert!(c.select("nope").is_empty());
    }

    #[test]
    fn sha256_of_known_input() {
        let dir = std::env::temp_dir().join(format!("lishkara-test-{}", std::process::id()));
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
