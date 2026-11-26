# Explain, Summarize, Translate, Ask

Select text, or a part of the screen, and Lishkara explains it in plain words. It
can also summarize it, translate it, or answer a question about it. It all runs
on your CPU, with a small local language model, and nothing leaves the machine.

Feature switch: `[features] explain` (on by default). It needs ~1.5 GB of
models and the `llama-server` program. Both are described below.

## Using it

| How | What happens |
|---|---|
| Bar → **Assist** → *Explain part of the screen* | Drag a box; the text in it is read (OCR) and explained |
| Bar → **Assist** → *Explain selected text* | Explains the text you highlighted in any app |
| Bar → **Assist** → *Explain clipboard* | Explains what you copied |
| Hotkey `lishkara-assist --region` | Same as the first item (suggested: Super+Shift+X) |
| Hotkey `lishkara-assist --selection` | Same as the second (suggested: Super+Shift+A) |

The **assistant popup** (`lishkara-assist`) floats at the top of the screen:

```
┌──────────────────────────────────────────────────────────────┐
│ ✦ Lishkara  [Explain] [Summarize] [Translate] [English ▾]      ✕ │
│ › Update failed  (+3 more lines)                               │
│ ────────────────────────────────────────────────────────────── │
│ The error means there isn't enough free space in /boot, so    │
│ the package couldn't be installed. Remove old kernels or …    │
│                                                                │
│ ◌ Ternary Bonsai 1.7B · 119 → 87 tokens · 28 tok/s · 3.0 s  ⧉ │
│ ( Ask a question about this text…                         ➤ ) │
└──────────────────────────────────────────────────────────────┘
```

- The answer **streams in** as it's written. Switching action stops the
  current answer and starts the new one.
- **›** shows the full source text (what OCR read, or your selection).
- **⧉** copies the answer. It stays on the clipboard after the popup closes.
- **Esc** closes the popup and stops the model mid-answer.
- Translate offers a few common languages. The first one is `[llm] translate_to`.

**Looks.** The popup is built with libcosmic, COSMIC's own toolkit (since
2026-11-23; it was GTK before). Its colors, accent, light or dark mode, corner
style and fonts come from the COSMIC theme and change with it, so it looks
like part of the desktop rather than a GTK window. Outside COSMIC it uses
COSMIC's default theme. It uses about 21 MB of memory while open, and none
once closed.

From a terminal or script:

```sh
lishkaractl explain --file screenshot.png      # PNG → OCR → explanation
lishkaractl explain --selection                # highlighted text
lishkaractl summarize < notes.txt              # anything on stdin
lishkaractl translate --to German --clipboard
lishkaractl ask "Which package failed?" --region
lishkaractl explain -v --text "ENOSPC"         # -v: model, tokens, speed on stderr
```

## How it works

```
lishkara-assist / lishkaractl ──D-Bus──▶ lishkara-assistd ──HTTP over a private Unix socket──▶ llama-server
      ▲                               │                                            (child process,
      └──── Output / Finished ────────┘                                             one model)
            (signals sent only to the caller)
```

