#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-or-later
#
# Run a COSMIC desktop in a window inside your current Wayland desktop, to try
# Lishkara's COSMIC tools without logging out. Close the window to end it.
#
#   scripts/dev-cosmic.sh
#
# COSMIC normally copies its settings into your systemd user environment
# (WAYLAND_DISPLAY, XDG_CURRENT_DESKTOP). From a nested session that would
# make apps you start on your real desktop open inside this window. So it
# runs with a do-nothing `systemctl` first on PATH and a private D-Bus
# session bus: nothing leaks out. Your theme settings aren't touched either.
#
# Find its Wayland socket to run programs inside it:
#   ss -xlp | grep cosmic-comp      → /run/user/1000/wayland-N
#   WAYLAND_DISPLAY=wayland-N lishkara-clipboard
#
# Docs: docs/trying-lishkara.md
set -eu

if [ -z "${WAYLAND_DISPLAY:-}" ]; then
    echo "dev-cosmic: run this from inside a Wayland desktop (it opens a window)." >&2
    exit 1
fi
command -v cosmic-session >/dev/null || {
    echo "dev-cosmic: COSMIC is not installed (sudo pacman -S cosmic)." >&2
    exit 1
}

shim="${XDG_RUNTIME_DIR:-/tmp}/lishkara-dev-cosmic"
mkdir -p "$shim"
printf '#!/bin/sh\nexit 0\n' > "$shim/systemctl"
chmod +x "$shim/systemctl"

export PATH="$shim:$PATH"
export XDG_CURRENT_DESKTOP=COSMIC XDG_SESSION_DESKTOP=COSMIC XDG_SESSION_TYPE=wayland
export DCONF_PROFILE=/usr/share/dconf/profile/cosmic
unset HYPRLAND_INSTANCE_SIGNATURE DISPLAY
exec dbus-run-session -- cosmic-session
