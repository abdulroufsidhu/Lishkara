// SPDX-License-Identifier: GPL-3.0-or-later
//! Start an agent in a terminal, in the work folder.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use anyhow::{Context, Result, bail};

use crate::catalog::{self, Agent, Prompt};

/// Open a terminal running `agent` in the work folder, optionally starting
/// with `prompt`. Returns once the terminal is started.
pub fn start(agent: &Agent, prompt: Option<&str>) -> Result<()> {
    let program = agent.program().with_context(|| {
        format!(
            "{} isn't installed (no `{}` program found)",
            agent.name, agent.command
        )
    })?;
    let mut args: Vec<String> = agent.args.iter().map(|s| s.to_string()).collect();
    let mut paste = None;
    if let Some(prompt) = prompt.map(str::trim).filter(|p| !p.is_empty()) {
        match agent.prompt {
            Prompt::Arg(before) => {
                args.extend(before.iter().map(|s| s.to_string()));
                args.push(prompt.to_string());
            }
            Prompt::Joined(prefix) => args.push(format!("{prefix}{prompt}")),
            Prompt::Clipboard => paste = Some(prompt),
        }
    }
    in_terminal(&workdir(), &program, &args)?;
    if let Some(prompt) = paste {
        copy(prompt);
        notify(
            &format!("Paste the prompt into {}", agent.name),
            "It's on the clipboard: press Ctrl+Shift+V in the terminal.",
        );
    }
    Ok(())
}

/// Open a terminal running `agent`'s official installer, so its progress
/// and any question it asks are on screen.
pub fn install(agent: &Agent) -> Result<()> {
    let Some(command) = agent.installer() else {
        bail!("Lishkara doesn't know how to install {}", agent.name);
    };
    let name = agent.name;
    let script = format!(
        "echo 'Installing {name} with its official installer:'; echo '  {command}'; echo; \
         if {command}; then echo; echo '{name} is installed. Start it from the AI agents \
         menu in the panel, or with Super+Shift+A.'; else echo; echo 'The install did not \
         finish (see above).'; fi; echo; printf 'Press Enter to close. '; read _"
    );
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| "/".into());
    in_terminal(&home, Path::new("/bin/sh"), &["-c".to_string(), script])
}

/// The folder agents start in: `[agents] workdir`, or your home folder if
/// that doesn't exist.
pub fn workdir() -> PathBuf {
    let config = lishkara_config::Config::load().unwrap_or_default();
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| "/".into());
    let dir = match config.agents.workdir.strip_prefix('~') {
        Some(rest) => home.join(rest.trim_start_matches('/')),
        None => PathBuf::from(&config.agents.workdir),
    };
    if dir.is_dir() { dir } else { home }
}

/// Run `program args…` in a new terminal window in `dir`: COSMIC Terminal,
/// or the desktop's default terminal (`xdg-terminal-exec`).
fn in_terminal(dir: &Path, program: &Path, args: &[String]) -> Result<()> {
    let find = |name: &str| {
        catalog::search_path()
            .into_iter()
            .map(|d| d.join(name))
            .find(|p| p.is_file())
    };
    let mut cmd = if let Some(term) = find("cosmic-term") {
        let mut c = Command::new(term);
        c.arg("--working-directory").arg(dir).arg("--");
        c
    } else if let Some(term) = find("xdg-terminal-exec") {
        let mut c = Command::new(term);
        c.arg(format!("--dir={}", dir.display()));
        c
    } else {
        bail!("no terminal found: install COSMIC Terminal (cosmic-terminal)");
    };
    cmd.arg(program).args(args);
    // The agent and the tools it runs find what your shell would.
    let path = std::env::join_paths(catalog::search_path()).ok();
    if let Some(path) = path {
        cmd.env("PATH", path);
    }
    // Started from inside a running Claude Code session, the agent would
    // otherwise think it's that session's helper (and, for one, stop saving
    // transcripts). Only the variables that describe a running session go;
    // settings people set themselves (CLAUDE_CODE_USE_BEDROCK, …) stay.
    for key in [
        "CLAUDECODE",
        "CLAUDE_CODE_ENTRYPOINT",
        "CLAUDE_CODE_EXECPATH",
        "CLAUDE_CODE_SESSION_ID",
        "CLAUDE_CODE_SESSION_ATTENDED",
        "CLAUDE_CODE_CHILD_SESSION",
        "CLAUDE_CODE_CHILD_NOTES_DIR",
        "CLAUDE_CODE_MESSAGING_SOCKET",
        "CLAUDE_CODE_MESSAGING_TOKEN",
    ] {
        cmd.env_remove(key);
    }
    let mut child = cmd
        .current_dir(dir)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .context("cannot start the terminal")?;
    // Reap it when it closes, so a long-running caller (the panel) keeps no
    // finished processes around.
    std::thread::spawn(move || child.wait());
    Ok(())
}

/// Put `text` on the clipboard (best effort).
pub fn copy(text: &str) {
    if let Ok(mut child) = Command::new("wl-copy")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    {
        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(text.as_bytes());
        }
        let _ = child.wait();
    }
}

/// A desktop notification (best effort).
pub fn notify(summary: &str, body: &str) {
    let _ = Command::new("notify-send")
        .args([
            "--app-name=Lishkara",
            "--icon=utilities-terminal-symbolic",
            summary,
            body,
        ])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}
