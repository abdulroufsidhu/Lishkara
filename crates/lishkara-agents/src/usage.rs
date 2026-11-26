// SPDX-License-Identifier: GPL-3.0-or-later
//! How much of each plan's limits is used (Claude, Codex).
//!
//! Read when asked (the panel asks when it opens), never on a timer. An
//! answer is reused for a minute, so opening and closing the panel doesn't
//! ask the provider again, and kept when a later check fails.

use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

use anyhow::{Context, Result, anyhow, bail};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::catalog::{AGENTS, Agent};

/// Answers younger than this are reused.
const REUSE_SECS: i64 = 60;

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct Usage {
    pub agent: String,
    /// "Pro", "Max 20x", "Plus", … ("" if unknown).
    pub plan: String,
    pub limits: Vec<Limit>,
    /// Why there are no (current) limits, e.g. "Sign in with `codex login`".
    pub note: String,
    /// When the limits were read (Unix seconds; 0 = never).
    pub fetched_at: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct Limit {
    /// "5 hours", "Week", "Opus week", …
    pub label: String,
    /// Share used, 0–1.
    pub used: f64,
    /// When it starts again from zero (Unix seconds; 0 = unknown).
    pub resets_at: i64,
}

/// The usage of every downloaded agent that has limits to show.
pub fn all(refresh: bool) -> Vec<Usage> {
    AGENTS
        .iter()
        .filter(|a| a.has_usage && a.ready())
        .map(|a| of(a, refresh))
        .collect()
}

/// One agent's usage: the saved answer if it's recent (and `refresh` is
/// false), otherwise a fresh one; a failed check keeps the last limits.
pub fn of(agent: &Agent, refresh: bool) -> Usage {
    let saved = load(agent.id);
    let now = now();
    if let Some(saved) = &saved
        && !refresh
        && saved.note.is_empty()
        && now - saved.fetched_at < REUSE_SECS
    {
        return saved.clone();
    }
    let fresh = match agent.id {
        "claude" => claude(),
        "codex" => codex(),
        _ => Err(anyhow!("no limits to show")),
    };
    let usage = match fresh {
        Ok(mut u) => {
            u.agent = agent.id.into();
            u.fetched_at = now;
            u
        }
        Err(e) => {
            let mut u = saved.unwrap_or_default();
            u.agent = agent.id.into();
            u.note = e.to_string();
            u
        }
    };
    save(&usage);
    usage
}

fn now() -> i64 {
    chrono::Utc::now().timestamp()
}

fn cache_file(agent: &str) -> PathBuf {
    lishkara_config::paths::state_dir()
        .join("agents")
        .join(format!("usage-{agent}.json"))
}

fn load(agent: &str) -> Option<Usage> {
    let text = std::fs::read_to_string(cache_file(agent)).ok()?;
    serde_json::from_str(&text).ok()
}

fn save(usage: &Usage) {
    let path = cache_file(&usage.agent);
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Ok(text) = serde_json::to_string(usage) {
        let tmp = path.with_extension("json.new");
        if std::fs::write(&tmp, text).is_ok() {
            let _ = std::fs::rename(tmp, path);
        }
    }
}

fn home() -> PathBuf {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| "/".into())
}

// ── Claude ──────────────────────────────────────────────────────────────

