# Architecture

Lishkara is a set of small programs on top of Arch Linux and a Wayland compositor.
The key idea is **one model service** (`assistd`) that owns every AI model.
Every feature — the OCR hotkey, the shell, plugins, accessibility — is a thin
client that asks it for help over D-Bus.

## Components

```
 ┌──────────────── Clients ─────────────────────────────────────────┐
 │ lishkaractl (CLI) │ lishkara-assist (popup) │ lishkara-shell (bar) │ plugins   │
 └─────────────────────────────┬────────────────────────────────────┘
                               │ D-Bus (session bus)
                               │ io.github.abdulroufsidhu.Lishkara.Assist1
 ┌─────────────────────────────▼────────────────────────────────────┐
 │ lishkara-assistd                                                      │
 │  • started on demand by D-Bus activation (systemd user service)   │
 │  • routes each request to the cheapest capable engine             │
 │  • loads engines lazily, unloads after idle, exits when unused    │
 │  • at most ONE large model resident at a time                     │
 └───────┬───────────────────┬──────────────────┬───────────────────┘
         ▼                   ▼                  ▼
   OCR engine          LLM engine           TTS engine
   (ocrs, pure Rust)   (llama-server child  (Pocket TTS)
   working             process) working     Milestone 3
```

| Crate | Kind | Role |
|---|---|---|
| `lishkara-config` | library | Typed config (`~/.config/lishkara/*.toml`), defaults, paths |
| `lishkara-hwprobe` | library + CLI | Detects RAM, CPU features, GPU, disk → hardware tier |
| `lishkara-models` | library | Model catalog (`data/catalog.toml`) + resumable, SHA-256-verified downloader |
| `lishkara-assistd` | daemon | The model service (D-Bus server): OCR engine, LLM engine and routing |
| `lishkara-client` | library | Client side shared by all programs: D-Bus proxy, streamed answers, screen capture, clipboard |
| `lishkaractl` | CLI | Client for hotkeys and scripts: `ocr`, `explain`, `summarize`, `translate`, `ask`, `status`, `models …` |
| `lishkara-assist` | libcosmic app | The assistant popup (explain / summarize / translate / ask) in COSMIC's own toolkit, so it follows the system theme; see [explain](explain.md) |
| `lishkara-shell` | GTK4 app | Layer-shell bar (workspaces, clock, battery, Assist menu) and [dock](dock.md) (pinned and running apps, minimize) |
| `lishkara-launcher` | GTK4 app | App launcher: search installed apps, most-used first ([launcher](launcher.md)) |
| `lishkara-clipboard` | libcosmic app + recorder | Clipboard history with text recognition in copied images ([clipboard](clipboard.md)) |
| `lishkara-livetext` | library (libcosmic) | Live Text in the [clipboard](clipboard.md#live-text-select-text-on-the-image): selection logic and widget ([livetext](livetext.md)) |
| `lishkara-enhance` | library | Auto fix and AI upscaling (Real-ESRGAN via rten) for `lishkaractl enhance` ([enhance](enhance.md)) |
| `lishkara-settings` | library (libcosmic) | The settings page (AI master switch, features, text model, download / remove models, clipboard history on/off), shown by `lishkara-clipboard`'s ⚙; edits `lishkara.toml` and restarts `lishkara-assistd` ([settings](ai-settings.md)) |
| `lishkara-clipboard-applet` | COSMIC panel applet | Clipboard button in the top panel (left); opens or closes the history ([clipboard](clipboard.md)) |
| `lishkara-agents` | library + CLI (`lishkara-agent`) | Cloud coding agents (Claude Code, Codex, OpenCode, DeepSeek, …): start one in COSMIC Terminal in `~/Work`, the default agent, plan limits, crash help ([agents](agents.md)) |
| `lishkara-agents-applet` | COSMIC panel applet | ✦ menu in the top panel: start an agent, choose the default, see limits ([agents](agents.md)) |

Helper program: `llama-server` from PrismML's llama.cpp fork, built by
`scripts/build-llama.sh` ([ADR 0009](decisions/0009-llm-server-child-process.md)).

Patched COSMIC packages: small changes to COSMIC itself live in
`packaging/cosmic/<package>/*.patch`, and `scripts/cosmic-patches.sh` rebuilds
the installed version from Arch's packaging with them (the
[brightness slider](display-and-eye-comfort.md#brightness)). Apps Lishkara
changes more are forks with their own name instead, installed next to
COSMIC's: [Lishkara Viewer](viewer.md), with Live Text and Enhance, which call
`lishkaractl words` / `lishkaractl enhance`. On
this machine COSMIC is held back from updates (`IgnoreGroup = cosmic`, kept by
an Omarchy `pre-refresh-pacman` hook) so an update can't swap the patched
packages out; update COSMIC on purpose and rerun the script. Each rebuild
with changed patches gets the next build number (`1.10.0-1.2`, `-1.3`, …), so
the installed build can be told apart; Arch's next release still replaces it.

## Why D-Bus

- It's the standard desktop IPC on Linux. GTK, Qt, systemd and every
  language already speak it.
- **D-Bus activation** starts `assistd` the first time any client calls it, so
  it doesn't run at all until needed (see [ADR 0004](decisions/0004-on-demand-assistd.md)).
- It goes through the per-user session bus, so there are no network sockets and no
  permission problems.

## D-Bus API (v1)

- **Bus name:** `io.github.abdulroufsidhu.Lishkara.Assist`
- **Object path:** `/io/github/abdulroufsidhu/Lishkara/Assist`
- **Interface:** `io.github.abdulroufsidhu.Lishkara.Assist1`

| Member | Signature | Description |
|---|---|---|
| `Ocr(png: ay) → (text: s, lines: a(siiii))` | method | Recognize text in a PNG image. `lines` = `(text, x, y, width, height)` per line, in image pixels |
| `OcrWords(png: ay) → (text: s, words: a(siiiiu))` | method | Same, with a box per word: `(text, x, y, width, height, line)`, `line` = index of its line in reading order. Used by Live Text |
| `Ask(action: s, text: s, options: a{ss}) → (job: s)` | method | Start `explain`, `summarize`, `translate` or `ask` on `text`. Returns a job id at once; the answer arrives as the three signals below. Options: `to` (target language for `translate`), `question` (required for `ask`) |
| `Cancel(job: s) → b` | method | Stop a running job; `false` if it had already ended |
| `Calibrate() → s` | method | Measure each text model's reading and writing speed (JSON). Used for routing |
| `Prepare(feature: s)` | method | Start loading the engine for a feature (`"ocr"`, `"explain"`) in the background, to hide latency. Returns immediately |
| `Unload(feature: s) → b` | method | Unload an engine now (`"all"` for everything) |
| `Status() → s` | method | JSON: loaded engines and models, memory (also of `llama-server`), idle timers, tier, learned speeds, enabled features |
| `Output(job: s, text: s)` | signal | The next piece of an answer |
| `Finished(job: s, stats: s)` | signal | The answer is complete. `stats` is JSON: model, tokens, speeds, load and total time, whether input was shortened |
| `Failed(job: s, message: s)` | signal | The job failed (model missing, server error, …) |
| `EngineStateChanged(feature: s, state: s)` | signal | `state` ∈ `loading`, `ready`, `unloaded`, `error`. Broadcast |

`Output`, `Finished` and `Failed` are **unicast**: they go only to the
connection that called `Ask`, so other programs can't read the answers.
Clients subscribe before calling `Ask` (so no early piece is missed) and only
accept events from the unique bus name that replied to it (`lishkara-client` does
both).

Errors are standard D-Bus errors: `AccessDenied` (feature switched off),
`InvalidArgs` (unknown action, empty text, `ask` without a question),
`Failed` (with a message for the user).

The API is versioned in the interface name (`Assist1`). Breaking changes create
`Assist2` while `Assist1` keeps working.

## Request lifecycle: "copy text from screen"

```
hotkey ─► lishkaractl ocr
            ├─ Prepare("ocr")  ───────────────► assistd starts loading the OCR model
            ├─ slurp (user drags a region)        (in parallel with the selection)
            ├─ grim -g <region> -  → PNG bytes
            ├─ Ocr(png) ──────────────────────► assistd: detect → recognize → lines
            ◄──────────────────────── text ─────┘
            ├─ wl-copy <text>
            └─ notify-send "Copied N lines"
assistd: idle timer → unload OCR model after 5 min → exit after 10 min idle
```

## Request lifecycle: "explain part of the screen"

```
hotkey ─► lishkara-assist --region
            ├─ Prepare("explain") ────────────► assistd starts llama-server (short model)
            ├─ slurp + grim → PNG                 (in parallel with the selection)
            ├─ popup opens: "Reading text…"
            ├─ Ocr(png) ──────────────────────► text
            ├─ Ask("explain", text) ──────────► job id
            │                                    assistd: prompt → pick model → stream
            ◄──── Output × N, Finished ─────────┘ (unicast to the popup)
            └─ Esc / close → Cancel(job)
assistd: idle timer → stop llama-server after 5 min (0 MB) → exit after 10 min idle
```

## Memory and battery rules (all components)

1. **No polling.** Components react to events: D-Bus signals, Hyprland IPC
   events, udev. They never loop with a sleep.
2. **Lazy everything.** Engines load on first use, and the shell doesn't load
   icons or modules for disabled features.
3. **Bounded resources.** LLM context is always capped (for example
   `-c 4096`; uncapped it cost 11.6 GB in testing), screenshots are downscaled
   before vision models, and only one large model is loaded at a time.
4. **4 threads on the reference CPU.** Measured faster than 8 for reading input
   (see [benchmarks](benchmarks.md)); configurable.
5. **Process isolation for big engines.** The LLM runs as a child process
   (`llama-server`), so unloading it returns all of its memory to the OS.

## Filesystem layout

| Path | Contents |
|---|---|
| `~/.config/lishkara/lishkara.toml` | User configuration (see [configuration.md](configuration.md)) |
| `~/.config/lishkara/style.css` | User CSS overrides for the shell |
| `~/.local/share/lishkara/models/` | Downloaded models, one folder per model id |
| `$XDG_RUNTIME_DIR/lishkara/` | Runtime files (sockets, temporary images) |
| `/usr/share/lishkara/` | Packaged defaults: default config, CSS, model catalog |
