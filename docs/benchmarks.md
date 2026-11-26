# Benchmarks

Measured on the **reference laptop**: Lenovo ThinkPad T480s, Intel i5-8250U
(4 cores / 8 threads, AVX2, no AVX-512, 15 W), 16 GB RAM, Intel UHD 620, no NPU.
Date: 2026-11-22. The power state is noted per row, because battery mode runs
slower.

## Language models

- **Engine:** PrismML llama.cpp fork, commit `d12ca13` (2026-11-20), built with
  `GGML_NATIVE=ON`. CPU only.
- **Method:** `llama-bench -p 512 -n 128 -r 2`.
- `pp512` = reading speed (processing a 512-token input), `tg128` = writing
  speed (generating 128 tokens). Both in tokens per second.

| Model | Format | File | Power | pp512 4 thr | pp512 8 thr | tg128 4 thr | tg128 8 thr |
|---|---|---|---|---|---|---|---|
| Qwen3 1.7B | Q4_K_M | 1.03 GiB | battery | **69.95** | 72.59 | 15.87 | 17.46 |
| Ternary Bonsai 1.7B | PQ2_0 | **0.43 GiB** | battery | 36.20 | 26.09 | **23.40** | 23.84 |
| Qwen3 4B | Q4_K_M | 2.32 GiB | battery | 27.57 | 26.05 | 7.23 | 8.22 |
| Ternary Bonsai 4B | PQ2_0 | 1.00 GiB | battery | 11.87 | 9.30 | 10.46 | 11.60 |
| Ternary Bonsai 8B | PQ2_0 | 2.03 GiB | battery | 5.69 | 4.47 | 6.05 | 6.54 |
| Ternary Bonsai 8B | PQ2_0 | 2.03 GiB | AC | 6.56 | — | 5.81 | — |
| Ternary Bonsai 2 9B | PQ2_0 | 2.24 GiB | AC | 6.93 | — | 5.79 | — |
| SmolLM3 3B (2026-11-23) | Q4_K_M | 1.78 GiB | AC, performance | 44.48 | — | 13.12 | — |

The Bonsai 8-thread runs used `-r 1`; "—" means not measured.

### What it means for a user (4 threads)

| Model | First word, 50-token input | First word, 512-token input | ~100-word answer | Long input + answer |
|---|---|---|---|---|
| Qwen3 1.7B | 0.7 s | **7 s** | 8 s | **~16 s** |
| Ternary Bonsai 1.7B | 1.4 s | 14 s | **6 s** | ~20 s |
| Qwen3 4B | 1.8 s | 19 s | 18 s | ~37 s |
| Ternary Bonsai 4B | 4.2 s | 43 s | 12 s | ~56 s |
| Ternary Bonsai 8B | 7.6 s | 78–90 s | 21 s | ~1.8 min |
| Ternary Bonsai 2 9B | 7.2 s | 74 s | 22 s | ~1.6 min |

### Findings

1. **Use 4 threads (the physical cores), not 8.** 8 threads made reading up to
   28% slower for Bonsai, and helped writing only slightly.
2. **Ternary (1.58-bit) models write faster with about half the RAM, but read
   input 2–2.5× slower** on this CPU. The fork has no AVX2 kernel for its weight
   format yet (only ARM NEON and Metal). Rerun when one lands.
3. **Defaults for the `full` tier:** Qwen3 1.7B for long input, Bonsai 1.7B
   for short prompts. 8B and 9B models are background or "quality mode" only.
4. **SmolLM3 3B** (Apache-2.0) is slower than both 1.7B models at reading and
   writing, so it isn't a default candidate. It could be a quality option,
   but Bonsai 4B is smaller.
5. The fork needs the `PQ2_0` files. The `Q2_0` files named on the model card
   failed to load ("legacy Prism Q2_0 layout").

## Vision: Ternary Bonsai 2 9B + mmproj Q8_0

Task: describe a synthetic "Update failed" dialog (title, 3 lines of text,
Cancel and Retry buttons) for a blind user. 4 threads, AC power.

| Image | Context | Image encode | Total | Peak RAM | Quality |
|---|---|---|---|---|---|
| 1280×720 | default (262 144) | 47.5 s | ~3.7 min | **11.6 GB** | Accurate |
| **640×360** | **4096** | 7.1 s | **67 s** | **3.4 GB** | Accurate (read package name, free space and both buttons) |

**Findings:** always cap the context size, and downscale screenshots. Even
then a description takes about a minute, so the instant path is OCR plus a text
model.

## Text to speech

- **Test:** the same ~56-word script, cloning the same 20 s voice reference,
  battery, 4 threads.
- **Speed** = wall time (including model load) ÷ audio length; < 1 is faster
  than real time.