/// Claude Code's sign-in, and the endpoint its own `/usage` asks.
fn claude() -> Result<Usage> {
    let dir = std::env::var_os("CLAUDE_CONFIG_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| home().join(".claude"));
    let text = std::fs::read_to_string(dir.join(".credentials.json"))
        .map_err(|_| anyhow!("Sign in: start Claude Code and log in"))?;
    let creds: Value = serde_json::from_str(&text).context("unreadable Claude sign-in")?;
    let login = &creds["claudeAiOauth"];
    let token = login["accessToken"]
        .as_str()
        .filter(|t| !t.is_empty())
        .ok_or_else(|| anyhow!("Sign in: start Claude Code and log in"))?;
    // The token lives a few hours; Claude Code gets a new one when it runs.
    if let Some(expires) = login["expiresAt"].as_i64()
        && expires <= now() * 1000
    {
        bail!("Start Claude Code once to update its limits");
    }
    let plan = claude_plan(
        login["subscriptionType"].as_str().unwrap_or(""),
        login["rateLimitTier"].as_str().unwrap_or(""),
    );

    let http: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(10)))
        .http_status_as_error(false)
        .build()
        .into();
    let mut resp = http
        .get("https://api.anthropic.com/api/oauth/usage")
        .header("Authorization", &format!("Bearer {token}"))
        .header("anthropic-beta", "oauth-2025-04-20")
        .header("Accept", "application/json")
        .call()
        .map_err(|_| anyhow!("Couldn't reach Anthropic"))?;
    match resp.status().as_u16() {
        200 => {}
        401 | 403 => bail!("Sign in again: run `claude auth login`"),
        429 => bail!("Anthropic asked to check less often; try again soon"),
        s => bail!("Anthropic answered with status {s}"),
    }
    let body: Value = serde_json::from_str(
        &resp
            .body_mut()
            .read_to_string()
            .map_err(|_| anyhow!("Couldn't read Anthropic's answer"))?,
    )
    .context("Anthropic's answer is unreadable")?;
    let limits = claude_limits(&body);
    if limits.is_empty() {
        bail!("Anthropic sent no limits");
    }
    Ok(Usage {
        plan,
        limits,
        ..Default::default()
    })
}

/// "pro" → "Pro"; "max" with tier "default_claude_max_20x" → "Max 20x".
fn claude_plan(subscription: &str, tier: &str) -> String {
    let mut plan = capitalize(subscription);
    if let Some(mult) = tier
        .rsplit('_')
        .next()
        .filter(|m| m.ends_with('x') && m[..m.len() - 1].parse::<u32>().is_ok())
    {
        plan = format!("{} {mult}", if plan.is_empty() { "Max" } else { &plan });
    }
    plan
}

fn claude_limits(body: &Value) -> Vec<Limit> {
    let mut limits = Vec::new();
    for (key, label) in [("five_hour", "5 hours"), ("seven_day", "Week")] {
        let bucket = &body[key];
        if let Some(used) = percent(&bucket["utilization"]) {
            limits.push(Limit {
                label: label.into(),
                used,
                resets_at: time(&bucket["resets_at"]),
            });
        }
    }
    // Model-only allowances ("Opus week") come in a list of their own.
    for entry in body["limits"].as_array().into_iter().flatten() {
        let model = &entry["scope"]["model"];
        let name = model["display_name"]
            .as_str()
            .or(model["id"].as_str())
            .unwrap_or("")
            .trim();
        let Some(used) = percent(&entry["percent"]) else {
            continue;
        };
        if name.is_empty() {
            continue;
        }
        let kind = entry["kind"].as_str().unwrap_or("").to_lowercase();
        let span = if kind.contains("month") {
            " month"
        } else if kind.contains("week") || kind.contains("day") {
            " week"
        } else if kind.contains("hour") || kind.contains("session") {
            " 5 hours"
        } else {
            ""
        };
        let label = format!("{name}{span}");
        if limits.iter().any(|l| l.label == label) {
            continue;
        }
        limits.push(Limit {
            label,
            used,
            resets_at: time(&entry["resets_at"]),
        });
    }
    limits
}

/// A percentage (number or "12.5%") as a share 0–1.
fn percent(v: &Value) -> Option<f64> {
    let n = match v {
        Value::Number(n) => n.as_f64()?,
        Value::String(s) => s.trim().trim_end_matches('%').parse().ok()?,
        _ => return None,
    };
    (n >= 0.0 && n.is_finite()).then(|| (n / 100.0).min(1.0))
}

/// An ISO time or Unix seconds/milliseconds as Unix seconds (0 = unknown).
fn time(v: &Value) -> i64 {
    match v {
        Value::Number(n) => {
            let t = n.as_i64().unwrap_or(0);
            if t > 100_000_000_000 { t / 1000 } else { t }
        }
        Value::String(s) => chrono::DateTime::parse_from_rfc3339(s.trim())
            .map(|t| t.timestamp())
            .unwrap_or(0),
        _ => 0,
    }
}

