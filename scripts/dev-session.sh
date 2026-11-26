#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-or-later
#
# Try Lishkara without touching your desktop: opens a nested Hyprland session in a
# window, running the Lishkara bar and OCR hotkey built from this repository.
# Close the window (or Alt+Shift+E inside it) to end the session.
#
#   scripts/dev-session.sh              build, sync the user install, launch
#   scripts/dev-session.sh --no-build   launch with what's already built
#
# Docs: docs/trying-lishkara.md
set -eu
cd "$(dirname "$0")/.."
REPO="$(pwd)"
BUILD=1
[ "${1:-}" = "--no-build" ] && BUILD=0

if [ -z "${WAYLAND_DISPLAY:-}" ]; then
    echo "dev-session: run this from inside a Wayland desktop (it opens a window)." >&2
    exit 1
fi
command -v Hyprland >/dev/null || { echo "dev-session: Hyprland is not installed." >&2; exit 1; }

if [ "$BUILD" = 1 ]; then
    echo "==> Building and syncing the user install (so D-Bus starts this build of lishkara-assistd)"
    ./scripts/install-user.sh >/dev/null
    # A previous lishkara-assistd may still be running the old build.
    systemctl --user stop lishkara-assistd.service 2>/dev/null || true
fi

echo "==> Making sure the OCR models are installed"
"$REPO/target/release/lishkaractl" models install ocr 2>&1 | tr '\r' '\n' | grep -E 'done|error' || true

# Binaries from this checkout come first inside the nested session.
PATH="$REPO/target/release:$PATH"
LISHKARA_DEV_WELCOME="$REPO/data/dev-session/welcome.txt"
LISHKARA_DEV_FIXTURE="$REPO/tests/fixtures/dialog.png"
export PATH LISHKARA_DEV_WELCOME LISHKARA_DEV_FIXTURE

echo "==> Starting the nested session (close its window to quit)"
# start-hyprland is Hyprland's recommended launcher (it adds a crash watchdog).
if command -v start-hyprland >/dev/null; then
    exec start-hyprland -- --config "$REPO/data/dev-session/hyprland.lua"
fi
exec Hyprland --config "$REPO/data/dev-session/hyprland.lua"