| Engine | Voice | Wall | Audio | Speed | Peak RAM |
|---|---|---|---|---|---|
| **Pocket TTS** | cloned, pre-exported profile | 17.6 s | 19.2 s | **0.92** | **0.94 GB** |
| Pocket TTS | cloned, from WAV each run | 23.8 s | 20.1 s | 1.19 | 1.13 GB |
| Pocket TTS | built-in voice (AC) | 18.9 s | 16.7 s | 1.13 | 0.97 GB |
| MOSS-TTS-Nano (ONNX CPU) | cloned | 91.6 s | 29.7 s | 3.09 | 5.2 GB |
| Chatterbox Turbo | cloned | 159.2 s | 21.3 s | 7.47 | 6.1 GB |

Chatterbox Turbo's weights are 4.04 GB. MOSS outputs 48 kHz stereo;
Pocket outputs 24 kHz mono.

## OCR

- **Engine:** ocrs 0.14 (RTen 0.28), Lishkara release build, 4 threads, AC power.
  Date: 2026-11-23.
- **Input:** the synthetic "Update failed" dialog (6 lines including two
  buttons), as a full 1280×720 frame and a 720×400 crop.

| Measurement | Result |
|---|---|
| Model load (cold) | 8 ms |
| Recognition, 1280×720 | 320 ms |
| Recognition, 720×400 (3 runs) | 324 / 321 / 311 ms |
| Accuracy | All 6 lines correct; one trailing `.` after a closing quote dropped |
| A debug build (dependencies optimized) | ~765–790 ms |

## Explain

- **Setup:** Lishkara release build, `llama-server` from the same fork (static),
  `--ctx-size 4096`, `q8_0` attention cache, 4 threads, AC power,
  performance profile. Date: 2026-11-23.
- **Input:** the "Update failed" dialog screenshot (OCR → 119 prompt tokens).

| Measurement | Result |
|---|---|
| `lishkaractl explain --file dialog.png`, **cold** (D-Bus activation + OCR load + server start + answer) | **5.5 s** |
| Same, **warm** | **3.0 s** (OCR 0.32 s, answer 2.7 s) |
| `lishkaractl models calibrate`, Bonsai 1.7B | reads 58 tok/s, writes 25.8 tok/s, loads in 0.57 s |
| `lishkaractl models calibrate`, Qwen3 1.7B | reads 82 tok/s, writes 19.1 tok/s, loads in 0.98 s |
| 1,422-token summary (routed to Qwen3 by learned speeds) | 35 s |

Server speeds are higher than the `llama-bench` table above because that was
on battery. These ran on AC with the performance profile.

| Memory | RSS |
|---|---|
| `llama-server` with Bonsai 1.7B, `f16` attention cache | 1,008 MB |
| `llama-server` with Bonsai 1.7B, `q8_0` attention cache (default) | **781 MB**, same speed |
| `llama-server` with Qwen3 1.7B after a 1,422-token input | 2,053 MB (~1.1 GB of it is the mapped model file, which the system can reclaim) |
| `llama-server` with Qwen3 4B (translation test) | 4.3 GB |
| After `engine_idle_seconds` | 0 (server stopped; tested) |

**Translation quality** (same sentence, target Urdu):

| Model | Result |
|---|---|
| Bonsai 1.7B | Garbled, partly Arabic, wrong words |
| Qwen3 1.7B | Garbled |
| Bonsai 4B | Refused ("no information") |
| Qwen3 4B | Understandable, colloquial; 9.8 tok/s writing |

German was fine (minor grammar errors) with both 1.7B models.

## Memory of Lishkara's own processes

| Process | State | Memory |
|---|---|---|
| `lishkara-assistd` | Just started, nothing loaded | 5.3 MB RSS |
| `lishkara-assistd` | OCR loaded | ~78–82 MB RSS (peak ~170 MB while recognizing) |
| `lishkara-assistd` | After unloading OCR, without `malloc_trim` | 67 MB RSS |
| `lishkara-assistd` | After unloading OCR, with `malloc_trim` | 35 MB RSS |
| `lishkara-assistd` | Idle past `exit_idle_seconds` | 0 (process exits) |
| `lishkara-shell` | Bar running (4 modules) | 59 MB RSS / **23 MB PSS** (most of RSS is GTK libraries shared with other apps) |
| `lishkara-shell` | 6 modules incl. launcher button + taskbar, 3 windows (2026-11-23) | 64 MB RSS / **31 MB PSS** (app icons and the app list) |
| `lishkara-shell` | Bar (4 modules) + dock with 4 pinned apps, 7 windows (2026-11-23) | 63 MB RSS / **27 MB PSS** |
| `lishkara-shell` | Two monitors: 2 bars (6 modules incl. network, volume) + 2 docks | 66 MB RSS / **28 MB PSS** |

## Not yet measured

- SmolVLM 256M / 500M (fast image description candidate).
- `lishkara-assist` popup memory.
- Whole-desktop idle RAM and power draw.
