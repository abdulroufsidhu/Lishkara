# 0001: Arch Linux + systemd as the base

- **Status:** Accepted
- **Date:** 2026-11-22

## Context

Lishkara needs current kernels and Mesa (they drive battery life and GPU
performance on new hardware), a fast-moving AI stack (llama.cpp, ONNX
Runtime), and easy packaging of its own components.

## Decision

Base on **Arch Linux** with **systemd**.

## Alternatives considered

- **Alpine Linux:** tiny base, but it uses musl libc. Most prebuilt ML software
  (PyTorch wheels, many ONNX Runtime and OpenVINO builds, most Python packages)
  assumes glibc, musl's allocator is slower for allocation-heavy work, and
  NVIDIA's driver doesn't support musl. The "5 MB" figure is the container
  image; a desktop install is hundreds of MB anyway.
- **Debian Stable:** very stable, but kernel, Mesa and AI packages can be 1–2 years
  old.
- **Void Linux (glibc) with runit:** lean, but systemd's `logind` (sessions,
  suspend, lid handling), user services, timers and `systemd-oomd` are all
  used by Lishkara. runit would save a few MB and add a lot of friction.

## Consequences

- Rolling release: no full-system partial upgrades (always `pacman -Syu`).
- PKGBUILDs make Lishkara's own packages simple, the way Omarchy is built.
- Packages are built for baseline x86-64 so they run on old CPUs (see
  [hardware-tiers.md](../hardware-tiers.md)).
