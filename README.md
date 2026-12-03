# Lishkara

A fast, light, eye-friendly Linux desktop built on Arch Linux, with optional
**on-device intelligence**: copy text from anywhere on screen, explain or
translate it, have it read aloud, and help people whose apps don't support
accessibility. Everything runs locally on the CPU, and only when you ask.

> **Status:** early development. Milestone 1 (assistd, OCR, GTK4 bar) and
> Milestone 2 (explain, summarize, translate, ask with local models) work.
> Lishkara now builds on a minimal COSMIC desktop; see the [roadmap](docs/roadmap.md).

**Lishkara** (لشکارا) is Punjabi for a flash of light: the gleam that catches
your eye. Made by Abdul Rauf Sidhu.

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
  lishkara-config/     shared config types (~/.config/lishkara/*.toml)
  lishkara-hwprobe/    hardware detection → tier (library + `lishkara-hwprobe` CLI)
  lishkara-models/     model catalog + resumable, checksum-verified downloader
  lishkara-assistd/    the on-demand model service (D-Bus): OCR + LLM engines
  lishkara-client/     client library shared by the programs below
  lishkaractl/         command-line client (ocr, explain, summarize, translate, ask, models)
  lishkara-assist/     assistant popup in libcosmic (explain / summarize / translate / ask)
  lishkara-shell/      GTK4 bar and dock for Hyprland (frozen)
  lishkara-launcher/   GTK4 app launcher (frozen)
tests/fixtures/    sample images for testing
data/              dev-session config, systemd unit, D-Bus activation file, default config, CSS, model catalog
scripts/           install-user.sh, uninstall-user.sh, dev-session.sh (nested test session),
                   build-llama.sh (the text model server)
docs/              all documentation — start at docs/README.md
```

## Install

A new computer, from the Arch install ISO, in one command (it erases the
chosen disk; see [docs/install.md](docs/install.md)):

```sh
bash <(curl -sL https://raw.githubusercontent.com/abdulroufsidhu/Lishkara/master/scripts/install-from-iso.sh)
```

An Arch you already have, with prebuilt packages: read and run
[`scripts/install-arch.sh`](scripts/install-arch.sh). It installs COSMIC if
needed, Lishkara and Lishkara Viewer, then asks which AI features to use.
See [docs/install.md](docs/install.md). Other distros are planned.

## Quick start (from this checkout)

See [docs/development.md](docs/development.md) for details.

```sh
./scripts/install-user.sh          # build + install to ~/.local (no root)
./scripts/build-llama.sh           # the text model server (~5 min, once)
./scripts/install-viewer.sh        # Lishkara Viewer: images with Live Text and Enhance (~2 min, once)
lishkaractl models install ocr         # ~12 MB
lishkaractl models install explain     # ~1.5 GB
lishkaractl ocr                        # select a region → text copied
lishkara-assist --region               # select a region → explained
lishkara-shell --position bottom       # try the bar next to your current one
```

Hotkeys for Hyprland:

```
bind = SUPER SHIFT, T, exec, lishkaractl ocr
bind = SUPER SHIFT, X, exec, lishkara-assist --region
bind = SUPER SHIFT, A, exec, lishkara-assist --selection
```

### Try the whole session without touching your desktop

```sh
./scripts/dev-session.sh      # Lishkara in a nested Hyprland window — see docs/trying-lishkara.md
```

### Before pushing

```sh
./scripts/check.sh            # formatting, lints and tests; GitHub runs the same on every push
```

## License

Lishkara is free software, licensed under the **GNU General Public License v3.0 or
later** ([LICENSE](LICENSE)). Third-party models and libraries keep their own
licenses; see [docs/credits.md](docs/credits.md).