fn capitalize(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().chain(c).collect(),
        None => String::new(),
    }
}

// ── Codex ───────────────────────────────────────────────────────────────

/// Ask Codex's own app-server (`account/rateLimits/read`), which answers
/// for the signed-in ChatGPT account.
fn codex() -> Result<Usage> {
    let dir = std::env::var_os("CODEX_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| home().join(".codex"));
    let auth: Value = std::fs::read_to_string(dir.join("auth.json"))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .ok_or_else(|| anyhow!("Sign in: run `codex login`"))?;
    if auth["tokens"].is_null() {
        bail!("Signed in with an API key: no plan limits");
    }
    let program = crate::catalog::find("codex")
        .and_then(|a| a.program())
        .ok_or_else(|| anyhow!("Codex isn't installed"))?;
    let mut child = Command::new(program)
        .args(["-s", "read-only", "-a", "on-request", "app-server"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| anyhow!("Couldn't start Codex"))?;
    let result = codex_ask(&mut child);
    let _ = child.kill();
    let _ = child.wait();
    let answer = result?;
    if let Some(err) = answer.get("error") {
        let msg = err["message"].as_str().unwrap_or("");
        if msg.to_lowercase().contains("auth") {
            bail!("Sign in: run `codex login`");
        }
        bail!("Codex: {msg}");
    }
    codex_limits(&answer["result"])
}

fn codex_ask(child: &mut std::process::Child) -> Result<Value> {
    let mut stdin = child.stdin.take().context("no stdin")?;
    let stdout = child.stdout.take().context("no stdout")?;
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        for line in BufReader::new(stdout).lines() {
            let Ok(line) = line else { break };
            if let Ok(v) = serde_json::from_str::<Value>(&line)
                && tx.send(v).is_err()
            {
                break;
            }
        }
    });
    let mut send = |v: Value| -> Result<()> {
        writeln!(stdin, "{v}").map_err(|_| anyhow!("Codex stopped"))?;
        stdin.flush().map_err(|_| anyhow!("Codex stopped"))
    };
    let wait_for = |id: i64| -> Result<Value> {
        let deadline = std::time::Instant::now() + Duration::from_secs(8);
        loop {
            let left = deadline.saturating_duration_since(std::time::Instant::now());
            match rx.recv_timeout(left) {
                Ok(v) if v["id"].as_i64() == Some(id) => return Ok(v),
                Ok(_) => continue, // a notification
                Err(_) => bail!("Codex didn't answer"),
            }
        }
    };
    send(json!({"id": 1, "method": "initialize",
                "params": {"clientInfo": {"name": "lishkara-agent", "version": "1"}}}))?;
    wait_for(1)?;
    send(json!({"method": "initialized", "params": {}}))?;
    send(json!({"id": 2, "method": "account/rateLimits/read", "params": {}}))?;
    wait_for(2)
}

fn codex_limits(result: &Value) -> Result<Usage> {
    // Newer Codex lists every metered bucket; older ones only the main one.
    let mut buckets: Vec<(String, &Value)> = match result["rateLimitsByLimitId"].as_object() {
        Some(map) if !map.is_empty() => map.iter().map(|(k, v)| (k.clone(), v)).collect(),
        _ => result
            .get("rateLimits")
            .filter(|v| v.is_object())
            .map(|v| vec![("codex".to_string(), v)])
            .unwrap_or_default(),
    };
    if buckets.is_empty() {
        bail!("Codex sent no limits");
    }
    buckets.sort_by_key(|(id, _)| id != "codex");
    let single = buckets.len() == 1;
    let mut usage = Usage::default();
    for (id, bucket) in &buckets {
        if usage.plan.is_empty()
            && let Some(plan) = bucket["planType"].as_str()
        {
            usage.plan = capitalize(&plan.replace('_', " "));
        }
        let general = id == "codex" || (single && bucket["limitName"].is_null());
        let name = bucket["limitName"].as_str().unwrap_or(id);
        for window in [&bucket["primary"], &bucket["secondary"]] {
            let Some(used) = percent(&window["usedPercent"]) else {
                continue;
            };
            let mins = window["windowDurationMins"].as_i64().unwrap_or(0);
            let span = match mins {
                0 => String::new(),
                m if m >= 28 * 24 * 60 => "Month".into(),
                m if m >= 6 * 24 * 60 => "Week".into(),
                m if m % 60 == 0 => format!("{} hours", m / 60),
                m => format!("{m} minutes"),
            };
            let label = match (general, span.is_empty()) {
                (true, false) => span,
                (true, true) => "Limit".into(),
                (false, false) => format!("{name} {}", span.to_lowercase()),
                (false, true) => name.to_string(),
            };
            usage.limits.push(Limit {
                label,
                used,
                resets_at: time(&window["resetsAt"]),
            });
        }
    }
    if usage.limits.is_empty() {
        bail!("Codex sent no limits");
    }
    Ok(usage)
}

