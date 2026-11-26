// SPDX-License-Identifier: GPL-3.0-or-later
//! AI coding agents: Claude Code, Codex, OpenCode, DeepSeek and the rest.
//!
//! Each agent keeps its own interface and runs in COSMIC Terminal, in the
//! work folder (`~/Work`), in its normal mode: it asks before it runs a
//! command or changes a file. Lishkara adds the parts around it: choosing one,
//! starting it from the panel or a hotkey, showing how much of each plan's
//! limits is used, and offering help when a program crashes.

pub mod catalog;
pub mod crash;
pub mod launch;
pub mod usage;

pub use catalog::{AGENTS, Agent};

/// The agent to start: the chosen one if it's installed, otherwise the
/// first installed one in [`AGENTS`] order.
pub fn default_agent() -> Option<&'static Agent> {
    let chosen = chosen_default();
    chosen
        .filter(|a| a.installed())
        .or_else(|| AGENTS.iter().find(|a| a.installed()))
}

/// The agent picked in the panel or with `lishkara-agent default`, installed or
/// not.
pub fn chosen_default() -> Option<&'static Agent> {
    let config = lishkara_config::Config::load().unwrap_or_default();
    catalog::find(&config.agents.default)
}

/// Remember `agent` as the one to start.
pub fn set_default(agent: &Agent) -> anyhow::Result<()> {
    lishkara_config::Config::set(&[("agents", "default", agent.id.into())])
}
