# assistd: the model service

`noor-assistd` owns every local AI model. Clients never load models
themselves; they call `assistd` over D-Bus. API reference:
[architecture.md](architecture.md#d-bus-api-v1).

## Lifecycle

```
   (not running: 0 MB)
        │ first D-Bus call to io.github.abdulroufsidhu.Noor.Assist
        ▼
   dbus-daemon → systemd --user start noor-assistd.service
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

- **Activation:** `data/dbus/io.github.abdulroufsidhu.Noor.Assist.service`
  tells the session bus to start `noor-assistd.service` (a systemd user unit)
  when the name is first requested.
- **Concurrent requests:** while an engine is loading, requests wait for it
  instead of starting a second load.
- **Crash safety:** systemd restarts the service on failure
  (`Restart=on-failure`), and clients retry once.

## Engines

| Feature | Engine | Status | Memory while loaded |
|---|---|---|---|
| `ocr` | [`ocrs`](https://github.com/robertknight/ocrs) (pure Rust, RTen runtime) | **Working** | ~78 MB RSS, peak ~170 MB while recognizing |
| `explain` / `chat` | `llama-server` child process (PrismML llama.cpp fork) | Milestone 2 | 0.5–1.2 GB |
| `describe` | Vision model via `llama-server --mmproj` | Milestone 4 | 0.6–3.4 GB |
| `speak` | Pocket TTS | Milestone 3 | ~0.9 GB |

All engines implement one internal interface: `load()`, `unload()`,
`is_loaded()` and `approx_memory()`. That keeps the idle and memory logic in
one place.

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
  inference runtime as `RTEN_NUM_THREADS` at startup.
- The systemd unit runs `assistd` with `Nice=5` and idle I/O priority, so
  inference never makes the desktop stutter.
- On battery (from UPower), `assistd` prefers the smaller model in each feature's
  list (planned for Milestone 2).

## Running it by hand

```sh
noor-assistd --verbose            # foreground, logs to stderr
noorctl status                    # what is loaded
busctl --user call io.github.abdulroufsidhu.Noor.Assist \
  /io/github/abdulroufsidhu/Noor/Assist \
  io.github.abdulroufsidhu.Noor.Assist1 Status
```

## Logs

When started by systemd: `journalctl --user -u noor-assistd -f`.
