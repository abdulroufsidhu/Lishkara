# Roadmap

Each milestone is usable on its own and proves out the next one.

## Milestone 1: foundation (in progress)

- [x] Documentation structure and design docs
- [x] Cargo workspace, shared config (`noor-config`)
- [x] Hardware probe and tier detection (`noor-hwprobe`)
- [x] `noor-assistd`: D-Bus API v1, D-Bus activation, idle unload and exit
- [x] OCR engine (ocrs) and model download with resume and checksum
- [x] `noorctl ocr`: region select → clipboard, with latency hiding (`Prepare`)
- [x] `noor-shell`: layer-shell bar with workspaces, clock, battery and
      intelligence status; CSS theming; light and dark
- [x] systemd user unit + D-Bus activation file + user install script
- [x] Measure OCR latency and shell RAM → [benchmarks.md](benchmarks.md)
- [x] Nested test session (`scripts/dev-session.sh`)
- [ ] Interactive test of `noorctl ocr` with a real region selection and hotkey
- [x] Shell basics found missing in the first test session (2026-11-23),
      see [launcher](launcher.md):
  - [x] App launcher (installed apps from `.desktop` files, type to search)
  - [x] Running apps on the bar (taskbar: click to focus)
  - [x] Minimize (Hyprland has none; a hidden special workspace,
        restore from the taskbar)
  - [x] Workspace buttons were broken on Hyprland Lua configs; the bar now
        speaks both dispatch syntaxes
  - [x] GNOME-style [dock](dock.md) at the bottom instead of window buttons
        on the top bar (user feedback, 2026-11-23)
  - [ ] Dock: drag to reorder pins, window previews, intellihide
  - [x] Mouse in the nested session: cursor was invisible; fixed with a
        software cursor (seen working in a screenshot)
- [x] Shell: multi-monitor (bar and dock per monitor, hot-plug), volume and
      network modules
- [ ] Shell: system tray (StatusNotifierItem)
- [ ] CI: build, test, clippy and fmt on every push

## Milestone 2: explain and chat (done)

- [x] LLM engine: `llama-server` child process on a private Unix socket,
      capped context, 4 threads, `q8_0` attention cache, stops when idle
- [x] Routing: long input → Qwen3 1.7B, short → Bonsai 1.7B; switches to
      predicted-fastest once speeds are measured
- [x] `Explain`, `Summarize`, `Translate` and `Ask` on OCR results, the
      selection and the clipboard (`noor-assist` popup, `noorctl`, bar menu)
- [x] Calibration (`noorctl models calibrate`) + speeds learned from every request
- [x] Scheduled model downloads (`noor-models-sync.timer`: AC power, unmetered)
- [x] `noorctl models import` (reuse local files, checksum-verified)
- [x] Benchmark SmolLM3 3B (not adopted, see [benchmarks](benchmarks.md))
- [ ] Translation into less common languages (Urdu): try a dedicated
      translation model or Qwen3 4B as an opt-in
- [ ] Summarize documents longer than the context, in parts
- [ ] On battery, prefer the smaller text model
- [ ] Interactive test of the popup with real selections and hotkeys

## Milestone 3: speech

- Pocket TTS engine (read aloud, built-in voices)
- "My voice": recorder with level checks, consent step, voice profile export
- Speech-to-text (whisper.cpp or Moonshine) for dictation

## Milestone 4: vision and accessibility

- Benchmark SmolVLM 256M/500M; choose the fast image model
- `Describe` action; AT-SPI first, vision fallback for inaccessible apps
- Per-screen result caching

## Milestone 5: Settings app

- GTK4/libadwaita Settings that edits `noor.toml`
- Feature switches with RAM and disk costs, model picker, "Remove model"
- zram and swap file sliders with live apply (polkit helper)

## Milestone 6: session and distro

- Compositor choice for the Noor session (Hyprland / niri / labwc), effects tiers
- Eye-comfort white point schedule, wallpapers with light and dark variants
- Chrome packaging with policies and flags
- Installer: hardware probe, zram and swap sliders, legacy BIOS + UEFI
- Package repository (PKGBUILDs), x86-64 baseline plus optional v3

## Open questions

- Final project name ("Noor" is a working name).
