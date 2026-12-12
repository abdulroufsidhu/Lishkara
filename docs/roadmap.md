# Roadmap

Each milestone is usable on its own and proves out the next one.

## Plan (2026-12-01): the tools first, for every distro; the OS later

Lishkara's tools ship first, on their own, for anyone running COSMIC on a
common distro. Lishkara OS comes after, built from the same packages.

Two rules make that practical:

- **Prebuilt packages, not building on the user's machine.** Building the
  patched COSMIC apps from source takes many minutes and a large toolchain.
  Packages are built once and published in each distro's own format, so
  installing is a normal, quick package install.
- **Our own apps, not patched COSMIC packages.** Replacing COSMIC's own
  apps means every COSMIC update collides with ours (which is why COSMIC
  updates are held back here). Instead, Lishkara ships forks under their own
  name and app ID, installed next to COSMIC's and set as the default (for
  example *Lishkara Viewer*). COSMIC updates then never break Lishkara, and
  one app works on every distro. Pop!_OS projects don't accept AI-assisted
  contributions, so these stay downstream. The brightness fix lives in a
  system daemon and stays an optional Arch-only patch.

Steps:

1. **Finish and stabilize the tools**
   - [x] Checks on every push: formatting, lints, tests
         (`scripts/check.sh`, run on GitHub Actions, which is free for
         public repos)
   - [ ] Hands-on test of the image viewer (Live Text, Enhance, Compare,
         Copy subject, Blur background, Object eraser)
   - [x] Host the Real-ESRGAN ONNX file (GitHub release `models-1`)
   - [ ] Tag `v0.1`
2. **Lishkara Viewer**: the patched viewer becomes a fork with its own name,
   installed next to COSMIC's; the viewer patch is retired ([viewer](viewer.md))
   - [x] Fork: COSMIC Viewer 1.10.0 + Live Text and Enhance + own name, app
         ID and icon (`~/Work/lishkara-viewer`)
   - [x] `scripts/install-viewer.sh`: build, install for the user, make it
         the default for pictures
   - [x] Publish the fork on GitHub
   - [ ] Go back to COSMIC's real viewer here; hold back only the
         still-patched COSMIC packages, not all of COSMIC
3. **Arch: a package repository and an install script.** The script adds
   the repository, installs COSMIC if it's missing, installs Lishkara, then
   asks a few plain questions: which features, which AI models (suggested
   from the computer's RAM, using the model catalog's tiers), download now
   or later. Tested on a fresh Arch install in a virtual machine.
   - [x] Packages: `lishkara`, `lishkara-viewer`, `lishkara-llama`
         (`packaging/arch`, `scripts/build-packages.sh`)
   - [x] `lishkara-setup`: the per-user questions
   - [x] `scripts/install-arch.sh` and [install docs](install.md)
   - [x] Release workflow: a `v*` tag builds the packages and publishes the
         repository on the `repo` release
   - [ ] First release (`v0.1.0`) and a test on a fresh Arch install in a VM
   - [ ] Sign the packages
4. **More distros**, each built from the same source: Fedora (which has an
   official COSMIC edition), then NixOS (a flake; COSMIC is in nixpkgs),
   then Ubuntu/Debian. Packages for Arch, Fedora, Debian and Ubuntu can be
   built and hosted by the openSUSE Build Service (free for open source);
   Fedora also by COPR. Fewer distros done well beat many half-working.
5. **Lishkara OS**: an Arch install image (archiso) with the repository
   built in, plus the update safety nets below.

Every distro added is ongoing work, and COSMIC changes fast: the forks need
regular syncing with upstream, which is still far less fragile than
patching the system's packages.

## Direction (2026-11-23): Arch + a minimal COSMIC + Lishkara's own tools

After the first hands-on test, Lishkara stops building its own desktop shell.
Clicking the Wi-Fi icon opened a terminal tool, and every basic like that
would have needed rebuilding by hand. COSMIC (Rust, Wayland, in Arch's
repos) already does the basics well: panel, dock, launcher, settings, Wi-Fi,
sound, Bluetooth. Lishkara becomes:

- **Arch Linux**, made safe for everyday users: an automatic btrfs snapshot
  before every update with "boot the previous snapshot" at startup, and later
  a held-back, tested update channel (as Manjaro does).
- **A minimal COSMIC**: no on-screen keyboard or media player by default. The
  COSMIC Store stays, because "how do I install this?" is the most common
  new-user question and Flatpak installs need no password.
- **Lishkara's own tools on top**, all in libcosmic so they match the system
  theme, all running on the local models:

| Order | Tool | What it does |
|---|---|---|
| 1 | Clipboard history (Pano-style, Super+V) | Cards for everything copied. Image cards are OCR'd automatically: select and copy text right from the image (Live Text), search images by their words, Ask Lishkara about any card |
| 2 | Screenshot tool | Capture → draw (pen, highlighter, arrow, box, blur) → Copy, Save, Copy text, or Ask |
| 3 | Lishkara Guide + Welcome + help assistant | See below |
| 4 | Image viewer | COSMIC's viewer with Live Text and Enhance built in (done) |
| 5 | Update safety nets and an installer image | Snapshots, held-back updates, an archiso image |

Live Text is built once and used by all of them: `lishkara-assistd`'s OCR
already returns where every word sits on the image.

**Help assistant: retrieval, not training.** We decided against training a
model on "how do I…" questions. A trained model can't keep up with changes,
small models make up plausible but wrong commands (dangerous on Arch), and
retraining is costly. Instead the existing small model answers **only from
local documents**: the Lishkara Guide and an offline Arch Wiki
(`arch-wiki-lite`, 21 MB of plain text). It cites the page it used and says
"I don't know" when the documents don't cover it. Updating the Guide updates
the answers.

