// SPDX-License-Identifier: GPL-3.0-or-later
//! When one of your programs crashes, a notification offers to have the
//! default agent find out why.
//!
//! It follows systemd-coredump's messages in the journal (no polling). A
//! burst of crashes, such as every panel applet stopping when a session
//! ends, becomes one notification.

use std::collections::HashMap;
use std::io::{BufRead, BufReader};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use serde_json::Value;

/// Crashes this close together are reported as one.
const BURST: Duration = Duration::from_secs(2);
/// The same program isn't reported again within this time.
const QUIET: Duration = Duration::from_secs(60);

#[derive(Debug, Clone, PartialEq)]
pub struct Crash {
    pub pid: u32,
    /// Process name, e.g. "cosmic-applet-n".
    pub name: String,
    pub exe: String,
    pub signal: String,
    /// "14:38:04"
    pub time: String,
}

/// Follow the journal and notify about crashes until the journal reader
/// stops.
pub fn watch() -> Result<()> {
    let uid = own_uid();
    let mut journal = Command::new("journalctl")
        .args([
            "--follow",
            "--lines=0",
            "--output=json",
            "SYSLOG_IDENTIFIER=systemd-coredump",
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .context("cannot run journalctl")?;
    let stdout = journal.stdout.take().context("no journal output")?;
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        for line in BufReader::new(stdout).lines() {
            let Ok(line) = line else { break };
            if let Some(crash) = parse(&line, &uid)
                && tx.send(crash).is_err()
            {
                break;
            }
        }
    });

    let mut last_seen: HashMap<String, Instant> = HashMap::new();
    while let Ok(first) = rx.recv() {
        let mut burst = vec![first];
        let until = Instant::now() + BURST;
        while let Ok(c) = rx.recv_timeout(until.saturating_duration_since(Instant::now())) {
            burst.push(c);
        }
        burst.retain(|c| last_seen.get(&c.exe).is_none_or(|t| t.elapsed() >= QUIET));
        for c in &burst {
            last_seen.insert(c.exe.clone(), Instant::now());
        }
        if burst.is_empty() || !enabled() {
            continue;
        }
        std::thread::spawn(move || offer(&burst));
    }
    let _ = journal.kill();
    let _ = journal.wait();
    Ok(())
}

fn enabled() -> bool {
    lishkara_config::Config::load()
        .map(|c| c.agents.crash_help)
        .unwrap_or(true)
}

fn own_uid() -> String {
    // The owner of our own /proc entry is our uid; no libc needed.
    use std::os::unix::fs::MetadataExt;
    std::fs::metadata("/proc/self")
        .map(|m| m.uid().to_string())
        .unwrap_or_default()
}

/// One journal line (JSON) → a crash of one of `uid`'s programs.
pub fn parse(line: &str, uid: &str) -> Option<Crash> {
    let v: Value = serde_json::from_str(line).ok()?;
    let field = |k: &str| v[k].as_str().unwrap_or("").to_string();
    if field("COREDUMP_UID") != uid {
        return None;
    }
    let pid = field("COREDUMP_PID").parse().ok()?;
    let time = field("__REALTIME_TIMESTAMP")
        .parse::<i64>()
        .ok()
        .and_then(chrono::DateTime::from_timestamp_micros)
        .map(|t| {
            t.with_timezone(&chrono::Local)
                .format("%H:%M:%S")
                .to_string()
        })
        .unwrap_or_default();
    Some(Crash {
        pid,
        name: field("COREDUMP_COMM"),
        exe: field("COREDUMP_EXE"),
        signal: field("COREDUMP_SIGNAL_NAME"),
        time,
    })
}

/// Show the notification and, if "Diagnose" is clicked, start the agent.
fn offer(crashes: &[Crash]) {
    let Some(agent) = crate::default_agent() else {
        return;
    };
    let names: Vec<&str> = crashes.iter().map(program_name).collect();
    let (summary, body) = if crashes.len() == 1 {
        (
            format!("{} crashed", names[0]),
            format!("Ask {} what went wrong?", agent.name),
        )
    } else {
        (
            format!("{} programs crashed", crashes.len()),
            format!("{}. Ask {} what went wrong?", names.join(", "), agent.name),
        )
    };
    let out = Command::new("notify-send")
        .args([
            "--app-name=Lishkara",
            "--icon=dialog-warning-symbolic",
            "--action=diagnose=Diagnose",
            "--wait",
            &summary,
            &body,
        ])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output();
    if let Ok(out) = out
        && String::from_utf8_lossy(&out.stdout).trim() == "diagnose"
        && let Err(e) = crate::launch::start(agent, Some(&prompt(crashes)))
    {
        crate::launch::notify("Couldn't start the agent", &e.to_string());
    }
}

/// "cosmic-applets" for /usr/bin/cosmic-applets, else the process name.
fn program_name(c: &Crash) -> &str {
    c.exe
        .rsplit('/')
        .next()
        .filter(|s| !s.is_empty())
        .unwrap_or(&c.name)
}

/// What the agent is asked.
pub fn prompt(crashes: &[Crash]) -> String {
    let mut p = String::from(
        "A program crashed on this computer (Arch Linux, COSMIC desktop) and I'd like to know why.\n\n",
    );
    for c in crashes {
        p += &format!(
            "- {} (process {}, PID {}, {}) received {} at {}\n",
            program_name(c),
            c.name,
            c.pid,
            c.exe,
            if c.signal.is_empty() {
                "a fatal signal"
            } else {
                &c.signal
            },
            c.time,
        );
    }
    p += "\nLook at `coredumpctl info <PID>` (the stack trace and the log lines before \
          the crash) and `journalctl` around that time. Tell me in plain words what went \
          wrong, whether it's likely to happen again, and what I can do about it. If it \
          looks like a bug in the program, say where to report it. Don't change anything \
          on the system without asking me first.";
    p
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_journal_line() {
        let line = r#"{"COREDUMP_UID":"1000","COREDUMP_PID":"18548","COREDUMP_COMM":"cosmic-applet-n","COREDUMP_EXE":"/usr/bin/cosmic-applets","COREDUMP_SIGNAL_NAME":"SIGABRT","__REALTIME_TIMESTAMP":"1795100400000000"}"#;
        let c = parse(line, "1000").unwrap();
        assert_eq!(c.pid, 18548);
        assert_eq!(program_name(&c), "cosmic-applets");
        assert_eq!(c.signal, "SIGABRT");
        assert!(!c.time.is_empty());
        assert!(parse(line, "1001").is_none(), "someone else's crash");
        assert!(parse("not json", "1000").is_none());
        let p = prompt(&[c]);
        assert!(p.contains("PID 18548") && p.contains("SIGABRT"));
    }
}
