// SPDX-License-Identifier: GPL-3.0-or-later
//! The agents Lishkara knows how to start, and how each one takes a first prompt.

use std::path::{Path, PathBuf};

/// How an agent takes a prompt to start with.
#[derive(Debug, Clone, Copy)]
pub enum Prompt {
    /// These arguments, then the prompt as its own argument.
    Arg(&'static [&'static str]),
    /// One argument: this prefix and the prompt (`--prompt=…`).
    Joined(&'static str),
    /// It has no way to start an interactive session with a prompt; the
    /// prompt goes to the clipboard to paste.
    Clipboard,
}

#[derive(Debug)]
pub struct Agent {
    /// What `lishkara.toml` and the command line call it.
    pub id: &'static str,
    pub name: &'static str,
    /// The program.
    pub command: &'static str,
    /// Arguments it always gets.
    pub args: &'static [&'static str],
    pub prompt: Prompt,
    /// Whether Lishkara can show this agent's plan limits.
    pub has_usage: bool,
}

/// In the order the panel lists them; with nothing chosen, the first
/// installed one is started.
pub static AGENTS: &[Agent] = &[
    agent(
        "claude",
        "Claude Code",
        "claude",
        &[],
        Prompt::Arg(&["--"]),
        true,
    ),
    agent("codex", "Codex", "codex", &[], Prompt::Arg(&["--"]), true),
    agent(
        "opencode",
        "OpenCode",
        "opencode",
        &[],
        Prompt::Arg(&["--prompt"]),
        false,
    ),
    agent("crush", "Crush", "crush", &[], Prompt::Clipboard, false),
    // DeepSeek's harness: its interface is a page in the browser, served
    // from the terminal it starts in.
    agent(
        "deepseek",
        "DeepSeek",
        "dsh",
        &["web"],
        Prompt::Clipboard,
        false,
    ),
    agent(
        "gemini",
        "Gemini CLI",
        "gemini",
        &[],
        Prompt::Arg(&["--prompt-interactive"]),
        false,
    ),
    agent(
        "antigravity",
        "Antigravity",
        "agy",
        &[],
        Prompt::Arg(&["--prompt-interactive"]),
        false,
    ),
    agent(
        "qwen",
        "Qwen Code",
        "qwen",
        &[],
        Prompt::Joined("--prompt-interactive="),
        false,
    ),
    agent("grok", "Grok", "grok", &[], Prompt::Arg(&["--"]), false),
    agent(
        "copilot",
        "GitHub Copilot",
        "copilot",
        &[],
        Prompt::Arg(&["--interactive"]),
        false,
    ),
    agent(
        "cursor",
        "Cursor",
        "cursor-agent",
        &[],
        Prompt::Arg(&["agent", "--"]),
        false,
    ),
    agent("kimi", "Kimi", "kimi", &[], Prompt::Clipboard, false),
    agent(
        "kilo",
        "Kilo",
        "kilo",
        &[],
        Prompt::Joined("--prompt="),
        false,
    ),
    agent("amp", "Amp", "amp", &[], Prompt::Clipboard, false),
    agent("pi", "Pi", "pi", &[], Prompt::Arg(&[]), false),
];

const fn agent(
    id: &'static str,
    name: &'static str,
    command: &'static str,
    args: &'static [&'static str],
    prompt: Prompt,
    has_usage: bool,
) -> Agent {
    Agent {
        id,
        name,
        command,
        args,
        prompt,
        has_usage,
    }
}

/// The agent with this id (or program name).
pub fn find(id: &str) -> Option<&'static Agent> {
    let id = id.trim();
    AGENTS
        .iter()
        .find(|a| a.id.eq_ignore_ascii_case(id) || a.command.eq_ignore_ascii_case(id))
}

impl Agent {
    /// Where its program is, or `None` if it isn't installed.
    pub fn program(&self) -> Option<PathBuf> {
        search_path()
            .into_iter()
            .map(|dir| dir.join(self.command))
            .find(|p| is_executable(p))
    }

    pub fn installed(&self) -> bool {
        self.program().is_some()
    }

    /// The command its makers give to install it for this user, for agents
    /// that have one that needs nothing else (no npm, no root).
    pub fn installer(&self) -> Option<&'static str> {
        match self.id {
            "claude" => Some("curl -fsSL https://claude.ai/install.sh | bash"),
            "opencode" => Some("curl -fsSL https://opencode.ai/install | bash"),
            _ => None,
        }
    }

    /// Installed and already downloaded. A tool manager like mise can offer
    /// an agent that it only downloads the first time it's started; that one
    /// is installed but not ready.
    pub fn ready(&self) -> bool {
        let Some(program) = self.program() else {
            return false;
        };
        let target = std::fs::canonicalize(&program).unwrap_or(program);
        if target.file_name().is_some_and(|n| n == "mise") {
            let home = std::env::var_os("HOME")
                .map(PathBuf::from)
                .unwrap_or_default();
            return home
                .join(".local/share/mise/installs")
                .join(self.command)
                .is_dir();
        }
        true
    }
}

/// `$PATH`, then the folders tools like mise, npm and bun install agents
/// into. The panel and hotkeys don't get the PATH your shell sets up, so
/// these are searched too.
pub fn search_path() -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).collect())
        .unwrap_or_default();
    if let Some(home) = std::env::var_os("HOME").map(PathBuf::from) {
        for extra in [
            ".local/bin",
            ".local/share/mise/command-wrappers/bin",
            ".local/share/mise/shims",
            ".npm-global/bin",
            ".bun/bin",
            ".cargo/bin",
            ".opencode/bin",
            ".deno/bin",
        ] {
            let dir = home.join(extra);
            if !dirs.contains(&dir) {
                dirs.push(dir);
            }
        }
    }
    for extra in ["/usr/local/bin", "/usr/bin"] {
        let dir = PathBuf::from(extra);
        if !dirs.contains(&dir) {
            dirs.push(dir);
        }
    }
    dirs
}

fn is_executable(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    path.metadata()
        .map(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
        .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_are_unique_and_findable() {
        for (i, a) in AGENTS.iter().enumerate() {
            assert!(AGENTS[..i].iter().all(|b| b.id != a.id), "{}", a.id);
            assert_eq!(find(a.id).unwrap().id, a.id);
            assert_eq!(find(a.command).unwrap().id, a.id);
        }
        assert_eq!(find("Claude").unwrap().id, "claude");
        assert!(find("").is_none());
    }
}
