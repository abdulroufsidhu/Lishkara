# Noor documentation

Start here. Each document covers one topic; design decisions and the reasons
behind them are recorded separately in [`decisions/`](decisions/).

## Overview

| Document | What it covers |
|---|---|
| [Trying Noor](trying-noor.md) | Nested test session, and why not Docker |
| [vision.md](vision.md) | Goals, principles and what Noor is *not* |
| [architecture.md](architecture.md) | Components, how they talk, the request lifecycle |
| [roadmap.md](roadmap.md) | Milestones and what's in each |

## Components

| Document | What it covers |
|---|---|
| [assistd.md](assistd.md) | The on-demand model service: D-Bus API, lifecycle, memory and battery rules |
| [ocr.md](ocr.md) | Copy text from screen: pipeline, engine, hotkey |
| [dock.md](dock.md) | The dock: pinned and running apps, click behavior, pins file, autohide |
| [launcher.md](launcher.md) | App launcher, taskbar and minimize; Hyprland Lua vs classic syntax |
| [explain.md](explain.md) | Explain, summarize, translate, ask: popup, LLM server, model routing, limits |
| [shell.md](shell.md) | The GTK4 desktop shell: bar, theming, CSS effects, light/dark |
| [models.md](models.md) | Model catalog, automatic selection, scheduled downloads, licenses |
| [hardware-tiers.md](hardware-tiers.md) | Minimum and recommended specs, tiers, hardware probe, calibration |
| [tts.md](tts.md) | Read aloud and "my voice" with Pocket TTS, consent and licensing |

## System

| Document | What it covers |
|---|---|
| [configuration.md](configuration.md) | Every config file and option, feature switches |
| [memory-and-swap.md](memory-and-swap.md) | zram and swap file, live resizing, low-memory mode |
| [browser.md](browser.md) | Chrome with sync, tuned for memory and battery |
| [display-and-eye-comfort.md](display-and-eye-comfort.md) | Warm white point schedule, light/dark, palette rules, wallpapers |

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
- **Names:** D-Bus names use `io.github.abdulroufsidhu.Noor.*`; config lives
  in `~/.config/noor/`, data in `~/.local/share/noor/`, runtime files in
  `$XDG_RUNTIME_DIR/noor/`.
- Numbers in these docs are **measured** unless marked *estimate*.
