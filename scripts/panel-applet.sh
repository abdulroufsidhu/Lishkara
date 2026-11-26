#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-or-later
# Add or remove one of Lishkara's buttons in COSMIC's top panel, keeping every
# other applet as it is.
#   scripts/panel-applet.sh add ID left            append to the left side
#   scripts/panel-applet.sh add ID before OTHER    put it just before OTHER
#                                                  (right side's end if OTHER isn't there)
#   scripts/panel-applet.sh remove ID
set -eu
ACTION="${1:-}"
ID="${2:-}"
WHERE="${3:-left}"
OTHER="${4:-}"
CONF="${XDG_CONFIG_HOME:-$HOME/.config}/cosmic/com.system76.CosmicPanel.Panel/v1/plugins_wings"
DEFAULT=/usr/share/cosmic/com.system76.CosmicPanel.Panel/v1/plugins_wings

usage() {
    echo "usage: $0 add ID left | add ID before OTHER | remove ID" >&2
    exit 1
}
[ -n "$ID" ] || usage

case "$ACTION" in
add)
    if [ ! -s "$CONF" ]; then
        [ -s "$DEFAULT" ] || { echo "COSMIC panel isn't installed; skipping the panel button."; exit 0; }
        mkdir -p "$(dirname "$CONF")"
        cp "$DEFAULT" "$CONF"
    fi
    grep -q "\"$ID\"" "$CONF" && exit 0
    # The file is Some(([left…], [right…])).
    case "$WHERE" in
    left)
        ID="$ID" perl -0pi -e '
            if (/\A\s*Some\(\(\s*\[\s*\]/) { s/\[\s*\]/["$ENV{ID}"]/ }
            else { s/\]/, "$ENV{ID}"]/ }' "$CONF"
        ;;
    before)
        [ -n "$OTHER" ] || usage
        if grep -q "\"$OTHER\"" "$CONF"; then
            ID="$ID" OTHER="$OTHER" perl -0pi -e 's/"\Q$ENV{OTHER}\E"/"$ENV{ID}", "$ENV{OTHER}"/' "$CONF"
        else
            ID="$ID" perl -0pi -e '
                if (/\[\s*\]\s*\)\)\s*\z/) { s/\[\s*\](\s*\)\)\s*)\z/["$ENV{ID}"]$1/ }
                else { s/\](\s*\)\)\s*)\z/, "$ENV{ID}"]$1/ }' "$CONF"
        fi
        ;;
    *) usage ;;
    esac
    ;;
remove)
    [ -f "$CONF" ] || exit 0
    ID="$ID" perl -0pi -e 's/,\s*"\Q$ENV{ID}\E"//; s/"\Q$ENV{ID}\E"\s*,?\s*//' "$CONF"
    ;;
*) usage ;;
esac
