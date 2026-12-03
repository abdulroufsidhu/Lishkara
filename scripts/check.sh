#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-or-later
#
# The checks every change must pass: formatting, lints, tests. GitHub runs
# this on every push (.github/workflows/check.yml); run it yourself before
# pushing to catch problems first.
#
#   scripts/check.sh
set -eu
cd "$(dirname "$0")/.."

echo "== Formatting"
cargo fmt --all --check
echo "== Lints"
cargo clippy --workspace --all-targets --locked -- -D warnings
echo "== Tests"
cargo test --workspace --locked
echo "All checks passed."
