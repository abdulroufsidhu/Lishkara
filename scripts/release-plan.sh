#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-or-later
#
# Which packages a release has to build: those whose version isn't in the
# repository yet. pacman only installs a package when its version changes,
# so rebuilding one whose version is already published gives nobody
# anything; the others are reused as they are.
#
#   scripts/release-plan.sh ASSETS BUILT
#
# ASSETS: the names of the files on the "repo" release, one a line.
# BUILT:  the release's built.txt (may be missing): "package version commit"
#         a line, the commit each published version was built from.
#
# Prints the packages to build, one a line. Fails when a package's files
# changed since its published version was built, but its version didn't:
# that change would never reach anyone. Bump its pkgrel (or pkgver).
#
# REBUILD="pkg …" builds those even so (a new toolchain, a broken build).
set -eu
cd "$(dirname "$0")/.."
ASSETS=$1
BUILT=${2:-/dev/null}
[ -r "$BUILT" ] || BUILT=/dev/null

# The files each package is made from; a change anywhere else (installers,
# CI, the README) builds nothing.
inputs() {
    case "$1" in
        lishkara)
            echo Cargo.toml Cargo.lock crates data docs scripts/lishkara-setup \
                scripts/lishkara-sound scripts/lishkara-battery scripts/panel-applet.sh \
                packaging/arch/lishkara ;;
        lishkara-cosmic-*)
            echo "packaging/arch/$1 packaging/cosmic/${1#lishkara-}" ;;
        *)
            # Their sources are pinned in the PKGBUILD (a commit, a tag).
            echo "packaging/arch/$1" ;;
    esac
}

bad=""
for dir in packaging/arch/*/; do
    pkg=$(basename "$dir")
    file=$( (cd "$dir" && makepkg --packagelist) | xargs -n1 basename | grep -v -- '-debug-' | head -1)
    version=${file#"$pkg"-}
    version=${version%-*.pkg.tar.zst}
    case " ${REBUILD:-} " in *" $pkg "*) echo "$pkg"; continue ;; esac
    if ! grep -qxF "$file" "$ASSETS"; then
        echo "$pkg"
        continue
    fi
    # Published: make sure nothing it's made from changed since.
    commit=$(awk -v p="$pkg" -v v="$version" '$1 == p && $2 == v {print $3}' "$BUILT" | tail -1)
    [ -n "$commit" ] || continue
    if git cat-file -e "$commit^{commit}" 2>/dev/null; then
        # shellcheck disable=SC2046
        if ! git diff --quiet "$commit" HEAD -- $(inputs "$pkg"); then
            bad="$bad $pkg"
            echo "$pkg $version is published, but its files changed since $commit:" >&2
            # shellcheck disable=SC2046
            git diff --stat "$commit" HEAD -- $(inputs "$pkg") | tail -1 >&2
        fi
    fi
done
if [ -n "$bad" ]; then
    echo "Bump the version (pkgrel) of:$bad; or rebuild with REBUILD=\"…\"." >&2
    exit 1
fi
