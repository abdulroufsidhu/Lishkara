#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-or-later
#
# Build and install Lishkara Viewer (COSMIC's image viewer with Live Text and
# Enhance) for the current user, next to COSMIC's own viewer, and make it the
# default for pictures. No root needed; COSMIC updates don't touch it.
#
#   scripts/install-viewer.sh                    # from GitHub (VIEWER_REF, default master)
#   scripts/install-viewer.sh --source DIR       # from a local checkout
#   scripts/install-viewer.sh --no-default       # don't make it the default for pictures
#   scripts/install-viewer.sh --uninstall
#
# Installs ~/.local/bin/lishkara-viewer, its app entry, icon and metadata.
# Building takes a few minutes the first time. Docs: docs/viewer.md
set -eu

REPO="${VIEWER_REPO:-https://github.com/abdulroufsidhu/lishkara-viewer.git}"
REF="${VIEWER_REF:-master}"
APPID=io.github.abdulroufsidhu.Lishkara.Viewer
PREFIX="$HOME/.local"
DATA="${XDG_DATA_HOME:-$HOME/.local/share}"
MIMEAPPS="${XDG_CONFIG_HOME:-$HOME/.config}/mimeapps.list"
CACHE="${XDG_CACHE_HOME:-$HOME/.cache}/lishkara"

source=""
default=1
while [ $# -gt 0 ]; do
    case "$1" in
        --source) source="$2"; shift ;;
        --no-default) default=0 ;;
        --uninstall)
            rm -f "$PREFIX/bin/lishkara-viewer" \
                "$DATA/applications/$APPID.desktop" \
                "$DATA/icons/hicolor/scalable/apps/$APPID.svg" \
                "$DATA/metainfo/$APPID.metainfo.xml"
            # Pictures go back to whatever else handles them.
            [ -f "$MIMEAPPS" ] && sed -i "s/$APPID\.desktop;\?//g; /^[^=]*=\$/d" "$MIMEAPPS"
            update-desktop-database -q "$DATA/applications" 2>/dev/null || true
            echo "Lishkara Viewer removed."
            exit 0 ;;
        *) echo "Unknown option: $1" >&2; exit 2 ;;
    esac
    shift
done

for tool in cargo just pkg-config git; do
    command -v "$tool" >/dev/null || { echo "Needs $tool (Arch: pacman -S rustup just pkgconf git)" >&2; exit 1; }
done
pkg-config --exists libturbojpeg || { echo "Needs libjpeg-turbo (Arch: pacman -S libjpeg-turbo)" >&2; exit 1; }

# 1. The source.
if [ -z "$source" ]; then
    source="$CACHE/src/lishkara-viewer"
    if [ -d "$source/.git" ]; then
        git -C "$source" fetch -q origin
    else
        git clone -q "$REPO" "$source"
    fi
    git -C "$source" checkout -q -f "origin/$REF" 2>/dev/null || git -C "$source" checkout -q -f "$REF"
fi
cd "$source"

# 2. Build (the system's libjpeg-turbo, as Arch's own package does).
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$CACHE/viewer-build}"
export TURBOJPEG_SOURCE=pkg-config TURBOJPEG_DYNAMIC=1
just build-release

# 3. Install for this user. The app entry gets the full path, because
#    ~/.local/bin isn't always on the desktop's PATH.
just prefix="$PREFIX" install
sed -i "s|^Exec=lishkara-viewer|Exec=$PREFIX/bin/lishkara-viewer|" "$DATA/applications/$APPID.desktop"
update-desktop-database -q "$DATA/applications" 2>/dev/null || true

# 4. The default for every picture type it opens.
if [ "$default" = 1 ]; then
    types=$(sed -n 's/^MimeType=//p' "$DATA/applications/$APPID.desktop" | tr ';' ' ')
    # shellcheck disable=SC2086
    xdg-mime default "$APPID.desktop" $types
    echo "Lishkara Viewer installed and set as the default for pictures."
else
    echo "Lishkara Viewer installed."
fi
