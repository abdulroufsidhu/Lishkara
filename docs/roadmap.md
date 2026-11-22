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
- [ ] Shell: multi-monitor (one bar per monitor), tray, volume and network modules
- [ ] CI: build, test, clippy and fmt on every push

## Milestone 2: explain and chat

- LLM engine: `llama-server` child process, capped context, 4 threads
- Text-first routing: long input → Qwen3 1.7B, short prompts → Bonsai 1.7B
- `Explain`, `Translate` and `Summarize` actions on OCR results and the clipboard
- Calibration micro-benchmark → automatic model choice
- Scheduled model downloads (AC power, unmetered network, idle)
- Benchmark SmolLM3 3B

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