1. The client calls `Ask(action, text, options)` and gets a job id back at
   once. See the [D-Bus API](architecture.md#d-bus-api-v1).
2. `assistd` builds the prompt and picks the model (below). If that model
   isn't running yet, it starts `llama-server` for it.
3. Answer pieces come back as `Output` signals, then `Finished` with stats, or
   `Failed` with a message. Signals go **only to the program that asked**,
   so other apps can't read along.
4. After `engine_idle_seconds` (5 min) without use, `llama-server` is
   stopped: **0 MB** of memory again.

### The LLM server

`llama-server` comes from [PrismML's llama.cpp fork](https://github.com/PrismML-Eng/llama.cpp)
(commit `d12ca13`), which adds the ternary `PQ2_0` format the Bonsai models
use. See [ADR 0009](decisions/0009-llm-server-child-process.md) for why it
runs as a child process.

```sh
scripts/build-llama.sh        # static binary → ~/.local/libexec/lishkara/llama-server
```

`assistd` looks for it in this order:
1. `[llm] server`
2. `$LISHKARA_LLAMA_SERVER`
3. `~/.local/libexec/lishkara/`
4. `/usr/lib/lishkara/`
5. `PATH`

It runs with:

| Flag | Why |
|---|---|
| `--host <runtime dir>/lishkara/llm-<pid>.sock` | Unix socket in a `0700` directory: no TCP port, so other users and web pages can't reach it |
| `--parallel 1`, `--cache-ram 0` | One request at a time; no extra prompt cache growing in RAM |
| `--cache-type-k/v q8_0`, `--flash-attn on` | Attention cache at half the memory of `f16` (measured: 782 vs 1008 MB) at the same speed |
| `--reasoning off` | Qwen3-style models answer directly instead of "thinking" first |
| `--threads N` | Physical cores, from the hardware probe |
| Parent-death signal | If `assistd` is killed, the kernel stops `llama-server` too (tested) |

Server output goes to `~/.local/state/lishkara/llama-server.log`.

### Picking a model per request

Two model slots, both `"auto"` by default (see [models](models.md)):

| Slot | Default | Strength (reference laptop, measured) |
|---|---|---|
| `short_model` | Ternary Bonsai 1.7B | Writes fast (26 tok/s), small (782 MB while running) |
| `long_model` | Qwen3 1.7B | Reads fast (82 tok/s), so it wins on long input |

How the slot is chosen:
- **Before speeds are known**, inputs above `long_input_tokens` (600) go to the
  long model.
- **After that**, `assistd` predicts which model finishes first: the model
  load (if it isn't the one running), plus reading the input, plus writing a
  typical answer for that action. The faster prediction wins.
- **Speeds are learned from every request** and kept as a moving average in
  `~/.local/state/lishkara/speeds.json`.
- `lishkaractl models calibrate` measures both models in ~15 s, so routing is right
  from the first request.
- If only one of the two models is installed, it's used for everything.

### Long input

The input is shortened so that input + answer fit in `[llm] context` (4096
tokens). It's cut at a word boundary, and the popup says *input was shortened*.
Bigger contexts cost RAM; summarizing whole documents in parts is future work.

## Performance (reference laptop, release build, AC power)

| | |
|---|---|
| Explain a dialog screenshot, **cold** (service start + OCR + model load + answer) | **5.5 s** |
| Same, **warm** (models loaded) | **3.0 s** |
| Model load: Bonsai 1.7B / Qwen3 1.7B | 0.57 s / 0.98 s |
| Memory while running: Bonsai 1.7B server | 781 MB |
| Memory: Qwen3 1.7B server after a 1,400-token input | 2.0 GB (about half is the model file mapped from disk, reclaimable) |
| Memory when idle past 5 min | 0 MB (server stopped) |

Details and older numbers: [benchmarks](benchmarks.md#explain).

## Limits

- **Small models make mistakes.** Answers are usually right for error
  messages, short notices and simple questions. Don't trust them for facts you
  can't check.
- **Translation into less common languages is poor.** German and other major
  European languages are fine. Urdu from both 1.7B models was garbled; Qwen3
  4B was understandable but 2× slower and 4 GB of RAM. A dedicated
  translation model is on the [roadmap](roadmap.md).
- **Essential-tier machines** (no AVX2 or < 5.5 GB RAM) get no default model.
  You can still pick one in `[llm]`, but expect slow answers.

## Troubleshooting

| Message | Fix |
|---|---|
| `llama-server not found` | `scripts/build-llama.sh`, or set `[llm] server` |
| `Ternary Bonsai 1.7B is not installed` | `lishkaractl models install explain` (or `models import` if you have the files) |
| `feature 'explain' is disabled` | `[features] explain = true` in `~/.config/lishkara/lishkara.toml` |
| Model fails to load | `~/.local/state/lishkara/llama-server.log` |
| Anything else | `journalctl --user -u lishkara-assistd` |
