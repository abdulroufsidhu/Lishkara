#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-or-later
# Remove everything install-user.sh installed. Keeps ~/.config/lishkara and
# downloaded models (~/.local/share/lishkara) unless --purge is given.
set -eu
BINDIR="${HOME}/.local/bin"
UNITDIR="${XDG_CONFIG_HOME:-$HOME/.config}/systemd/user"
DBUSDIR="${XDG_DATA_HOME:-$HOME/.local/share}/dbus-1/services"

systemctl --user stop lishkara-assistd.service 2>/dev/null || true
systemctl --user disable --now lishkara-models-sync.timer 2>/dev/null || true
systemctl --user disable --now lishkara-sound-watch.service lishkara-sound-engine.service 2>/dev/null || true
for bin in lishkara-assistd lishkaractl lishkara-hwprobe lishkara-shell lishkara-assist lishkara-launcher lishkara-clipboard lishkara-clipboard-applet lishkara-livetext lishkara-agent lishkara-agents-applet lishkara-settings lishkara-sound-tuning lishkara-setup lishkara-sound lishkara-battery; do
    rm -f "$BINDIR/$bin"
done
rm -f "$UNITDIR/lishkara-assistd.service" "$UNITDIR/lishkara-models-sync.service" \
    "$UNITDIR/lishkara-models-sync.timer" "$UNITDIR/lishkara-sound-watch.service" "$UNITDIR/lishkara-sound-engine.service" "$DBUSDIR/io.github.abdulroufsidhu.Lishkara.Assist.service"
rm -rf "$HOME/.local/libexec/lishkara" "${XDG_DATA_HOME:-$HOME/.local/share}/lishkara/setup"
# Lishkara Viewer, if it was installed (scripts/install-viewer.sh).
"$(dirname "$0")/install-viewer.sh" --uninstall >/dev/null
rm -f "${XDG_DATA_HOME:-$HOME/.local/share}/applications/io.github.abdulroufsidhu.Lishkara.Clipboard.desktop" \
    "${XDG_DATA_HOME:-$HOME/.local/share}/applications/io.github.abdulroufsidhu.Lishkara.LiveText.desktop" \
    "${XDG_DATA_HOME:-$HOME/.local/share}/applications/io.github.abdulroufsidhu.Lishkara.ClipboardApplet.desktop" \
    "${XDG_DATA_HOME:-$HOME/.local/share}/applications/io.github.abdulroufsidhu.Lishkara.AgentsApplet.desktop" \
    "${XDG_DATA_HOME:-$HOME/.local/share}/applications/io.github.abdulroufsidhu.Lishkara.Settings.desktop" \
    "${XDG_DATA_HOME:-$HOME/.local/share}/applications/io.github.abdulroufsidhu.Lishkara.SoundTuning.desktop" \
    "${XDG_DATA_HOME:-$HOME/.local/share}/icons/hicolor/symbolic/apps/lishkara-agents-symbolic.svg" \
    "${XDG_DATA_HOME:-$HOME/.local/share}/icons/hicolor/symbolic/apps/lishkara-live-text-symbolic.svg" \
    "${XDG_DATA_HOME:-$HOME/.local/share}/icons/hicolor/symbolic/apps/lishkara-enhance-symbolic.svg" \
    "${XDG_DATA_HOME:-$HOME/.local/share}/icons/hicolor/symbolic/apps/lishkara-compare-symbolic.svg" \
    "${XDG_DATA_HOME:-$HOME/.local/share}/icons/hicolor/symbolic/apps/lishkara-brush-symbolic.svg" \
    "${XDG_CONFIG_HOME:-$HOME/.config}/autostart/lishkara-clipboard-watch.desktop" \
    "${XDG_CONFIG_HOME:-$HOME/.config}/autostart/lishkara-agent-crashes.desktop"
"$(dirname "$0")/panel-applet.sh" remove io.github.abdulroufsidhu.Lishkara.ClipboardApplet
"$(dirname "$0")/panel-applet.sh" remove io.github.abdulroufsidhu.Lishkara.AgentsApplet
# Lishkara's shortcuts (Super+V, Super+Shift+A) come out; the file goes only if
# nothing else of yours is in it.
keys="${XDG_CONFIG_HOME:-$HOME/.config}/cosmic/com.system76.CosmicSettings.Shortcuts/v1/custom"
if [ -f "$keys" ]; then
    awk '
        /^    \($/ { block = $0 "\n"; inblock = 1; next }
        inblock { block = block $0 "\n"
                  if ($0 ~ /^    \): /) { inblock = 0
                      if ($0 !~ /\/lishkara-(clipboard|agent)"\),$/) printf "%s", block }
                  next }
        { print }' "$keys" > "$keys.new" && mv "$keys.new" "$keys"
    grep -q Spawn "$keys" || rm -f "$keys"
fi
systemctl --user daemon-reload
busctl --user call org.freedesktop.DBus /org/freedesktop/DBus org.freedesktop.DBus ReloadConfig >/dev/null || true

if [ "${1:-}" = "--purge" ]; then
    rm -rf "${XDG_CONFIG_HOME:-$HOME/.config}/lishkara" "${XDG_DATA_HOME:-$HOME/.local/share}/lishkara" \
        "${XDG_STATE_HOME:-$HOME/.local/state}/lishkara"
    echo "Removed Lishkara, its config and its models."
else
    echo "Removed Lishkara. Config (~/.config/lishkara) and models (~/.local/share/lishkara) were kept; use --purge to delete them."
fi
