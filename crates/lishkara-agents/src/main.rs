// SPDX-License-Identifier: GPL-3.0-or-later
//! `lishkara-agent`: start an AI coding agent in the work folder, choose which
//! one, see plan limits, and help with crashes. See `docs/agents.md`.

use anyhow::{Context, Result, bail};
use clap::{Parser, Subcommand};
use lishkara_agents::{AGENTS, Agent, catalog, crash, launch, usage};

#[derive(Parser)]
#[command(
    name = "lishkara-agent",
    version,
    about = "AI coding agents in the work folder"
)]
struct Cli {
    #[command(subcommand)]
    command: Option<Cmd>,
}

#[derive(Subcommand)]
enum Cmd {
    /// Start an agent (the default one if none is named) in a terminal.
    Start {
        agent: Option<String>,
        /// Begin with this prompt.
        #[arg(long, short)]
        prompt: Option<String>,
    },
    /// Show or choose the default agent.
    Default { agent: Option<String> },
    /// List the agents Lishkara knows, installed ones marked.
    List,
    /// Show how much of each plan's limits is used.
    Usage {
        /// Ask again even if the last answer is recent.
        #[arg(long)]
        refresh: bool,
        /// Print JSON.
        #[arg(long)]
        json: bool,
    },
    /// Ask the default agent why a process crashed (see `coredumpctl list`).
    Crash { pid: u32 },
    /// Offer "Diagnose" on a notification whenever a program crashes
    /// (started with the session).
    WatchCrashes,
}

fn main() -> Result<()> {
    match Cli::parse().command.unwrap_or(Cmd::Start {
        agent: None,
        prompt: None,
    }) {
        Cmd::Start { agent, prompt } => {
            let agent = match agent {
                Some(id) => installed(&id)?,
                None => match lishkara_agents::default_agent() {
                    Some(a) => a,
                    None => {
                        // Started from the hotkey, so say it where it's seen.
                        launch::notify(
                            "No AI agent installed",
                            "Install Claude Code or OpenCode from the AI agents button in the panel.",
                        );
                        bail!(
                            "no agent is installed: install one (for example Claude Code or Codex)"
                        );
                    }
                },
            };
            if let Err(e) = launch::start(agent, prompt.as_deref()) {
                launch::notify(&format!("Couldn't start {}", agent.name), &e.to_string());
                return Err(e);
            }
        }
        Cmd::Default { agent: None } => match lishkara_agents::default_agent() {
            Some(a) => println!("{}", a.id),
            None => bail!("no agent is installed"),
        },
        Cmd::Default { agent: Some(id) } => {
            let agent = installed(&id)?;
            lishkara_agents::set_default(agent)?;
            println!("{} is the default agent.", agent.name);
        }
        Cmd::List => {
            let default = lishkara_agents::default_agent().map(|a| a.id);
            for a in AGENTS {
                let mark = if Some(a.id) == default {
                    "*"
                } else if a.installed() {
                    "+"
                } else {
                    " "
                };
                println!("{mark} {:<12} {:<16} {}", a.id, a.name, a.command);
            }
            println!("\n* default   + installed");
        }
        Cmd::Usage { refresh, json } => {
            let all = usage::all(refresh);
            if json {
                println!("{}", serde_json::to_string_pretty(&all)?);
                return Ok(());
            }
            if all.is_empty() {
                println!(
                    "No installed agent has plan limits Lishkara can show (Claude Code, Codex)."
                );
            }
            for u in all {
                let name = catalog::find(&u.agent).map_or(u.agent.as_str(), |a| a.name);
                println!(
                    "{name}{}",
                    if u.plan.is_empty() {
                        String::new()
                    } else {
                        format!(" · {}", u.plan)
                    }
                );
                for l in &u.limits {
                    let reset = usage::until(l.resets_at);
                    println!(
                        "  {:<14} {:>3.0}% used{}",
                        l.label,
                        l.used * 100.0,
                        if reset.is_empty() {
                            String::new()
                        } else {
                            format!(", resets {reset}")
                        }
                    );
                }
                if !u.note.is_empty() {
                    println!("  {}", u.note);
                }
            }
        }
        Cmd::Crash { pid } => {
            let agent = lishkara_agents::default_agent().context("no agent is installed")?;
            let line = std::process::Command::new("journalctl")
                .args(["--output=json", "SYSLOG_IDENTIFIER=systemd-coredump"])
                .arg(format!("COREDUMP_PID={pid}"))
                .output()
                .context("cannot run journalctl")?;
            let text = String::from_utf8_lossy(&line.stdout);
            let uid = text
                .lines()
                .last()
                .and_then(|l| serde_json::from_str::<serde_json::Value>(l).ok())
                .and_then(|v| v["COREDUMP_UID"].as_str().map(String::from))
                .unwrap_or_default();
            let found = text.lines().last().and_then(|l| crash::parse(l, &uid));
            let c = found.unwrap_or(crash::Crash {
                pid,
                name: "unknown".into(),
                exe: "unknown".into(),
                signal: String::new(),
                time: "unknown".into(),
            });
            launch::start(agent, Some(&crash::prompt(&[c])))?;
        }
        Cmd::WatchCrashes => crash::watch()?,
    }
    Ok(())
}

fn installed(id: &str) -> Result<&'static Agent> {
    let agent = catalog::find(id).with_context(|| {
        let ids: Vec<_> = AGENTS.iter().map(|a| a.id).collect();
        format!("unknown agent {id:?}; known: {}", ids.join(", "))
    })?;
    if !agent.installed() {
        bail!(
            "{} isn't installed (no `{}` program found)",
            agent.name,
            agent.command
        );
    }
    Ok(agent)
}
