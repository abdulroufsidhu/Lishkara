// SPDX-License-Identifier: GPL-3.0-or-later
//! The text model engine: runs `llama-server` as a child process on a private
//! Unix socket, builds prompts for each action, picks the model per request,
//! and learns how fast each model really is on this machine.
//! See `docs/explain.md`.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, anyhow, bail};
use lishkara_config::{Llm as LlmConfig, paths};
use lishkara_models::Model;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::http;

// ── Requests and prompts ────────────────────────────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Explain,
    Summarize,
    Translate,
    Ask,
}

impl Action {
    pub fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "explain" => Self::Explain,
            "summarize" => Self::Summarize,
            "translate" => Self::Translate,
            "ask" => Self::Ask,
            _ => return None,
        })
    }

    /// Typical answer length in tokens, for predicting which model is faster.
    fn expected_output_tokens(self, input_tokens: usize) -> usize {
        match self {
            Self::Explain | Self::Ask => 200,
            Self::Summarize => 150,
            Self::Translate => input_tokens + input_tokens / 5,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Request {
    pub action: Action,
    pub text: String,
    /// Translate: target language.
    pub to: String,
    /// Ask: the user's question.
    pub question: String,
}

pub struct Prompt {
    pub system: String,
    pub user: String,
    pub temperature: f32,
    /// The input text had to be shortened to fit the context window.
    pub truncated: bool,
}

/// Rough token count without loading a tokenizer: ~3.5 characters per token
/// for English, fewer for other scripts, so this errs on the high side.
pub fn estimate_tokens(text: &str) -> usize {
    text.chars().count() * 2 / 7 + 1
}

/// Build the chat prompt, shortening the input so input + answer fit.
pub fn build_prompt(req: &Request, cfg: &LlmConfig) -> Prompt {
    const OVERHEAD: usize = 200; // system prompt + chat template
    let budget = cfg
        .context
        .saturating_sub(cfg.max_output_tokens + OVERHEAD)
        .max(256);
    let max_chars = budget * 3; // conservative: never overflow
    let (text, truncated) = shorten(req.text.trim(), max_chars);

    let (system, user, temperature) = match req.action {
        Action::Explain => (
            "You explain text the user copied from their screen. Say clearly what it \
             means and, if it is an error, a warning or a question, what to do next. \
             Use plain words and at most five short sentences or bullet points. \
             Don't repeat the text and don't add a preamble."
                .to_string(),
            text,
            0.7,
        ),
        Action::Summarize => (
            "Summarize the text in three to five short bullet points with the most \
             important facts. Don't add a preamble."
                .to_string(),
            text,
            0.7,
        ),
        Action::Translate => (
            format!(
                "Translate the user's text into {}. Keep the meaning, tone and line \
                 breaks. Output only the translation.",
                req.to
            ),
            text,
            0.3,
        ),
        Action::Ask => (
            "Answer the user's question about the text briefly and accurately. If the \
             text doesn't contain the answer, say so, then answer from general \
             knowledge if you can."
                .to_string(),
            format!(
                "Text:\n\"\"\"\n{text}\n\"\"\"\n\nQuestion: {}",
                req.question.trim()
            ),
            0.7,
        ),
    };
    Prompt {
        system,
        user,
        temperature,
        truncated,
    }
}

fn shorten(text: &str, max_chars: usize) -> (String, bool) {
    if text.chars().count() <= max_chars {
        return (text.to_string(), false);
    }
    let cut: String = text.chars().take(max_chars).collect();
    // Don't end mid-word.
    let cut = match cut.rfind(char::is_whitespace) {
        Some(i) if i > max_chars / 2 => cut[..i].to_string(),
        _ => cut,
    };
    (format!("{cut}\n[…]"), true)
}

// ── Choosing a model ───────────────────────────────────────────────────────

/// Measured speeds per model id, learned from real requests and calibration,
/// stored in `~/.local/state/lishkara/speeds.json`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Speeds(HashMap<String, Speed>);

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct Speed {
    /// Input tokens read per second.
    pub read: f64,
    /// Answer tokens written per second.
    pub write: f64,
    pub samples: u32,
}

impl Speeds {
    fn path() -> PathBuf {
        paths::state_dir().join("speeds.json")
    }

    pub fn load() -> Self {
        std::fs::read_to_string(Self::path())
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    fn save(&self) {
        let path = Self::path();
        let _ = std::fs::create_dir_all(path.parent().expect("has parent"));
        if let Ok(text) = serde_json::to_string_pretty(self) {
            let _ = std::fs::write(path, text);
        }
    }

    pub fn get(&self, id: &str) -> Option<Speed> {
        self.0.get(id).copied()
    }

    /// Blend in a new measurement (moving average, so one odd request
    /// — e.g. while the CPU was busy — doesn't flip the routing).
    pub fn record(&mut self, id: &str, read: Option<f64>, write: Option<f64>) {
        let e = self.0.entry(id.to_string()).or_insert(Speed {
            read: read.unwrap_or(0.0),
            write: write.unwrap_or(0.0),
            samples: 0,
        });
        let blend = |old: &mut f64, new: Option<f64>| {
            if let Some(new) = new.filter(|v| v.is_finite() && *v > 0.0) {
                *old = if *old <= 0.0 {
                    new
                } else {
                    *old * 0.7 + new * 0.3
                };
            }
        };
        blend(&mut e.read, read);
        blend(&mut e.write, write);
        e.samples += 1;
        self.save();
    }

    pub fn as_json(&self) -> Value {
        serde_json::to_value(&self.0).unwrap_or_default()
    }
}

/// Predicted milliseconds for a request on `model`.
fn predict_ms(model: &Model, speed: Speed, loaded: bool, input: usize, output: usize) -> f64 {
    // Load cost measured on the reference laptop: 0.76 s for a 463 MB model
    // from the page cache, roughly proportional to size.
    let load = if loaded {
        0.0
    } else {
        300.0 + model.size_bytes as f64 / 1e6
    };
    load + input as f64 / speed.read.max(0.1) * 1000.0
        + output as f64 / speed.write.max(0.1) * 1000.0
}

pub struct Choice<'a> {
    pub model: &'a Model,
    /// Why this model: "only", "learned", "threshold", "fallback".
    pub reason: &'static str,
}

/// Pick the model for a request. With learned speeds for both candidates the
/// one predicted to finish first wins; otherwise inputs above
/// `long_input_tokens` go to the long model. Uninstalled models are skipped.
pub fn choose<'a>(
    short: &'a Model,
    long: &'a Model,
    loaded: Option<&str>,
    speeds: &Speeds,
    action: Action,
    input_tokens: usize,
    cfg: &LlmConfig,
) -> Result<Choice<'a>> {
    let (s_ok, l_ok) = (short.is_installed(), long.is_installed());
    if short.id == long.id || !(s_ok && l_ok) {
        return match (s_ok, l_ok) {
            (true, _) if short.id == long.id => Ok(Choice {
                model: short,
                reason: "only",
            }),
            (true, false) => Ok(Choice {
                model: short,
                reason: "fallback",
            }),
            (false, true) => Ok(Choice {
                model: long,
                reason: "fallback",
            }),
            _ => bail!(
                "the text model ({}) is not installed; run `lishkaractl models install explain`",
                short.display_name()
            ),
        };
    }
    if let (Some(ss), Some(ls)) = (speeds.get(&short.id), speeds.get(&long.id)) {
        let out = action
            .expected_output_tokens(input_tokens)
            .min(cfg.max_output_tokens);
        let t_short = predict_ms(short, ss, loaded == Some(&short.id), input_tokens, out);
        let t_long = predict_ms(long, ls, loaded == Some(&long.id), input_tokens, out);
        let model = if t_long < t_short { long } else { short };
        return Ok(Choice {
            model,
            reason: "learned",
        });
    }
    let model = if input_tokens > cfg.long_input_tokens {
        long
    } else {
        short
    };
    Ok(Choice {
        model,
        reason: "threshold",
    })
}

