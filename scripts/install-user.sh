#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-or-later
# Install Noor for the current user (no root needed):
#   binaries      → ~/.local/bin
#   systemd unit  → ~/.config/systemd/user/noor-assistd.service
#   D-Bus file    → ~/.local/share/dbus-1/services/
#   default config→ ~/.config/noor/noor.toml (only if it doesn't exist)
#   clipboard     → app entry, COSMIC-only autostart of the recorder, and a
#                   Super+V COSMIC shortcut (only if you have no custom ones)
# Undo with scripts/uninstall-user.sh
set -eu
cd "$(dirname "$0")/.."

BINDIR="${HOME}/.local/bin"
UNITDIR="${XDG_CONFIG_HOME:-$HOME/.config}/systemd/user"
DBUSDIR="${XDG_DATA_HOME:-$HOME/.local/share}/dbus-1/services"
CONFDIR="${XDG_CONFIG_HOME:-$HOME/.config}/noor"
APPDIR="${XDG_DATA_HOME:-$HOME/.local/share}/applications"
AUTODIR="${XDG_CONFIG_HOME:-$HOME/.config}/autostart"
COSMIC_KEYS="${XDG_CONFIG_HOME:-$HOME/.config}/cosmic/com.system76.CosmicSettings.Shortcuts/v1/custom"

cargo build --release --bins

for bin in noor-assistd noorctl noor-hwprobe noor-shell noor-assist noor-launcher noor-clipboard; do
    install -Dm755 "target/release/$bin" "$BINDIR/$bin"
done
mkdir -p "$UNITDIR" "$DBUSDIR"
sed "s|@BINDIR@|$BINDIR|g" data/systemd/noor-assistd.service.in > "$UNITDIR/noor-assistd.service"
sed "s|@BINDIR@|$BINDIR|g" data/systemd/noor-models-sync.service.in > "$UNITDIR/noor-models-sync.service"
install -m644 data/systemd/noor-models-sync.timer "$UNITDIR/noor-models-sync.timer"
sed "s|@BINDIR@|$BINDIR|g" data/dbus/io.github.abdulroufsidhu.Noor.Assist.service.in \
    > "$DBUSDIR/io.github.abdulroufsidhu.Noor.Assist.service"
if [ ! -e "$CONFDIR/noor.toml" ]; then
    install -Dm644 data/config/noor.toml "$CONFDIR/noor.toml"
fi
mkdir -p "$APPDIR" "$AUTODIR"
sed "s|@BINDIR@|$BINDIR|g" data/applications/io.github.abdulroufsidhu.Noor.Clipboard.desktop.in \
    > "$APPDIR/io.github.abdulroufsidhu.Noor.Clipboard.desktop"
sed "s|@BINDIR@|$BINDIR|g" data/autostart/noor-clipboard-watch.desktop.in \
    > "$AUTODIR/noor-clipboard-watch.desktop"
# COSMIC keeps custom shortcuts in one file; never overwrite the user's own.
if [ ! -s "$COSMIC_KEYS" ]; then
    mkdir -p "$(dirname "$COSMIC_KEYS")"
    sed "s|@BINDIR@|$BINDIR|g" data/cosmic/shortcuts-custom.ron.in > "$COSMIC_KEYS"
elif ! grep -q noor-clipboard "$COSMIC_KEYS"; then
    echo "Add Super+V → noor-clipboard in COSMIC Settings → Keyboard → Custom shortcuts."
fi

systemctl --user daemon-reload
# Make the session bus notice the new activation file.
busctl --user call org.freedesktop.DBus /org/freedesktop/DBus org.freedesktop.DBus ReloadConfig >/dev/null

echo "Installed to $BINDIR."
if [ ! -x "$HOME/.local/libexec/noor/llama-server" ] && ! command -v llama-server >/dev/null; then
    echo "The text model server is missing (needed for Explain): run scripts/build-llama.sh"
fi
echo "Models:  noorctl models install ocr && noorctl models install explain"
echo "         (or let the timer fetch them: systemctl --user enable --now noor-models-sync.timer)"
echo "Hotkeys (Hyprland, hyprlang syntax; see docs/launcher.md for Lua configs):"
echo "  bind = SUPER, SPACE, exec, noor-launcher                # app launcher"
echo "  bind = SUPER SHIFT, T, exec, noorctl ocr               # copy text from screen"
echo "  bind = SUPER SHIFT, X, exec, noor-assist --region      # explain part of the screen"
echo "  bind = SUPER SHIFT, A, exec, noor-assist --selection   # explain selected text"
