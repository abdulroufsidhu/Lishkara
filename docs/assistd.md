# assistd: the model service

`lishkara-assistd` owns every local AI model. Clients never load models
themselves; they call `assistd` over D-Bus. API reference:
[architecture.md](architecture.md#d-bus-api-v1).

## Lifecycle

```
   (not running: 0 MB)
        │ first D-Bus call to io.github.abdulroufsidhu.Lishkara.Assist
        ▼
   dbus-daemon → systemd --user start lishkara-assistd.service
        │
        ▼
   running, no engines loaded (5.3 MB measured)
        │ Prepare("ocr") or Ocr(...)
        ▼
   OCR engine loading → ready
        │ no OCR requests for engine_idle_seconds (default 300)
        ▼
   OCR engine unloaded
        │ nothing loaded and no requests for exit_idle_seconds (default 600)
        ▼
   process exits → (not running: 0 MB)
```

- **Activation:** `data/dbus/io.github.abdulroufsidhu.Lishkara.Assist.service`
  tells the session bus to start `lishkara-assistd.service` (a systemd user unit)
  when the name is first requested.
- **Concurrent requests:** while an engine is loading, requests wait for it
  instead of starting a second load.
- **Crash safety:** systemd restarts the service on failure
  (`Restart=on-failure`), and clients retry once.

## Engines

| Feature | Engine | Status | Memory while loaded |
|---|---|---|---|
| `ocr` | [`ocrs`](https://github.com/robertknight/ocrs) (pure Rust, RTen runtime) | **Working** | ~78 MB RSS, peak ~170 MB while recognizing |
| `explain` | `llama-server` child process (PrismML llama.cpp fork), see [explain](explain.md) | **Working** | 781 MB (Bonsai 1.7B); up to 2 GB (Qwen3 1.7B, long input, half of it reclaimable file mapping) |
| `describe` | Vision model via `llama-server --mmproj` | Milestone 4 | 0.6–3.4 GB |
| `speak` | Pocket TTS | Milestone 3 | ~0.9 GB |

Each engine has a **slot** guarded by a lock (`engines.rs`). Loading happens
under the lock, so concurrent requests wait for one load instead of starting
their own. The text model's slot stays locked while an answer is being
written, so requests run one after another and a busy model is never swept
as idle. The idle sweep runs every 15 s.

The D-Bus API is documented in [architecture](architecture.md#d-bus-api-v1).

## Memory rules

1. **One large model at a time.** Loading a large engine (LLM, VLM, TTS)
   unloads any other large engine first. Small engines (OCR) can stay
   loaded alongside it.
2. **Idle unload.** Each engine has its own idle timer, configurable in
   `[assist]` (see [configuration.md](configuration.md)).
3. **Capped context.** LLM engines always get an explicit context size.
4. **No preloading at login.** Engines load only on `Prepare` or a real
   request.
5. **Give memory back.** glibc keeps freed memory for reuse, so after
   unloading OCR the process still held 67 MB. `assistd` calls `malloc_trim`
   after every unload (measured: 67 → 35 MB). Exiting at idle frees the rest.

## Threads and power

- Default inference threads come from the hardware probe: the number of
  **physical** cores, 4 on the reference laptop. Measured: 8 threads made
  reading input up to 28% slower on the i5-8250U. For OCR this is passed to the
  inference runtime as `RTEN_NUM_THREADS` at startup; `llama-server` gets
  `--threads` with the same value.
- The systemd unit runs `assistd` with `Nice=5` and idle I/O priority, so
  inference never makes the desktop stutter.
- `llama-server` inherits the same priority, since it's a child process.
- Not done yet: preferring the smaller model on battery. Today routing only
  optimizes for speed; see the [roadmap](roadmap.md).

## Running it by hand

```sh
lishkara-assistd --verbose            # foreground, logs to stderr
lishkaractl status                    # what is loaded
busctl --user call io.github.abdulroufsidhu.Lishkara.Assist \
  /io/github/abdulroufsidhu/Lishkara/Assist \
  io.github.abdulroufsidhu.Lishkara.Assist1 Status
```

## Logs

When started by systemd: `journalctl --user -u lishkara-assistd -f`.
