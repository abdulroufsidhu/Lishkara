# Installing Lishkara

Lishkara's tools run on the COSMIC desktop. There are three ways to get them:

| | For | Builds anything? |
|---|---|---|
| **New computer: `install-from-iso.sh`** | Arch + COSMIC + all of Lishkara, from the Arch ISO, one command | No: prebuilt packages |
| **Arch: `install-arch.sh`** | Adding Lishkara to an Arch you have | No: prebuilt packages |
| `install-user.sh` + `install-viewer.sh` | Developing Lishkara | Yes, from this checkout, into `~/.local` |
| More distros | Fedora, NixOS, Ubuntu/Debian | Planned ([roadmap](roadmap.md)) |

## A new computer (or a virtual machine)

Everything in one command, from the Arch install ISO. It **erases the disk
you choose**.

1. Download the ISO from [archlinux.org/download](https://archlinux.org/download/)
   and boot it (a USB stick, or a virtual machine: GNOME Boxes → + → the ISO,
   at least 4 GB of memory and 30 GB of disk).
2. Connect to the internet: wired works by itself; for Wi-Fi run `iwctl`.
3. Run:
   ```sh
   bash <(curl -sL https://raw.githubusercontent.com/abdulroufsidhu/Lishkara/master/scripts/install-from-iso.sh)
   ```
4. Answer: the disk, your login name and password, the computer's name, time
   zone and keyboard, then type `ERASE`. It installs by itself (about 3 GB to
   download).
5. `umount -R /mnt && reboot`, remove the ISO, log in.

You get Arch Linux, COSMIC with Lishkara's patched parts, Lishkara (clipboard
history, copy text from the screen, the AI service and agents), Lishkara
Viewer in place of COSMIC's viewer, the text model server and
[Lishkara Sound Tuning](sound.md). The first login finishes the setup with
`lishkara-setup`'s suggestions (panel buttons, shortcuts, AI models, picture
viewer, speaker sound); its log is `~/.local/state/lishkara/first-login.log`.

UEFI computers get systemd-boot; older (BIOS) ones GRUB. Swap is zram.

### Patched COSMIC

`lishkara-cosmic-applets`, `lishkara-cosmic-osd`,
`lishkara-cosmic-settings-daemon`, `lishkara-cosmic-comp` and
`lishkara-cosmic-settings` are COSMIC's packages with Lishkara's patches
(`packaging/cosmic`): a brightness slider that starts dark, the Sound
effects switch, the battery charge limit on any laptop that has one,
three-finger swipes between workspaces (COSMIC uses four), and each
display's colours ([display-colors.md](display-colors.md)). They take the stock packages' place and are built for one COSMIC
version (now 1.12.0); a COSMIC update needs them rebuilt.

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

### Releases build only what changed

pacman installs a package only when its version changes, so a release
builds only the packages whose version isn't on the `repo` release yet
(`scripts/release-plan.sh`), and adds them to the repository; the others
stay as they are. To ship a change to a package, bump its version: `pkgrel`
(or `pkgver`) in `packaging/arch/<package>/PKGBUILD`.

Each package's files are listed in `release-plan.sh` (`lishkara`: the
crates, `data`, `docs` and the scripts it installs; a patched COSMIC
package: its PKGBUILD and `packaging/cosmic/<name>`). The release records
the commit each version was built from (`built.txt` on the release) and
**fails** when a package's files changed but its version didn't, naming
the package to bump, so a change can't go out unnoticed as nothing. A
change elsewhere (the installers, which are fetched from GitHub as they
are, CI, the README) builds nothing.

To build a package again anyway (a new toolchain, a broken build), run the
workflow by hand with its name under *rebuild*.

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
- **Better, safe sound**: [Lishkara Sound Tuning](sound.md), tuned for the
  speakers and each headphone or device, with a limiter that keeps them safe.

The answers are saved in `~/.config/lishkara/lishkara.toml` (`[features]`).

## From this checkout (developers)

```sh
scripts/install-user.sh      # build and install the tools into ~/.local, add the panel buttons
scripts/build-llama.sh       # the text model server, for this CPU
scripts/install-viewer.sh    # Lishkara Viewer
lishkara-setup               # the questions
```
