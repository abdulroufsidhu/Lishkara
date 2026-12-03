#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-or-later
#
# Build Lishkara's Arch packages (packaging/arch/*) and a pacman repository
# from them, as GitHub does for each release (.github/workflows/packages.yml).
#
#   scripts/build-packages.sh OUTDIR            the release sources (tags)
#   scripts/build-packages.sh OUTDIR --local    this checkout's current branch, and
#                                               ~/Work/lishkara-viewer (or $VIEWER_DIR)
#
# Needs base-devel, and each package's makedepends installed (makepkg runs
# without -s, so it never asks for a password). Writes OUTDIR/*.pkg.tar.zst
# and the repository database OUTDIR/lishkara.db.
set -eu
cd "$(dirname "$0")/.."
ROOT=$(pwd)

[ $# -ge 1 ] || { echo "usage: $0 OUTDIR [--local]" >&2; exit 2; }
mkdir -p "$1"
OUT=$(cd "$1" && pwd)
if [ "${2:-}" = --local ]; then
    export LISHKARA_SOURCE="git+file://$ROOT#branch=$(git branch --show-current)"
    viewer="${VIEWER_DIR:-$HOME/Work/lishkara-viewer}"
    export VIEWER_SOURCE="git+file://$viewer#branch=$(git -C "$viewer" branch --show-current)"
fi

for pkg in lishkara-llama lishkara-viewer lishkara; do
    echo "== $pkg"
    (cd "packaging/arch/$pkg" && PKGDEST="$OUT" makepkg --force --cleanbuild --noconfirm)
    # makepkg leaves its source and build folders next to the PKGBUILD.
    rm -rf "packaging/arch/$pkg/src" "packaging/arch/$pkg/pkg" "packaging/arch/$pkg"/*/
done
rm -f "$OUT"/*-debug-*.pkg.tar.zst
repo-add --new --remove "$OUT/lishkara.db.tar.gz" "$OUT"/*.pkg.tar.zst
ls -l "$OUT"