// ── The server process ─────────────────────────────────────────────────────

pub struct Server {
    pub model_id: String,
    socket: PathBuf,
    child: tokio::process::Child,
    pub load_ms: u64,
}

/// Where `llama-server` is looked for, in order.
pub fn find_server(cfg: &LlmConfig) -> Result<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    if !cfg.server.is_empty() {
        candidates.push(cfg.server.clone().into());
    }
    if let Some(p) = std::env::var_os("LISHKARA_LLAMA_SERVER") {
        candidates.push(p.into());
    }
    candidates.push(paths::libexec_dir().join("llama-server"));
    candidates.push("/usr/lib/lishkara/llama-server".into());
    if let Some(path) = std::env::var_os("PATH") {
        candidates.extend(std::env::split_paths(&path).map(|d| d.join("llama-server")));
    }
    candidates.into_iter().find(|p| p.is_file()).context(
        "llama-server not found. Build it with scripts/build-llama.sh, \
             or set [llm] server in lishkara.toml",
    )
}

fn runtime_dir() -> PathBuf {
    let base = std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(paths::state_dir);
    base.join("lishkara")
}

impl Server {
    pub async fn start(model: &Model, cfg: &LlmConfig, threads: usize) -> Result<Self> {
        let started = Instant::now();
        let bin = find_server(cfg)?;
        let dir = runtime_dir();
        std::fs::create_dir_all(&dir)?;
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700))?;
        }
        remove_stale_sockets(&dir);
        let socket = dir.join(format!("llm-{}.sock", std::process::id()));
        let _ = std::fs::remove_file(&socket);

        let log_path = paths::state_dir().join("llama-server.log");
        std::fs::create_dir_all(paths::state_dir())?;
        let log = std::fs::File::create(&log_path)?;

        let mut cmd = tokio::process::Command::new(&bin);
        cmd.arg("--model")
            .arg(model.path())
            .arg("--host")
            .arg(&socket)
            .args(["--ctx-size", &cfg.context.to_string()])
            .args(["--threads", &threads.to_string()])
            .args(["--threads-batch", &threads.to_string()])
            .args(["--parallel", "1"])
            .args([
                "--cache-type-k",
                &cfg.kv_cache,
                "--cache-type-v",
                &cfg.kv_cache,
            ])
            .args(["--flash-attn", "on"])
            .args(["--cache-ram", "0"]) // no extra prompt cache in RAM
            .args(["--reasoning", "off"]) // answers, not hidden "thinking"
            .args(["--no-webui", "--no-slots"])
            .stdin(Stdio::null())
            .stdout(log.try_clone()?)
            .stderr(log)
            .kill_on_drop(true);
        // SAFETY: prctl is async-signal-safe; this only asks the kernel to
        // stop the server if assistd dies, so it can never be orphaned.
        unsafe {
            cmd.pre_exec(|| {
                libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGTERM);
                Ok(())
            });
        }
        let mut child = cmd
            .spawn()
            .with_context(|| format!("cannot start {}", bin.display()))?;
        tracing::info!(model = model.id, bin = %bin.display(), "starting llama-server");

        let deadline = Instant::now() + Duration::from_secs(120);
        loop {
            if let Some(status) = child.try_wait()? {
                bail!(
                    "llama-server exited ({status}) while loading {}:\n{}",
                    model.id,
                    tail(&log_path, 6)
                );
            }
            if let Ok(resp) = http::request(&socket, "GET", "/health", None).await
                && resp.status == 200
            {
                break;
            }
            if Instant::now() > deadline {
                bail!("llama-server did not become ready in 120 s");
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        let load_ms = started.elapsed().as_millis() as u64;
        tracing::info!(model = model.id, load_ms, "llama-server ready");
        Ok(Self {
            model_id: model.id.clone(),
            socket,
            child,
            load_ms,
        })
    }

    pub fn pid(&self) -> Option<u32> {
        self.child.id()
    }

    /// Start a streamed chat completion.
    pub async fn chat(&self, prompt: &Prompt, max_tokens: usize) -> Result<Chat> {
        let body = json!({
            "messages": [
                {"role": "system", "content": prompt.system},
                {"role": "user", "content": prompt.user},
            ],
            "stream": true,
            "stream_options": {"include_usage": true},
            "max_tokens": max_tokens,
            "temperature": prompt.temperature,
            "top_p": 0.8,
            "top_k": 20,
            "repeat_penalty": 1.05,
        });
        let resp = http::request(
            &self.socket,
            "POST",
            "/v1/chat/completions",
            Some(body.to_string().as_bytes()),
        )
        .await?;
        if resp.status != 200 {
            let status = resp.status;
            let text = resp.text().await.unwrap_or_default();
            let msg = serde_json::from_str::<Value>(&text)
                .ok()
                .and_then(|v| v["error"]["message"].as_str().map(String::from))
                .unwrap_or(text);
            bail!("model server error {status}: {msg}");
        }
        Ok(Chat {
            events: resp.events(),
        })
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        // kill_on_drop stops the process; tidy the socket file too.
        let _ = self.child.start_kill();
        let _ = std::fs::remove_file(&self.socket);
    }
}

