#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-or-later
# Rebuild COSMIC's own packages with Lishkara's patches (packaging/cosmic/<pkg>/)
# and install them. Uses Arch's packaging for the version you have installed,
# so nothing else changes. Run it in a terminal: it asks for your password to
# install the build tools (if missing) and, at the end, the packages.
#
#   scripts/cosmic-patches.sh                  all patched packages
#   scripts/cosmic-patches.sh PKG…             only these
#   scripts/cosmic-patches.sh --no-install …   build only, print the install command
#
# A package already built for the same version is reused. A system update to
# a newer COSMIC replaces them with the stock packages; run this again then.
set -eu
ROOT=$(cd "$(dirname "$0")/.." && pwd)
WORK="${XDG_CACHE_HOME:-$HOME/.cache}/lishkara/cosmic-build"
INSTALL=1
if [ "${1:-}" = "--no-install" ]; then
    INSTALL=0
    shift
fi
[ $# -gt 0 ] || set -- $(ls "$ROOT/packaging/cosmic")
mkdir -p "$WORK"

# 1. Fetch Arch's packaging for the installed version and add the patches.
for pkg in "$@"; do
    dir="$ROOT/packaging/cosmic/$pkg"
    [ -d "$dir" ] || { echo "No Lishkara patches for $pkg" >&2; exit 1; }
    installed=$(pacman -Q "$pkg" | cut -d' ' -f2)   # e.g. 1:1.10.0-1 (or our -1.1)
    epoch_ver=${installed%-*}                       # 1:1.10.0
    case "$epoch_ver" in *:*) tag_prefix="${epoch_ver%%:*}-${epoch_ver#*:}" ;; *) tag_prefix="$epoch_ver" ;; esac

    if [ ! -d "$WORK/$pkg/.git" ]; then
        rm -rf "${WORK:?}/$pkg"
        git clone -q "https://gitlab.archlinux.org/archlinux/packaging/packages/$pkg.git" "$WORK/$pkg"
    fi
    cd "$WORK/$pkg"
    git fetch -q --tags
    # Arch's newest release of the installed version, e.g. tag 1-1.10.0-1.
    tag=$(git tag | grep "^$tag_prefix-[0-9.]*\$" | sort -V | tail -1)
    [ -n "$tag" ] || { echo "Arch has no packaging for $pkg $epoch_ver" >&2; exit 1; }
    rel=${tag##*-}
    # Our release is Arch's plus a build number (1.10.0-1.3): above Arch's, so
    # a real update still replaces it, and one higher each time the patches
    # change, so the installed build can be told apart.
    n=$(cat .lishkara-build 2>/dev/null || echo 1)
    same=$(for p in "$dir"/*.patch; do cmp -s "$p" "lishkara-$(basename "$p")" || exit 1; done && echo yes)
    # Reuse a finished build (.lishkara-version is left behind by a failed one)
    # if the patches haven't changed since.
    if [ ! -f .lishkara-version ] && [ "$same" = yes ] \
        && ls "$pkg-$epoch_ver-$rel.$n-"*.pkg.tar.zst >/dev/null 2>&1; then
        echo "$pkg $epoch_ver-$rel.$n is already built."
        continue
    fi
    [ "$same" = yes ] || n=$((n + 1))
    git checkout -q -f "$tag"
    for patch in "$dir"/*.patch; do
        name="lishkara-$(basename "$patch")"
        cp "$patch" "$name"
        sed -i "s|^source=(|source=($name |" PKGBUILD
        # Apply it right after prepare() enters the source tree.
        sed -i "/^prepare() {/,/^}/ s|^\(  cd [^ ]*\)\$|\1\n  patch -Np1 -i ../$name|" PKGBUILD
    done
    sed -i "s/^pkgrel=.*/pkgrel=$rel.$n/" PKGBUILD
    updpkgsums
    echo "$n" > .lishkara-build
    echo "$epoch_ver-$rel.$n" > .lishkara-version
done

# 2. Build tools: install what's missing, remove it again at the end.
missing=""
for pkg in "$@"; do
    deps=$(cd "$WORK/$pkg" && makepkg --printsrcinfo | sed -n 's/^\s*makedepends = //p')
    # shellcheck disable=SC2086
    missing="$missing $(pacman -T $deps || true)"
done
missing=$(echo $missing)
if [ -n "$missing" ]; then
    echo "Installing build tools: $missing"
    # shellcheck disable=SC2086
    sudo pacman -S --needed --asdeps --noconfirm $missing
fi

# 3. Build.
for pkg in "$@"; do
    cd "$WORK/$pkg"
    [ -f .lishkara-version ] || continue   # already built
    echo "Building $pkg $(cat .lishkara-version) with Lishkara's patches…"
    makepkg --force --cleanbuild --noconfirm
    rm .lishkara-version
done

# 4. Install (one password prompt), then remove the build tools we added.
files=""
for pkg in "$@"; do
    # The newest build (sort -V puts 1.10 after 1.9).
    files="$files $(ls "$WORK/$pkg/$pkg"-[0-9]*.pkg.tar.zst | sort -V | tail -1)"
done
if [ "$INSTALL" = 1 ]; then
    # shellcheck disable=SC2086
    sudo sh -c "pacman -U --noconfirm $files${missing:+ && pacman -Rns --noconfirm $missing}"
    echo "Done. Log out and back in (or restart COSMIC) to use them."
else
    echo "Built. Install with:"
    echo "  sudo pacman -U$files"
fi
