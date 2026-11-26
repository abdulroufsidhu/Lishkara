# 0008: Automatic, measured model selection with deferred downloads

- **Status:** Accepted
- **Date:** 2026-11-22

## Context

Lishkara runs on everything from an i3-2100 with 4 GB to modern laptops with NPUs.
Benchmarks showed that model size and spec sheets don't predict speed. Ternary
Bonsai read input 2–2.5× slower than Qwen3 on the reference CPU.

## Decision

1. A hardware probe assigns a tier and default models at install.
2. A short on-device calibration benchmark confirms or changes the choice.
3. Models download **after** install, when on AC power, on an unmetered network and
   idle. Downloads resume, retry and are SHA-256 verified, pinned to a model
   catalog.
4. The user can change every model in Settings.

## Consequences

- Installation stays fast and offline.
- The catalog becomes a maintained artifact (files, checksums, engine versions,
  licenses).
