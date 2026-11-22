# Architecture

Noor is a set of small programs on top of Arch Linux and a Wayland compositor.
The key idea is **one model service** (`assistd`) that owns every AI model.
Every feature — the OCR hotkey, the shell, plugins, accessibility — is a thin
client that asks it for help over D-Bus.

## Components

```
 ┌──────────────── Clients ─────────────────────────────────────────┐
 │ noorctl (hotkeys/CLI) │ noor-shell (bar) │ settings │ plugins     │
 └─────────────────────────────┬────────────────────────────────────┘
                               │ D-Bus (session bus)
                               │ io.github.abdulroufsidhu.Noor.Assist1
 ┌─────────────────────────────▼────────────────────────────────────┐
 │ noor-assistd                                                      │
 │  • started on demand by D-Bus activation (systemd user service)   │
 │  • routes each request to the cheapest capable engine             │
 │  • loads engines lazily, unloads after idle, exits when unused    │
 │  • at most ONE large model resident at a time                     │
 └───────┬───────────────────┬──────────────────┬───────────────────┘
         ▼                   ▼                  ▼
   OCR engine          LLM / VLM engine     TTS engine
   (ocrs, pure Rust)   (llama.cpp server    (Pocket TTS)
   Milestone 1         child process) M2    M3
```

| Crate | Kind | Role |
|---|---|---|
| `noor-config` | library | Typed config (`~/.config/noor/*.toml`), defaults, paths |
| `noor-hwprobe` | library + CLI | Detects RAM, CPU features, GPU, disk → hardware tier |
| `noor-models` | library | Model catalog (`data/catalog.toml`) + resumable, SHA-256-verified downloader |
| `noor-assistd` | daemon | The model service (D-Bus server) |
| `noorctl` | CLI | Client for hotkeys and scripts: `ocr`, `status`, `models install` |
| `noor-shell` | GTK4 app | Layer-shell bar: workspaces, clock, battery, intelligence status |

## Why D-Bus

- It's the standard desktop IPC on Linux. GTK, Qt, systemd and every
  language already speak it.
- **D-Bus activation** starts `assistd` the first time any client calls it, so
  it doesn't run at all until needed (see [ADR 0004](decisions/0004-on-demand-assistd.md)).
- It goes through the per-user session bus, so there are no network sockets and no
  permission problems.

## D-Bus API (v1)

- **Bus name:** `io.github.abdulroufsidhu.Noor.Assist`
- **Object path:** `/io/github/abdulroufsidhu/Noor/Assist`
- **Interface:** `io.github.abdulroufsidhu.Noor.Assist1`

| Member | Signature | Description |
|---|---|---|
| `Ocr(png: ay) → (text: s, lines: a(siiii))` | method | Recognize text in a PNG image. `lines` = `(text, x, y, width, height)` per line, in image pixels |
| `Prepare(feature: s)` | method | Start loading the engine for a feature (`"ocr"`) in the background, to hide latency. Returns immediately |
| `Unload(feature: s)` | method | Unload an engine now (`"all"` for everything) |
| `Status() → s` | method | JSON: loaded engines, RAM, idle timers, enabled features |
| `EngineStateChanged(feature: s, state: s)` | signal | `state` ∈ `loading`, `ready`, `unloaded`, `error` |

The API is versioned in the interface name (`Assist1`). Breaking changes create
`Assist2` while `Assist1` keeps working.

## Request lifecycle: "copy text from screen"

```
hotkey ─► noorctl ocr
            ├─ Prepare("ocr")  ───────────────► assistd starts loading the OCR model
            ├─ slurp (user drags a region)        (in parallel with the selection)
            ├─ grim -g <region> -  → PNG bytes
            ├─ Ocr(png) ──────────────────────► assistd: detect → recognize → lines
            ◄──────────────────────── text ─────┘
            ├─ wl-copy <text>
            └─ notify-send "Copied N lines"
assistd: idle timer → unload OCR model after 5 min → exit after 10 min idle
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
| `~/.config/noor/noor.toml` | User configuration (see [configuration.md](configuration.md)) |
| `~/.config/noor/style.css` | User CSS overrides for the shell |
| `~/.local/share/noor/models/` | Downloaded models, one folder per model id |
| `$XDG_RUNTIME_DIR/noor/` | Runtime files (sockets, temporary images) |
| `/usr/share/noor/` | Packaged defaults: default config, CSS, model catalog |
