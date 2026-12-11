# AI agents

Cloud coding agents (Claude Code, Codex, OpenCode, DeepSeek and others)
built into COSMIC. Each agent keeps its own interface and runs in COSMIC
Terminal, in your work folder (`~/Work`). Lishkara adds what goes around it:
choose an agent, start it from the panel or a hotkey, see how much of your
plan's limits you've used, and get help when a program crashes.

These run in the cloud on your own accounts. That's separate from Lishkara's
on-device AI (`lishkara-assistd`), which never leaves the machine.

```
 ✦  ← panel button
╭──────────────────────────────────────────╮
│ >_  Start Claude Code      Super+Shift+A │
│     Opens in /home/you/Work              │
│ ──────────────────────────────────────── │
│ Default agent                            │
│ ✓  Claude Code                        >_ │
│    OpenCode                           >_ │
│ ›  More agents                        12 │
│ ──────────────────────────────────────── │
│ Usage                                    │
│   Claude Code · Pro                      │
│   5 hours          31% · resets in 2 h   │
│   ━━━━━━━━━━──────────────────────────── │
│   Week              10% · resets in 6 d  │
│   ━━━━─────────────────────────────────  │
│ ──────────────────────────────────────── │
│ Offer help when a program crashes   [on] │
╰──────────────────────────────────────────╯
```

## Using it

- **Super+Shift+A**, or **Start** in the panel menu, opens the default agent
  in a new COSMIC Terminal window in `~/Work`.
- **Click an agent** to make it the default. **>_** on its row starts that
  agent once, without changing the default.
- **More agents** lists the agents your tool manager (mise, on Omarchy)
  offers but hasn't downloaded yet; the first start downloads one.
- **Install** lists Claude Code and OpenCode while they aren't installed.
  Clicking one opens a terminal running its makers' own installer
  (`curl -fsSL https://claude.ai/install.sh | bash`,
  `curl -fsSL https://opencode.ai/install | bash`), which puts it in your
  home folder; no root needed. Sign in with your own account the first time
  you start it. Other agents need npm or similar: install them your own way
  and they show up in the menu.
- With nothing installed, Super+Shift+A shows a notification pointing to
  **Install**.
- Agents start in their **normal mode**: they ask before they run a command
  or change a file. Lishkara never adds a "skip permissions" flag.
- With no agent chosen, the first installed one in the list below is used.

The menu is built from COSMIC's own panel parts (`libcosmic`), so it follows
the system theme, accent color and light/dark mode like the panel's other
menus.

## Usage and limits

For **Claude Code** and **Codex** the menu shows each limit window (5 hours,
week, and any model-only allowance), how much is used and when it resets.
The numbers come from the same places the agents' own `/usage` uses:

| Agent | Where the limits come from | Sign-in it uses |
|---|---|---|
| Claude Code | Anthropic's usage endpoint (`api.anthropic.com/api/oauth/usage`) | `~/.claude/.credentials.json` |
| Codex | Codex's own app-server (`codex app-server`, `account/rateLimits/read`) | `~/.codex/auth.json` |

They're read **when you open the menu**, never on a timer. An answer is
reused for a minute and kept if a later check fails; a note says why (for
example "Sign in: run `codex login`", or "Start Claude Code once to update
its limits" when its saved sign-in has lapsed). Saved answers live in
`~/.local/state/lishkara/agents/`.

## Crash help

When one of your programs crashes, a notification says so and offers
**Diagnose**. Clicking it starts the default agent with a prompt that names
the program, its PID and signal, and asks it to read `coredumpctl info` and
the journal and explain what went wrong. Like any session, the agent asks
before it runs anything.

`lishkara-agent watch-crashes` does this. It's started with COSMIC sessions only
(Omarchy has its own), follows systemd-coredump's messages in the journal
(no polling), joins crashes less than 2 seconds apart into one notification
(a session ending can stop a dozen applets at once), and stays quiet about
a program it reported in the last minute. Turn it off with the switch in the
menu or `crash_help = false`.

## Agents

| id | Agent | Program | First prompt |
|---|---|---|---|
| `claude` | Claude Code | `claude` | `claude -- PROMPT` |
| `codex` | Codex | `codex` | `codex -- PROMPT` |
| `opencode` | OpenCode | `opencode` | `--prompt PROMPT` |
| `crush` | Crush | `crush` | copied to the clipboard |
| `deepseek` | DeepSeek | `dsh web` (its page opens in the browser) | copied to the clipboard |
| `gemini` | Gemini CLI | `gemini` | `--prompt-interactive PROMPT` |
| `antigravity` | Antigravity | `agy` | `--prompt-interactive PROMPT` |
| `qwen` | Qwen Code | `qwen` | `--prompt-interactive=PROMPT` |
| `grok` | Grok | `grok` | `grok -- PROMPT` |
| `copilot` | GitHub Copilot | `copilot` | `--interactive PROMPT` |
| `cursor` | Cursor | `cursor-agent` | `cursor-agent agent -- PROMPT` |
| `kimi` | Kimi | `kimi` | copied to the clipboard |
| `kilo` | Kilo | `kilo` | `--prompt=PROMPT` |
| `amp` | Amp | `amp` | copied to the clipboard |
| `pi` | Pi | `pi` | `pi PROMPT` |

"Copied to the clipboard": the agent can't start an interactive session with
a prompt, so a notification asks you to paste it (Ctrl+Shift+V).

Programs are found in `PATH` and in the folders tools install agents to
(`~/.local/bin`, mise's shims, `~/.npm-global/bin`, `~/.bun/bin`, …), because
the panel and hotkeys don't get the `PATH` your shell sets up. The agent gets
the same `PATH`. Adding an agent is one line in
`crates/lishkara-agents/src/catalog.rs`.

## Command line

```
lishkara-agent                     start the default agent (what Super+Shift+A runs)
lishkara-agent start codex         start a given one
lishkara-agent start -p "Review this project"
lishkara-agent default [AGENT]     show or choose the default
lishkara-agent list                all agents; * default, + installed
lishkara-agent usage [--refresh] [--json]
lishkara-agent crash PID           ask the default agent about a crash (coredumpctl list)
lishkara-agent watch-crashes       the crash notifier (started with COSMIC)
```

## Settings

In `~/.config/lishkara/lishkara.toml` (see [configuration](configuration.md)):

```toml
[agents]
default    = ""        # "claude", "codex", … ("" = first installed)
workdir    = "~/Work"  # where they start (your home folder if it's missing)
crash_help = true      # "Diagnose" button when a program crashes
```

## Pieces

| Piece | What it is |
|---|---|
| `lishkara-agents` | Library and the `lishkara-agent` command: the agent list, starting one in a terminal, limits, crash help |
| `lishkara-agents-applet` | The COSMIC panel button and menu |
| `data/icons/lishkara-agents-symbolic.svg` | The ✦ icon |
| `data/cosmic/shortcuts-custom.ron.in` | Super+Shift+A (added to your custom shortcuts if it's missing) |
| `data/autostart/lishkara-agent-crashes.desktop.in` | Crash help, COSMIC sessions only |

`scripts/install-user.sh` installs all of it; `scripts/uninstall-user.sh`
removes it, including the shortcut and the panel button.
