# Installing Lishkara

Lishkara's tools run on the COSMIC desktop. There are three ways to get them:

| | For | Builds anything? |
|---|---|---|
| **Arch: `install-arch.sh`** | Using Lishkara on Arch | No: prebuilt packages |
| `install-user.sh` + `install-viewer.sh` | Developing Lishkara | Yes, from this checkout, into `~/.local` |
| More distros | Fedora, NixOS, Ubuntu/Debian | Planned ([roadmap](roadmap.md)) |

## Arch Linux

Read the script first, then run it as yourself:

```sh
curl -O https://raw.githubusercontent.com/abdulroufsidhu/Lishkara/master/scripts/install-arch.sh
less install-arch.sh
sh install-arch.sh
```

It:

1. Installs the COSMIC desktop if it's missing (about 250 MB to download,
   more on a bare system), and offers to start COSMIC's login screen at boot.
2. Adds Lishkara's package repository to `/etc/pacman.conf`:
   ```ini
   [lishkara]
   SigLevel = Optional TrustAll
   Server = https://github.com/abdulroufsidhu/Lishkara/releases/download/repo
   ```
   The packages come over HTTPS from Lishkara's GitHub releases but aren't
   signed yet, so pacman is told to accept them from this repository.
3. Installs `lishkara` and `lishkara-viewer`.
4. Runs `lishkara-setup` (below), then installs `lishkara-llama` if you
   chose Explain.

Updates then come with the rest of the system: `sudo pacman -Syu`.

### The packages

| Package | What | Size |
|---|---|---|
| `lishkara` | The tools, the AI service, the COSMIC panel buttons | |
| `lishkara-viewer` | [Lishkara Viewer](viewer.md), next to COSMIC's viewer | |
| `lishkara-llama` | The text model server, for Explain (`/usr/lib/lishkara`) | |

`lishkara-llama` contains a CPU backend for each CPU generation (SSE4.2 up
to AVX-512) and picks the best one when it starts, so it's fast on any
computer without being built on it.

The packages are built by GitHub for each release tag (`v*`,
`.github/workflows/packages.yml`, using `scripts/build-packages.sh`) and
published on the [`repo` release](https://github.com/abdulroufsidhu/Lishkara/releases/tag/repo).
Build them yourself with:

```sh
scripts/build-packages.sh OUTDIR --local    # this checkout; VIEWER_DIR=… for a local viewer
```

## lishkara-setup

The per-user part, as plain questions. Run it again any time to change the
answers.

- **COSMIC panel buttons and shortcuts**: the clipboard and AI agent buttons,
  Super+V (clipboard history) and Super+Shift+A (AI agent). Your own custom
  shortcuts are kept.
- **AI features**, each with its download size: copy text from the screen
  and from pictures (12 MB), improve photos (38 MB), explain/summarize/
  translate (about 1.5 GB). It shows the computer's memory and suggests what
  fits; with less than 8 GB, Explain is turned off.
- **Download the models now**, or later by themselves (on a charger and an
  unmetered connection, `lishkara-models-sync.timer`).
- **Lishkara Viewer as the picture viewer**, if it's installed.
- **Better laptop speaker sound**, on computers with built-in speakers and
  EasyEffects: [speaker presets](sound.md) with a limiter that keeps the
  speakers safe, and a Loud one.

The answers are saved in `~/.config/lishkara/lishkara.toml` (`[features]`).

## From this checkout (developers)

```sh
scripts/install-user.sh      # build and install the tools into ~/.local, add the panel buttons
scripts/build-llama.sh       # the text model server, for this CPU
scripts/install-viewer.sh    # Lishkara Viewer
lishkara-setup               # the questions
```