pub enum Piece {
    Text(String),
    /// Final usage and timings from the server.
    Done(Value),
}

pub struct Chat {
    events: http::Events,
}

impl Chat {
    pub async fn next(&mut self) -> Result<Option<Piece>> {
        while let Some(data) = self.events.next().await? {
            if data == "[DONE]" {
                return Ok(None);
            }
            let v: Value = serde_json::from_str(&data)
                .map_err(|e| anyhow!("bad event from model server: {e}"))?;
            if let Some(err) = v.get("error") {
                bail!(
                    "model server error: {}",
                    err["message"].as_str().unwrap_or("?")
                );
            }
            if v.get("timings").is_some() {
                return Ok(Some(Piece::Done(v)));
            }
            if let Some(text) = v["choices"][0]["delta"]["content"].as_str()
                && !text.is_empty()
            {
                return Ok(Some(Piece::Text(text.to_string())));
            }
        }
        Ok(None)
    }
}

/// Sockets of an assistd that was killed (no chance to clean up) are named
/// after its pid; remove those whose process is gone.
fn remove_stale_sockets(dir: &Path) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(pid) = name
            .to_str()
            .and_then(|n| n.strip_prefix("llm-")?.strip_suffix(".sock"))
        else {
            continue;
        };
        if !Path::new("/proc").join(pid).exists() {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

fn tail(path: &Path, lines: usize) -> String {
    let text = std::fs::read_to_string(path).unwrap_or_default();
    let all: Vec<&str> = text.lines().collect();
    all[all.len().saturating_sub(lines)..].join("\n")
}

/// Resident memory of another process (e.g. the server), in bytes.
pub fn rss_of(pid: u32) -> u64 {
    std::fs::read_to_string(format!("/proc/{pid}/statm"))
        .ok()
        .and_then(|s| s.split_whitespace().nth(1)?.parse::<u64>().ok())
        .map(|pages| pages * rustix::param::page_size() as u64)
        .unwrap_or(0)
}

/// A fixed ~350-token text used by `Calibrate` to measure both speeds.
pub const CALIBRATION_TEXT: &str = "\
Solar panels turn sunlight into electricity using cells made mostly of silicon. \
When light strikes a cell, it knocks electrons loose, and the electric field built \
into the cell pushes those electrons in one direction, creating a current. A single \
cell produces only a small voltage, so panels wire dozens of cells together, and a \
roof system connects several panels. The electricity they make is direct current, \
while homes and the grid use alternating current, so an inverter converts it. \
How much power a system delivers depends on the angle of the panels, shade from \
trees or chimneys, the temperature, and the season. Panels actually work slightly \
better when they are cool, which surprises many people. Dust and snow reduce output \
until rain or the owner clears them. Most panels lose about half a percent of their \
capacity each year and are expected to last twenty-five to thirty years. Because the \
sun does not shine at night, many owners add a battery to store daytime energy, or \
they stay connected to the grid and receive credit for the extra power they send \
back. The price of panels has fallen by roughly ninety percent since 2010, which is \
the main reason rooftop solar has spread from a niche product to an ordinary \
purchase in many countries.";

#[cfg(test)]
mod tests {
    use super::*;

    fn model(id: &str, size: u64) -> Model {
        lishkara_models::Catalog::parse(&format!(
            "[[model]]\nid='{id}'\nfeature='explain'\nengine='llama'\nurl='https://x'\n\
             file='{id}.gguf'\nsha256='0'\nsize_bytes={size}\nram_mb=1\nlicense='x'\nmin_tier='lite'\n"
        ))
        .unwrap()
        .models
        .remove(0)
    }

    #[test]
    fn long_input_is_shortened_on_a_word_boundary() {
        let cfg = LlmConfig {
            context: 2048,
            max_output_tokens: 512,
            ..Default::default()
        };
        let req = Request {
            action: Action::Summarize,
            text: "word ".repeat(10_000),
            to: String::new(),
            question: String::new(),
        };
        let p = build_prompt(&req, &cfg);
        assert!(p.truncated);
        assert!(p.user.ends_with("word\n[…]"));
        assert!(estimate_tokens(&p.user) < cfg.context - cfg.max_output_tokens);
    }

    #[test]
    fn short_input_is_untouched() {
        let req = Request {
            action: Action::Ask,
            text: "Error 42".into(),
            to: String::new(),
            question: "What now?".into(),
        };
        let p = build_prompt(&req, &LlmConfig::default());
        assert!(!p.truncated);
        assert!(p.user.contains("Error 42") && p.user.contains("Question: What now?"));
    }

    #[test]
    fn learned_speeds_pick_the_faster_model() {
        let (short, long) = (model("s", 400_000_000), model("l", 1_100_000_000));
        let mut speeds = Speeds::default();
        // Like Bonsai vs Qwen on the reference laptop: slower reading, faster writing.
        speeds.0.insert(
            "s".into(),
            Speed {
                read: 36.0,
                write: 23.0,
                samples: 1,
            },
        );
        speeds.0.insert(
            "l".into(),
            Speed {
                read: 70.0,
                write: 16.0,
                samples: 1,
            },
        );
        let out = 200;
        let s = |input, loaded| {
            let ts = predict_ms(
                &short,
                speeds.get("s").unwrap(),
                loaded == Some("s"),
                input,
                out,
            );
            let tl = predict_ms(
                &long,
                speeds.get("l").unwrap(),
                loaded == Some("l"),
                input,
                out,
            );
            if tl < ts { "l" } else { "s" }
        };
        assert_eq!(s(100, Some("s")), "s", "short input: faster writer");
        assert_eq!(
            s(3000, Some("s")),
            "l",
            "long input: faster reader, even with a reload"
        );
    }
}
