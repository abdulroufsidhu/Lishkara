# Lishkara Viewer

COSMIC's image viewer with Lishkara's features built in:
[Live Text](livetext.md#in-the-image-viewer) (select and copy the text in any
picture) and [Enhance](enhance.md) (Auto fix, Clean up, Upscale, Copy subject,
Blur background, Object eraser, hold to compare).

It's a fork of COSMIC Viewer with its own name, app ID
(`io.github.abdulroufsidhu.Lishkara.Viewer`) and settings, installed **next
to** COSMIC's viewer instead of replacing it. So COSMIC updates never break
it, COSMIC needn't be held back for it, and it works on any distro with
COSMIC's libraries, not just Arch.

Source: [lishkara-viewer](https://github.com/abdulroufsidhu/lishkara-viewer)
(GPL-3.0-only, as COSMIC Viewer). Made by Abdul Rauf Sidhu, based on COSMIC
Viewer by Bryan Hyland and System76.

## Install

```sh
scripts/install-viewer.sh                  # build it from GitHub, install for you, make it the default for pictures
scripts/install-viewer.sh --no-default     # install, but leave the default viewer alone
scripts/install-viewer.sh --source DIR     # build from a local checkout instead
scripts/install-viewer.sh --uninstall      # remove it; pictures go back to the other viewer
```

No password is needed: it installs `~/.local/bin/lishkara-viewer`, its app
entry, icon and metadata. The first build takes a few minutes (Rust, about
2 minutes on an 8-thread laptop). It needs `cargo`, `just`, `pkg-config`, `git`
and libjpeg-turbo (Arch: `pacman -S rustup just pkgconf git libjpeg-turbo`).

The AI features need Lishkara itself (`scripts/install-user.sh`); without it,
the Live Text and Enhance buttons are hidden and it works as COSMIC Viewer.

## The fork

- Branch `master` is a COSMIC Viewer release tag plus Lishkara's commits:
  first Live Text and Enhance, then the rename (name, app ID, icon, About).
- When COSMIC Viewer has a new release, it's merged in from the `upstream`
  remote (`git fetch upstream --tags && git merge epoch-X.Y.Z`). The
  Lishkara code sits in its own files where possible
  (`cosmic-viewer/src/app/{live_text,enhance,eraser}.rs`,
  `viewer-tools/src/{live_text,enhance,erase_brush}.rs`) so merges stay small.
- Pop!_OS projects don't accept AI-assisted contributions, so these changes
  stay downstream.

## Replacing the patched viewer

Before the fork, Lishkara patched COSMIC's own viewer
(`packaging/cosmic/cosmic-viewer/`, retired). To go back to COSMIC's real
viewer after installing Lishkara Viewer:

```sh
sudo pacman -S cosmic-viewer    # Arch's own build; answer Y if pacman says it's held back
```

## Testing notes

Built from the fork and installed with `--source` (2026-12-03): it installs
the four files above and nothing else, opens pictures in a nested COSMIC
session with the Live Text and Enhance buttons and its own icon in the dock,
and `--no-default` left the existing default viewer alone. Setting the
default (18 picture types) and `--uninstall` were tried on a scratch
`mimeapps.list`.
