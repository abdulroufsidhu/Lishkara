#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-or-later
# Install Lishkara for the current user (no root needed):
#   binaries      → ~/.local/bin
#   systemd unit  → ~/.config/systemd/user/lishkara-assistd.service
#   D-Bus file    → ~/.local/share/dbus-1/services/
#   default config→ ~/.config/lishkara/lishkara.toml (only if it doesn't exist)
#   clipboard     → app entry, a button in COSMIC's top panel, COSMIC-only autostart of the recorder, and a
#                   Super+V COSMIC shortcut (only if you have no custom ones)
#   AI agents     → a button in COSMIC's top panel, a Super+Shift+A COSMIC shortcut, and COSMIC-only
#                   crash help (lishkara-agent watch-crashes)
# Undo with scripts/uninstall-user.sh
set -eu
cd "$(dirname "$0")/.."

BINDIR="${HOME}/.local/bin"
UNITDIR="${XDG_CONFIG_HOME:-$HOME/.config}/systemd/user"
DBUSDIR="${XDG_DATA_HOME:-$HOME/.local/share}/dbus-1/services"
CONFDIR="${XDG_CONFIG_HOME:-$HOME/.config}/lishkara"
APPDIR="${XDG_DATA_HOME:-$HOME/.local/share}/applications"
AUTODIR="${XDG_CONFIG_HOME:-$HOME/.config}/autostart"
ICONDIR="${XDG_DATA_HOME:-$HOME/.local/share}/icons/hicolor/symbolic/apps"
COSMIC_KEYS="${XDG_CONFIG_HOME:-$HOME/.config}/cosmic/com.system76.CosmicSettings.Shortcuts/v1/custom"

cargo build --release --bins

for bin in lishkara-assistd lishkaractl lishkara-hwprobe lishkara-shell lishkara-assist lishkara-launcher lishkara-clipboard lishkara-clipboard-applet lishkara-agent lishkara-agents-applet lishkara-settings lishkara-sound-tuning; do
    install -Dm755 "target/release/$bin" "$BINDIR/$bin"
done
mkdir -p "$UNITDIR" "$DBUSDIR"
sed "s|@BINDIR@|$BINDIR|g" data/systemd/lishkara-assistd.service.in > "$UNITDIR/lishkara-assistd.service"
sed "s|@BINDIR@|$BINDIR|g" data/systemd/lishkara-models-sync.service.in > "$UNITDIR/lishkara-models-sync.service"
sed "s|@BINDIR@|$BINDIR|g" data/systemd/lishkara-sound-watch.service.in > "$UNITDIR/lishkara-sound-watch.service"
sed "s|@BINDIR@|$BINDIR|g" data/systemd/lishkara-sound-engine.service.in > "$UNITDIR/lishkara-sound-engine.service"
install -m644 data/systemd/lishkara-models-sync.timer "$UNITDIR/lishkara-models-sync.timer"
sed "s|@BINDIR@|$BINDIR|g" data/dbus/io.github.abdulroufsidhu.Lishkara.Assist.service.in \
    > "$DBUSDIR/io.github.abdulroufsidhu.Lishkara.Assist.service"
if [ ! -e "$CONFDIR/lishkara.toml" ]; then
    install -Dm644 data/config/lishkara.toml "$CONFDIR/lishkara.toml"
fi
mkdir -p "$APPDIR" "$AUTODIR"
sed "s|@BINDIR@|$BINDIR|g" data/applications/io.github.abdulroufsidhu.Lishkara.Clipboard.desktop.in \
    > "$APPDIR/io.github.abdulroufsidhu.Lishkara.Clipboard.desktop"
sed "s|@BINDIR@|$BINDIR|g" data/applications/io.github.abdulroufsidhu.Lishkara.SoundTuning.desktop.in \
    > "$APPDIR/io.github.abdulroufsidhu.Lishkara.SoundTuning.desktop"
sed "s|@BINDIR@|$BINDIR|g" data/applications/io.github.abdulroufsidhu.Lishkara.Settings.desktop.in \
    > "$APPDIR/io.github.abdulroufsidhu.Lishkara.Settings.desktop"
sed "s|@BINDIR@|$BINDIR|g" data/applications/io.github.abdulroufsidhu.Lishkara.ClipboardApplet.desktop.in \
    > "$APPDIR/io.github.abdulroufsidhu.Lishkara.ClipboardApplet.desktop"
# Live Text and Enhance are in Lishkara Viewer (scripts/install-viewer.sh);
# the old Live Text app is gone, remove it if an earlier install left it.
rm -f "$BINDIR/lishkara-livetext" "$APPDIR/io.github.abdulroufsidhu.Lishkara.LiveText.desktop"
update-desktop-database "$APPDIR" 2>/dev/null || true
sed "s|@BINDIR@|$BINDIR|g" data/autostart/lishkara-clipboard-watch.desktop.in \
    > "$AUTODIR/lishkara-clipboard-watch.desktop"
# Icons (AI agents button, Live Text in the image viewer).
for svg in data/icons/*.svg; do
    install -Dm644 "$svg" "$ICONDIR/$(basename "$svg")"
done
# AI agents: the panel button's entry, and crash help.
sed "s|@BINDIR@|$BINDIR|g" data/applications/io.github.abdulroufsidhu.Lishkara.AgentsApplet.desktop.in \
    > "$APPDIR/io.github.abdulroufsidhu.Lishkara.AgentsApplet.desktop"
sed "s|@BINDIR@|$BINDIR|g" data/autostart/lishkara-agent-crashes.desktop.in \
    > "$AUTODIR/lishkara-agent-crashes.desktop"
# lishkara-setup: the per-user part (panel buttons, shortcuts, AI features,
# models). Here only the buttons and shortcuts; run it yourself for the rest.
install -Dm755 scripts/lishkara-setup "$BINDIR/lishkara-setup"
install -Dm755 scripts/lishkara-sound "$BINDIR/lishkara-sound"
install -Dm755 scripts/lishkara-battery "$BINDIR/lishkara-battery"
SETUPDIR="${XDG_DATA_HOME:-$HOME/.local/share}/lishkara/setup"
install -Dm755 scripts/panel-applet.sh "$SETUPDIR/panel-applet.sh"
install -Dm644 data/cosmic/shortcuts-custom.ron.in "$SETUPDIR/shortcuts-custom.ron.in"
install -Dm644 data/config/lishkara.toml "$SETUPDIR/lishkara.toml"
"$BINDIR/lishkara-setup" --desktop-only

echo "Installed to $BINDIR. Choose the AI features and download their models: lishkara-setup"
if [ ! -x "$HOME/.local/libexec/lishkara/llama-server" ] && ! command -v llama-server >/dev/null; then
    echo "The text model server is missing (needed for Explain): run scripts/build-llama.sh"
fi
echo "AI agents: Super+Shift+A or the ✦ button in COSMIC's panel (lishkara-agent --help)"
echo "Hotkeys (Hyprland, hyprlang syntax; see docs/launcher.md for Lua configs):"
echo "  bind = SUPER, SPACE, exec, lishkara-launcher                # app launcher"
echo "  bind = SUPER SHIFT, T, exec, lishkaractl ocr               # copy text from screen"
echo "  bind = SUPER SHIFT, X, exec, lishkara-assist --region      # explain part of the screen"
echo "  bind = SUPER SHIFT, A, exec, lishkara-assist --selection   # explain selected text"