**Install anything by asking.** "I want to install Android Studio": the
assistant looks it up and prepares a plan of steps, shown as one **Install**
button with the exact commands behind a "Show details" toggle. Rules:

- Prefer **per-user installs**: a Flatpak from Flathub with `--user`, an
  AppImage in `~/Applications`. No password, and nothing system-wide changes.
- System packages (`pacman`) only when needed, through polkit, so the
  password is asked in COSMIC's own dialog, as the Store does. Take a
  snapshot first.
- The plan is built from a fixed set of step types (Flatpak install, pacman
  install, enable a service, add a user to a group, …), each checked before
  it runs. It's never a free-form shell script written by the model.
- Never `curl | sh`, never the AUR without asking, and every step shows
  what it will change.

Training a model may come later, to improve phrasing, once there is a set
of real questions to test it against.

**What this retires.** `lishkara-shell` (bar, dock, network, volume) and
`lishkara-launcher` are frozen: they still work on Hyprland but get no new
features. The intelligence button becomes a COSMIC panel applet.

### Done for the new direction

- [x] COSMIC tried in a nested session: works, about 590 MB for the whole
      desktop, didn't touch the host session (2026-11-23)
- [x] `lishkara-assist` popup rebuilt with libcosmic: follows the COSMIC theme
- [x] Clipboard history with OCR of copied images ([clipboard](clipboard.md));
      COSMIC lets a background app watch the clipboard with no setup
- [x] Live Text in the clipboard: select text right on a copied image
      (`OcrWords` with word boxes, `lishkara-livetext` widget)
- [x] Live Text app: open any image file (retired: the image viewer has it now)
- [x] Live Text in COSMIC's image viewer: automatic, drag to select, Ctrl+C
      (patched viewer, `lishkaractl words`, [docs](livetext.md))
- [x] OCR leaves out icons read as words (panel icons as `88D`, `$n`)
- [x] Enhance in the image viewer: Auto fix (no model), Clean up and Upscale
      2×/4× (Real-ESRGAN, `lishkara-enhance`), progress, hold to compare
      ([docs](enhance.md))
- [x] Copy subject and Blur background in the image viewer (U²-Netp)
- [x] Object eraser: brush over something and it's filled in (MI-GAN)
- [x] Host the Real-ESRGAN ONNX file (made by `scripts/convert-esrgan.py`)
      so `lishkaractl models install` can fetch it
- [ ] Live Text in the screenshot tool
- [x] COSMIC panel applet: clipboard button in the top panel
      (`lishkara-clipboard-applet`)
- [x] COSMIC's brightness slider reaches zero and is precise in the dark (patched
      COSMIC, `scripts/cosmic-patches.sh`, [docs](display-and-eye-comfort.md#brightness))
- [x] Brightness keys and the on-screen indicator follow the same curve
      (daemon and `cosmic-osd` patches)
- [x] AI coding agents in COSMIC: panel menu, Super+Shift+A, Claude and Codex
      limits, crash help ([agents](agents.md))
- [ ] Agent limits for more providers (Grok, Kimi, Copilot, …)
- [ ] Hotkeys in COSMIC's shortcuts for the other tools

## Milestone 1: foundation (in progress)

- [x] Documentation structure and design docs
- [x] Cargo workspace, shared config (`lishkara-config`)
- [x] Hardware probe and tier detection (`lishkara-hwprobe`)
- [x] `lishkara-assistd`: D-Bus API v1, D-Bus activation, idle unload and exit
- [x] OCR engine (ocrs) and model download with resume and checksum
- [x] `lishkaractl ocr`: region select → clipboard, with latency hiding (`Prepare`)
- [x] `lishkara-shell`: layer-shell bar with workspaces, clock, battery and
      intelligence status; CSS theming; light and dark
- [x] systemd user unit + D-Bus activation file + user install script
- [x] Measure OCR latency and shell RAM → [benchmarks.md](benchmarks.md)
- [x] Nested test session (`scripts/dev-session.sh`)
- [ ] Interactive test of `lishkaractl ocr` with a real region selection and hotkey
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
- [x] CI: build, test, clippy and fmt on every push (`scripts/check.sh`,
      GitHub Actions)

## Milestone 2: explain and chat (done)

- [x] LLM engine: `llama-server` child process on a private Unix socket,
      capped context, 4 threads, `q8_0` attention cache, stops when idle
- [x] Routing: long input → Qwen3 1.7B, short → Bonsai 1.7B; switches to
      predicted-fastest once speeds are measured
- [x] `Explain`, `Summarize`, `Translate` and `Ask` on OCR results, the
      selection and the clipboard (`lishkara-assist` popup, `lishkaractl`, bar menu)
- [x] Calibration (`lishkaractl models calibrate`) + speeds learned from every request
- [x] Scheduled model downloads (`lishkara-models-sync.timer`: AC power, unmetered)
- [x] `lishkaractl models import` (reuse local files, checksum-verified)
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

- [x] Settings page in the clipboard history (⚙, `lishkara-settings` library):
      AI master switch, feature switches, text-model picker, download / remove
      models, clipboard on/off ([docs](ai-settings.md))
- [ ] More pages (shell, dock, clipboard), RAM costs next to each feature
- zram and swap file sliders with live apply (polkit helper)

## Milestone 6: session and distro

- Compositor choice for the Lishkara session (Hyprland / niri / labwc), effects tiers
- Eye-comfort white point schedule, wallpapers with light and dark variants
- Firefox with policies for battery and memory, and uBlock Origin (done)
- Installer: hardware probe, zram and swap sliders, legacy BIOS + UEFI
- Package repository (PKGBUILDs), x86-64 baseline plus optional v3
