#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-or-later
# Install Noor for the current user (no root needed):
#   binaries      → ~/.local/bin
#   systemd unit  → ~/.config/systemd/user/noor-assistd.service
#   D-Bus file    → ~/.local/share/dbus-1/services/
#   default config→ ~/.config/noor/noor.toml (only if it doesn't exist)
# Undo with scripts/uninstall-user.sh
set -eu
cd "$(dirname "$0")/.."

BINDIR="${HOME}/.local/bin"
UNITDIR="${XDG_CONFIG_HOME:-$HOME/.config}/systemd/user"
DBUSDIR="${XDG_DATA_HOME:-$HOME/.local/share}/dbus-1/services"
CONFDIR="${XDG_CONFIG_HOME:-$HOME/.config}/noor"

cargo build --release --bins

for bin in noor-assistd noorctl noor-hwprobe noor-shell; do
    install -Dm755 "target/release/$bin" "$BINDIR/$bin"
done
mkdir -p "$UNITDIR" "$DBUSDIR"
sed "s|@BINDIR@|$BINDIR|g" data/systemd/noor-assistd.service.in > "$UNITDIR/noor-assistd.service"
sed "s|@BINDIR@|$BINDIR|g" data/dbus/io.github.abdulroufsidhu.Noor.Assist.service.in \
    > "$DBUSDIR/io.github.abdulroufsidhu.Noor.Assist.service"
if [ ! -e "$CONFDIR/noor.toml" ]; then
    install -Dm644 data/config/noor.toml "$CONFDIR/noor.toml"
fi

systemctl --user daemon-reload
# Make the session bus notice the new activation file.
busctl --user call org.freedesktop.DBus /org/freedesktop/DBus org.freedesktop.DBus ReloadConfig >/dev/null

echo "Installed to $BINDIR."
echo "Next: noorctl models install ocr"
echo "Hotkey (Hyprland): bind = SUPER SHIFT, T, exec, noorctl ocr"
