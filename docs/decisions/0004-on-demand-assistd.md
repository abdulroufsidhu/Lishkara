# 0004: One on-demand model service over D-Bus

- **Status:** Accepted
- **Date:** 2026-11-22

## Context

Several features need models (OCR, LLM, vision, TTS). If each feature loaded its
own model, memory would multiply and battery would suffer from always-on
processes.

## Decision

A single service, **`lishkara-assistd`**, owns all models:

- It's started by **D-Bus activation** on first use and exits when idle.
- Engines load lazily and unload after per-engine idle timeouts.
- At most one large model is loaded at a time.
- Large engines run as child processes, so unloading frees all their memory.

## Alternatives considered

- **Each feature loads its own model:** duplicated memory, no global limits.
- **Always-running daemon with preloaded models:** instant responses, but costs
  GBs of RAM and battery all day.
- **Socket activation with a custom protocol:** D-Bus already provides
  activation, typing, introspection and signals.

## Consequences

- Idle cost is 0 MB. The first request pays the model load, which is hidden by
  `Prepare()` while the user is still selecting.
- One place to enforce memory, thread and power policy.
