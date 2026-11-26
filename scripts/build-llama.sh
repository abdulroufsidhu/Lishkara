#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-or-later
#
# Build the LLM server Lishkara uses (llama-server from PrismML's llama.cpp fork,
# which adds the ternary PQ2_0 format Bonsai models need) and install it as
#   ~/.local/libexec/lishkara/llama-server
# where lishkara-assistd finds it. One static binary, no web UI, no network code.
#
#   scripts/build-llama.sh                 clone the pinned commit and build
#   LLAMA_SRC=/path/to/llama.cpp scripts/build-llama.sh
#                                          build from an existing checkout
#   PORTABLE=1 scripts/build-llama.sh      no -march=native (for packaging)
#
# Docs: docs/explain.md#the-llm-server
set -eu

REPO_URL="https://github.com/PrismML-Eng/llama.cpp"
COMMIT="d12ca13"
DEST="${HOME}/.local/libexec/lishkara"
CACHE="${XDG_CACHE_HOME:-$HOME/.cache}/lishkara"

if [ -n "${LLAMA_SRC:-}" ]; then
    SRC="$LLAMA_SRC"
else
    SRC="$CACHE/llama.cpp"
    if [ ! -d "$SRC/.git" ]; then
        mkdir -p "$CACHE"
        git clone --filter=blob:none "$REPO_URL" "$SRC"
    fi
    git -C "$SRC" fetch --quiet origin || true
    git -C "$SRC" checkout --quiet "$COMMIT"
fi

CMAKE="$(command -v cmake || true)"
[ -n "$CMAKE" ] || { echo "build-llama: cmake is required (pacman -S cmake)" >&2; exit 1; }

NATIVE=ON
[ "${PORTABLE:-0}" = 1 ] && NATIVE=OFF

BUILD="$SRC/build-lishkara"
"$CMAKE" -S "$SRC" -B "$BUILD" \
    -DCMAKE_BUILD_TYPE=Release \
    -DBUILD_SHARED_LIBS=OFF \
    -DGGML_NATIVE="$NATIVE" \
    -DLLAMA_CURL=OFF \
    -DLLAMA_BUILD_UI=OFF \
    -DLLAMA_USE_PREBUILT_UI=OFF \
    -DLLAMA_BUILD_TESTS=OFF \
    -DLLAMA_BUILD_EXAMPLES=OFF >/dev/null
"$CMAKE" --build "$BUILD" --target llama-server -j"$(nproc)"

install -Dm755 "$BUILD/bin/llama-server" "$DEST/llama-server"
strip "$DEST/llama-server" 2>/dev/null || true
echo "Installed $DEST/llama-server ($("$DEST/llama-server" --version 2>&1 | head -1))"
