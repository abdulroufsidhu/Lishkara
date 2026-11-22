#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-or-later
# Remove everything install-user.sh installed. Keeps ~/.config/noor and
# downloaded models (~/.local/share/noor) unless --purge is given.
set -eu
BINDIR="${HOME}/.local/bin"
UNITDIR="${XDG_CONFIG_HOME:-$HOME/.config}/systemd/user"
DBUSDIR="${XDG_DATA_HOME:-$HOME/.local/share}/dbus-1/services"

systemctl --user stop noor-assistd.service 2>/dev/null || true
systemctl --user disable --now noor-models-sync.timer 2>/dev/null || true
for bin in noor-assistd noorctl noor-hwprobe noor-shell noor-assist noor-launcher; do
    rm -f "$BINDIR/$bin"
done
rm -f "$UNITDIR/noor-assistd.service" "$UNITDIR/noor-models-sync.service" \
    "$UNITDIR/noor-models-sync.timer" "$DBUSDIR/io.github.abdulroufsidhu.Noor.Assist.service"
rm -rf "$HOME/.local/libexec/noor"
systemctl --user daemon-reload
busctl --user call org.freedesktop.DBus /org/freedesktop/DBus org.freedesktop.DBus ReloadConfig >/dev/null || true

if [ "${1:-}" = "--purge" ]; then
    rm -rf "${XDG_CONFIG_HOME:-$HOME/.config}/noor" "${XDG_DATA_HOME:-$HOME/.local/share}/noor" \
        "${XDG_STATE_HOME:-$HOME/.local/state}/noor"
    echo "Removed Noor, its config and its models."
else
    echo "Removed Noor. Config (~/.config/noor) and models (~/.local/share/noor) were kept; use --purge to delete them."
fi
