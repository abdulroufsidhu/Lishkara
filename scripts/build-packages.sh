#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-or-later
#
# Build Lishkara's Arch packages (packaging/arch/*) and a pacman repository
# from them, as GitHub does for each release (.github/workflows/packages.yml).
#
#   scripts/build-packages.sh OUTDIR            the release sources (tags)
#   scripts/build-packages.sh OUTDIR --local    Lishkara from this checkout's current
#                                               branch; the viewer too from $VIEWER_DIR if set
#
# PKGVER sets the lishkara package's version (the release workflow passes
# the tag's). PACKAGES="lishkara …" builds only those; the repository then
# lists every package in OUTDIR.
#
# SYNCDEPS=1 installs each package's dependencies first (makepkg -s, with
# sudo; the release workflow does). Otherwise it needs base-devel, and each
# package's makedepends installed (makepkg runs
# without -s, so it never asks for a password). Writes OUTDIR/*.pkg.tar.zst
# and the repository database OUTDIR/lishkara.db.
set -eu
cd "$(dirname "$0")/.."
ROOT=$(pwd)

[ $# -ge 1 ] || { echo "usage: $0 OUTDIR [--local]" >&2; exit 2; }
mkdir -p "$1"
OUT=$(cd "$1" && pwd)
if [ "${2:-}" = --local ]; then
    export LISHKARA_SOURCE="git+file://$ROOT#commit=$(git rev-parse HEAD)"
    if [ -n "${VIEWER_DIR:-}" ]; then
        export VIEWER_SOURCE="git+file://$VIEWER_DIR#commit=$(git -C "$VIEWER_DIR" rev-parse HEAD)"
    fi
fi
if [ -n "${PKGVER:-}" ]; then
    sed -i "s/^pkgver=.*/pkgver=$PKGVER/" packaging/arch/lishkara/PKGBUILD
fi

ALL="lishkara-llama lishkara-viewer lishkara lishkara-cosmic-applets lishkara-cosmic-osd lishkara-cosmic-settings-daemon lishkara-cosmic-comp lishkara-cosmic-settings"
deps=""
# Build outside this checkout: a Rust package without its own [workspace]
# (cosmic-osd) would otherwise take Lishkara's Cargo.toml for its workspace.
BUILDDIR=$(mktemp -d "${TMPDIR:-/tmp}/lishkara-build.XXXXXX")
export BUILDDIR
trap 'rm -rf "$BUILDDIR"' EXIT
[ "${SYNCDEPS:-}" = 1 ] && deps="--syncdeps"
for pkg in ${PACKAGES:-$ALL}; do
    echo "== $pkg"
    (cd "packaging/arch/$pkg" && PKGDEST="$OUT" makepkg --force --cleanbuild --noconfirm $deps)
    # makepkg leaves its source and build folders next to the PKGBUILD.
    rm -rf "$BUILDDIR/$pkg" "packaging/arch/$pkg/src" "packaging/arch/$pkg/pkg" "packaging/arch/$pkg"/*/
done
rm -f "$OUT"/*-debug-*.pkg.tar.zst
# GitHub renames release files with a colon (an epoch in the version), and
# pacman then can't find them: never publish such names.
for f in "$OUT"/*.pkg.tar.zst; do
    case "$(basename "$f")" in *:*) echo "A package file name has a colon (epoch): $f" >&2; exit 1 ;; esac
done
repo-add --remove "$OUT/lishkara.db.tar.gz" "$OUT"/*.pkg.tar.zst
ls -l "$OUT"
