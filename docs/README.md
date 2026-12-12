# Lishkara documentation

Start here. Each document covers one topic; design decisions and the reasons
behind them are recorded separately in [`decisions/`](decisions/).

## Overview

| Document | What it covers |
|---|---|
| [Trying Lishkara](trying-lishkara.md) | Nested test session, and why not Docker |
| [vision.md](vision.md) | Goals, principles and what Lishkara is *not* |
| [architecture.md](architecture.md) | Components, how they talk, the request lifecycle |
| [roadmap.md](roadmap.md) | Milestones and what's in each |

## Components

| Document | What it covers |
|---|---|
| [assistd.md](assistd.md) | The on-demand model service: D-Bus API, lifecycle, memory and battery rules |
| [ocr.md](ocr.md) | Copy text from screen: pipeline, engine, hotkey |
| [dock.md](dock.md) | The dock: pinned and running apps, click behavior, pins file, autohide |
| [launcher.md](launcher.md) | App launcher, taskbar and minimize; Hyprland Lua vs classic syntax |
| [clipboard.md](clipboard.md) | Clipboard history (Super+V), text in copied images, Live Text |
| [agents.md](agents.md) | AI coding agents (Claude Code, Codex, DeepSeek, …) in COSMIC: panel menu, Super+Shift+A, plan limits, crash help |
| [install.md](install.md) | Installing: Arch packages and `install-arch.sh`, `lishkara-setup`'s questions, from a checkout |
| [sound.md](sound.md) | Lishkara Sound Tuning: goals (Max bass, quality, volume, speaker life, Safest for ears) tuned to each output device as it plays, Advanced, and a limiter that keeps them safe |
| [battery.md](battery.md) | Battery protection: a charge limit so the battery lasts longer (COSMIC battery menu, `lishkara-battery`) |
| [display-colors.md](display-colors.md) | Each display's colours: presets tuned to the display, saturation and warmth (Settings › Displays) |
| [viewer.md](viewer.md) | Lishkara Viewer: COSMIC's image viewer with Live Text and Enhance, installed next to COSMIC's |
| [livetext.md](livetext.md) | Live Text: select the text in any picture, in Lishkara Viewer and the clipboard |
| [enhance.md](enhance.md) | Enhance in Lishkara Viewer: auto fix, upscaling, subject, eraser, on this computer |
| [explain.md](explain.md) | Explain, summarize, translate, ask: popup, LLM server, model routing, limits |
| [shell.md](shell.md) | The GTK4 desktop shell: bar, theming, CSS effects, light/dark |
| [models.md](models.md) | Model catalog, automatic selection, scheduled downloads, licenses |
| [hardware-tiers.md](hardware-tiers.md) | Minimum and recommended specs, tiers, hardware probe, calibration |
| [tts.md](tts.md) | Read aloud and "my voice" with Pocket TTS, consent and licensing |

## System

| Document | What it covers |
|---|---|
| [ai-settings.md](ai-settings.md) | Lishkara AI Settings (its own window, ⚙ in the clipboard history, or from Lishkara Viewer): turn AI on or off, features, text model, downloads |
| [configuration.md](configuration.md) | Every config file and option, feature switches |
| [memory-and-swap.md](memory-and-swap.md) | zram and swap file, live resizing, low-memory mode |
| [browser.md](browser.md) | Firefox, tuned for battery and memory, with uBlock Origin |
| [display-and-eye-comfort.md](display-and-eye-comfort.md) | Brightness slider that reaches zero, warm white point schedule, light/dark, palette rules, wallpapers |

## Reference

| Document | What it covers |
|---|---|
| [benchmarks.md](benchmarks.md) | Measured LLM, vision and TTS numbers on the reference laptop |
| [development.md](development.md) | Building, running and testing without breaking your desktop |
| [credits.md](credits.md) | Third-party models and libraries, with licenses |
| [decisions/](decisions/) | Architecture decision records (ADRs) |

## Conventions

- **Reference machine:** Lenovo ThinkPad T480s: Intel i5-8250U (4 cores /
  8 threads, AVX2, 15 W), 16 GB RAM, Intel UHD 620, no NPU, 1920×1080 at 60 Hz,
  57 Wh battery.
- **Names:** D-Bus names use `io.github.abdulroufsidhu.Lishkara.*`; config lives
  in `~/.config/lishkara/`, data in `~/.local/share/lishkara/`, runtime files in
  `$XDG_RUNTIME_DIR/lishkara/`.
- Numbers in these docs are **measured** unless marked *estimate*.
