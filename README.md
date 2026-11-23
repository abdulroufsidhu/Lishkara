# Noor

A fast, light, eye-friendly Linux desktop built on Arch Linux, with optional
**on-device intelligence**: copy text from anywhere on screen, explain or
translate it, have it read aloud, and help people whose apps don't support
accessibility. Everything runs locally on the CPU, and only when you ask.

> **Status:** early development. Milestone 1 (assistd, OCR, GTK4 bar) and
> Milestone 2 (explain, summarize, translate, ask with local models) work.
> Noor now builds on a minimal COSMIC desktop; see the [roadmap](docs/roadmap.md).
> "Noor" is a working name.

## Principles

- **Runs on old hardware, shines on decent hardware.** It boots on 512 MB of RAM
  with intelligence off, and the recommended machine is a 2018 ThinkPad T480s.
- **Nothing runs unless you ask.** AI models load on demand and unload when
  idle, so the AI part costs 0 MB and 0% CPU while idle.
- **Every feature is a switch.** You can turn each intelligence feature,
  effect and animation on or off.
- **Local and private by default.** Nothing leaves the machine unless you
  explicitly choose a cloud provider.

## Repository layout

```
crates/
  noor-config/     shared config types (~/.config/noor/*.toml)
  noor-hwprobe/    hardware detection → tier (library + `noor-hwprobe` CLI)
  noor-models/     model catalog + resumable, checksum-verified downloader
  noor-assistd/    the on-demand model service (D-Bus): OCR + LLM engines
  noor-client/     client library shared by the programs below
  noorctl/         command-line client (ocr, explain, summarize, translate, ask, models)
  noor-assist/     assistant popup in libcosmic (explain / summarize / translate / ask)
  noor-shell/      GTK4 bar and dock for Hyprland (frozen)
  noor-launcher/   GTK4 app launcher (frozen)
tests/fixtures/    sample images for testing
data/              dev-session config, systemd unit, D-Bus activation file, default config, CSS, model catalog
scripts/           install-user.sh, uninstall-user.sh, dev-session.sh (nested test session),
                   build-llama.sh (the text model server)
docs/              all documentation — start at docs/README.md
```

## Quick start

See [docs/development.md](docs/development.md) for details.

```sh
./scripts/install-user.sh          # build + install to ~/.local (no root)
./scripts/build-llama.sh           # the text model server (~5 min, once)
noorctl models install ocr         # ~12 MB
noorctl models install explain     # ~1.5 GB
noorctl ocr                        # select a region → text copied
noor-assist --region               # select a region → explained
noor-shell --position bottom       # try the bar next to your current one
```

Hotkeys for Hyprland:

```
bind = SUPER SHIFT, T, exec, noorctl ocr
bind = SUPER SHIFT, X, exec, noor-assist --region
bind = SUPER SHIFT, A, exec, noor-assist --selection
```

### Try the whole session without touching your desktop

```sh
./scripts/dev-session.sh      # Noor in a nested Hyprland window — see docs/trying-noor.md
```

## License

Noor is free software, licensed under the **GNU General Public License v3.0 or
later** ([LICENSE](LICENSE)). Third-party models and libraries keep their own
licenses; see [docs/credits.md](docs/credits.md).
