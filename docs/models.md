# Models: catalog, selection and downloads

## Goals

- The user never has to know model names. Noor **picks models for the machine**,
  and the user can change any of them in Settings.
- **No downloads during install.** Models download afterwards, when it's cheap:
  plugged in, on an unmetered network, while idle.
- **Exact and verified.** Every file is pinned by name and SHA-256, along with the
  engine version that can run it.

## The catalog

One file, [`data/catalog.toml`](../data/catalog.toml), lists every model Noor
knows about. It's compiled into the binaries, and will be fetchable and
updatable later.

```toml
[[model]]
id         = "ocrs-detection"
feature    = "ocr"
engine     = "ocrs"
role       = "detection"
url        = "https://ocrs-models.s3-accelerate.amazonaws.com/text-detection.onnx"
file       = "text-detection.onnx"
sha256     = "a917b23dbd9524b465df7e922641b3ff2981623df4ded5a0234004ef2fee7cfe"
size_bytes = 2499479
ram_mb     = 40
license    = "MIT OR Apache-2.0"
gated      = false
min_tier   = "essential"
```

Installed models live in `~/.local/share/noor/models/<engine>/<file>`.

```sh
noorctl models list              # catalog, sizes, install state, licenses
noorctl models install ocr       # by feature, or by model id
noorctl models remove ocr
```

| Field | Why it exists (lesson from testing) |
|---|---|
| `file` | The exact file matters. One model card said `Q2_0`, but the engine needed `PQ2_0`; the wrong file wasted 3.7 GB of downloads |
| `sha256` | Detects truncated or corrupted downloads before they're loaded |
| `engine` + version | Pins a runtime that can actually run the file |
| `gated` | Some models (e.g. Pocket TTS voice cloning) require the user to accept terms first |
| `license` | Shown in Settings; generates the [credits](credits.md) page |
| `min_tier` / `ram_mb` | Used by automatic selection and the "slow on this computer" warning |

## Automatic selection

1. **Hardware probe** at install (`noor-hwprobe`, about 1 s): RAM, physical cores,
   CPU features (AVX2, AVX-512, VNNI), GPU, NPU, disk → tier.
   See [hardware-tiers.md](hardware-tiers.md).
2. **Default model set** for the tier, written to `noor.toml`.
3. **Calibration** (planned, Milestone 2): on the first idle moment, a
   ~30 s micro-benchmark of the candidate LLMs, the same measurement as
   `llama-bench`. It picks the best model that meets the latency targets
   (for example, first word in under 2 s for short requests).

Why calibrate instead of using a table: on the reference laptop, Ternary Bonsai
read input **2–2.5× slower** than Qwen3 at the same size class, because the engine
has no AVX2 kernels for its weight format yet. Spec sheets would have chosen badly.

## Downloads

`noorctl models install <feature|id>` today; a scheduled systemd user service
later.

| Rule | Implementation |
|---|---|
| Resume | HTTP `Range` requests into `<file>.part`; if the server ignores `Range`, start over |
| Stall detection | Abort and retry if under 20 KB/s for 30 s, or no data at all for 30 s (stalls happened repeatedly in testing) |
| Retries | Up to 10, with backoff |
| Verify | SHA-256 before renaming `.part` → final name; a mismatching `.part` is deleted so it isn't resumed forever |
| Implemented in | `crates/noor-models` (used by `noorctl models install`) |
| Scheduling (planned) | Only on AC power, unmetered network, and when idle, unless the user says "now" |
| Bandwidth limit (planned) | Configurable cap so downloads don't slow down browsing |

## Settings (planned UI)

```
Intelligence ─────────────────────────────── [ON]
  Screen text (OCR)        ocrs              10 MB   ✓ Installed
  Explain / summarize      Qwen3 1.7B        1.0 GB  ✓ Installed   [Change ▾]
  Chat & short prompts     Bonsai 1.7B       0.4 GB  ⏳ 63%
  Describe images          (off)                            [Enable]
  Read aloud               Pocket TTS        ~0.3 GB ✓ Installed   [Voice ▾]
  My voice                 (off)  requires consent           [Set up]
```

Each choice shows disk size, RAM use, **measured speed on this machine**
and license. Slow models are allowed, but flagged.