/// "in 2 h 10 min", "in 3 days" (for a reset time).
pub fn until(resets_at: i64) -> String {
    if resets_at <= 0 {
        return String::new();
    }
    let secs = (resets_at - now()).max(0);
    let (d, h, m) = (secs / 86_400, secs % 86_400 / 3600, secs % 3600 / 60);
    if d >= 1 {
        if h > 0 && d < 3 {
            format!("in {d} d {h} h")
        } else {
            format!("in {d} days")
        }
    } else if h >= 1 {
        format!("in {h} h {m} min")
    } else {
        format!("in {} min", m.max(1))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn claude_answer() {
        let body = json!({
            "five_hour": {"utilization": 34.0, "resets_at": "2026-11-26T15:00:00+00:00"},
            "seven_day": {"utilization": "12%", "resets_at": null},
            "seven_day_opus": null,
            "limits": [
                {"kind": "weekly_scoped", "percent": 50,
                 "scope": {"model": {"display_name": "Opus"}}, "resets_at": 1_800_000_000},
                {"kind": "weekly_scoped", "percent": 50, "scope": {}}
            ]
        });
        let l = claude_limits(&body);
        assert_eq!(l.len(), 3);
        assert_eq!(l[0].label, "5 hours");
        assert!((l[0].used - 0.34).abs() < 1e-9);
        assert_eq!(l[0].resets_at, 1_795_705_200);
        assert!((l[1].used - 0.12).abs() < 1e-9);
        assert_eq!(l[1].resets_at, 0);
        assert_eq!(l[2].label, "Opus week");
        assert_eq!(l[2].resets_at, 1_800_000_000);
    }

    #[test]
    fn claude_plans() {
        assert_eq!(claude_plan("pro", ""), "Pro");
        assert_eq!(claude_plan("max", "default_claude_max_20x"), "Max 20x");
        assert_eq!(claude_plan("", ""), "");
    }

    #[test]
    fn codex_answer() {
        let result = json!({"rateLimitsByLimitId": {
            "gpt-x": {"limitName": "GPT-X", "primary": {"usedPercent": 5, "windowDurationMins": 10080}},
            "codex": {"planType": "plus",
                      "primary": {"usedPercent": 20.5, "windowDurationMins": 300, "resetsAt": 1_800_000_000},
                      "secondary": {"usedPercent": 40, "windowDurationMins": 10080}}
        }});
        let u = codex_limits(&result).unwrap();
        assert_eq!(u.plan, "Plus");
        let labels: Vec<_> = u.limits.iter().map(|l| l.label.as_str()).collect();
        assert_eq!(labels, ["5 hours", "Week", "GPT-X week"]);
        assert!((u.limits[0].used - 0.205).abs() < 1e-9);
        assert!(codex_limits(&json!({})).is_err());
    }

    #[test]
    fn reset_times_read_well() {
        let n = now();
        assert_eq!(until(0), "");
        assert_eq!(until(n + 30), "in 1 min");
        assert_eq!(until(n + 2 * 3600 + 10 * 60 + 5), "in 2 h 10 min");
        assert_eq!(until(n + 86_400 + 3 * 3600 + 5), "in 1 d 3 h");
        assert_eq!(until(n + 5 * 86_400 + 5), "in 5 days");
    }
}
