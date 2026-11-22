# 0009: Run the text model as a llama-server child process

- **Status:** accepted
- **Date:** 2026-11-23

## Context

Milestone 2 needs a local language model for Explain, Summarize, Translate and
Ask. The models we want (Ternary Bonsai in `PQ2_0`, Qwen3 in `Q4_K_M`) run on
llama.cpp, and the Bonsai format only exists in PrismML's fork. Options:

1. **Link llama.cpp into `assistd`** through Rust bindings (e.g. `llama-cpp-2`).
2. **Run `llama-server` as a child process** and talk HTTP to it.
3. A different runtime (ONNX Runtime, candle).

## Decision

Option 2. `assistd` starts `llama-server` from the PrismML fork on demand,
on a **Unix socket** in a private (`0700`) runtime directory, with a
parent-death signal, and stops it when idle.

## Consequences

Good:

- **Any llama.cpp fork works unchanged.** The bindings crates vendor upstream
  llama.cpp, which can't load `PQ2_0`. Switching forks or updating is a
  rebuild of one binary (`scripts/build-llama.sh`), with no Rust changes.
- **Unloading really frees memory.** When the process exits, all its memory is
  returned, with no allocator caching (compare OCR, which needed
  `malloc_trim`, see [assistd](../assistd.md)).
- **Crash isolation.** A model or kernel bug kills the server, not `assistd`;
  the next request starts a fresh one.
- **Streaming, chat templates and sampling come for free**, from the
  OpenAI-compatible API.

Costs:

- **Start-up cost per model switch:** 0.57 s (Bonsai 1.7B) to 0.98 s
  (Qwen3 1.7B) on the reference laptop. Routing includes this cost in its
  prediction.
- **One more binary to build and ship**, 15.7 MB static (no shared libraries).
- **A small HTTP client** in `assistd` (`http.rs`, ~150 lines) instead of a
  library dependency.

Security: there's no TCP port, so web pages and other users can't reach the
model. The socket directory is only accessible by the user.

Rejected:

- **Option 1:** blocked by the fork's format, and it ties `assistd`'s memory and
  crashes to the model.
- **Option 3:** no runtime there runs ternary `PQ2_0` efficiently on CPU today.
