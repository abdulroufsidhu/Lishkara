# Models: catalog, selection and downloads

## Goals

- The user never has to know model names. Lishkara **picks models for the machine**,
  and the user can change any of them in Settings.
- **No downloads during install.** Models download afterwards, when it's cheap:
  plugged in, on an unmetered network, while idle.
- **Exact and verified.** Every file is pinned by name and SHA-256, along with the
  engine version that can run it.

## The catalog

One file, [`data/catalog.toml`](../data/catalog.toml), lists every model Lishkara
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

Installed models live in `~/.local/share/lishkara/models/<engine>/<file>`.

```sh
lishkaractl models list              # catalog, sizes, install state, licenses
lishkaractl models install ocr       # by feature, or by model id
lishkaractl models remove ocr
```

| Field | Why it exists (lesson from testing) |
|---|---|
| `file` | The exact file matters. One model card said `Q2_0`, but the engine needed `PQ2_0`; the wrong file wasted 3.7 GB of downloads |
| `sha256` | Detects truncated or corrupted downloads before they're loaded |
| `engine` + version | Pins a runtime that can actually run the file |
| `gated` | Some models (e.g. Pocket TTS voice cloning) require the user to accept terms first |
| `license` | Shown in Settings; generates the [credits](credits.md) page |
| `min_tier` / `ram_mb` | Used by automatic selection and the "slow on this computer" warning |
| `name` | Display name ("Qwen3 1.7B") |
| `role` | What the model is for within its engine: `detection`/`recognition` for OCR; `short`/`long` for text models (see [explain](explain.md#picking-a-model-per-request)) |
| `optional` | Never installed automatically (e.g. `bonsai-4b`); the user picks it |

### Models in the catalog

| Id | Feature | Size | Default on | License |
|---|---|---|---|---|
| `ocrs-detection`, `ocrs-recognition` | ocr | 2.5 + 9.7 MB | every tier | MIT OR Apache-2.0 |
| `bonsai-1.7b` (Ternary Bonsai 1.7B, `PQ2_0`) | explain, short input | 463 MB | lite and up | Apache-2.0 |
| `qwen3-1.7b` (Qwen3 1.7B, `Q4_K_M`) | explain, long input | 1.1 GB | lite and up | Apache-2.0 |
| `bonsai-4b` (Ternary Bonsai 4B, `PQ2_0`) | explain, optional | 1.1 GB | never (opt-in, full tier) | Apache-2.0 |
| `migan-pipeline-v2` (MI-GAN, the authors' ONNX pipeline) | enhance, erase | 28 MB | never (installed on first use: `lishkaractl models install migan-pipeline-v2`) | MIT |
| `u2netp` (U²-Netp, ONNX from rembg) | enhance, subject | 4.6 MB | never (installed on first use: `lishkaractl models install u2netp`) | Apache-2.0 |
| `realesr-general-x4v3` (Real-ESRGAN, ONNX) | enhance, upscaling | 4.9 MB | never (installed on first use: `lishkaractl models install realesr-general-x4v3`; hosted on Lishkara's `models-1` release) | BSD-3-Clause |

## Automatic selection

1. **Hardware probe** at install (`lishkara-hwprobe`, about 1 s): RAM, physical cores,
   CPU features (AVX2, AVX-512, VNNI), GPU, NPU, disk → tier.
   See [hardware-tiers.md](hardware-tiers.md).
2. **Default model set** for the tier: `lishkaractl models install <feature>`
   installs every non-optional model of the feature that suits the tier
   (`Catalog::recommended`). `[llm] short_model = "auto"` resolves the same way.
3. **Calibration:** `lishkaractl models calibrate` measures each text model's
   reading and writing speed in ~15 s. After that, **every real request updates
   the measurements** (a moving average in `~/.local/state/lishkara/speeds.json`).
   Routing uses them to predict which model answers first.

Why calibrate instead of using a table: on the reference laptop, Ternary Bonsai
read input **2–2.5× slower** than Qwen3 at the same size class, because the engine
has no AVX2 kernels for its weight format yet. Spec sheets would have chosen badly.

## Downloads

```sh
lishkaractl models install explain       # what this machine needs for a feature
lishkaractl models install bonsai-4b     # one model by id
lishkaractl models import ~/Downloads/Qwen3-1.7B-Q4_K_M.gguf   # from a local file
lishkaractl models sync                  # everything missing for enabled features
```

`import` finds the catalog entry from the file name (or size), verifies the
SHA-256 and copies the file in. On btrfs and XFS the copy shares disk blocks,
so it costs no extra space. It never uses the network.

**Scheduled downloads:** the `lishkara-models-sync.timer` user timer runs
`lishkaractl models sync` 15 minutes after login and then every 6 hours:
- **only on AC power** (`ConditionACPower`),
- **not on metered connections** (NetworkManager's `Metered` property; `--force`
  overrides),
- at the lowest CPU and I/O priority.
Interrupted downloads resume on the next run. Enable it with
`systemctl --user enable --now lishkara-models-sync.timer` (the Lishkara installer will
do this).

| Rule | Implementation |
|---|---|
| Resume | HTTP `Range` requests into `<file>.part`; if the server ignores `Range`, start over |
| Stall detection | Abort and retry if under 20 KB/s for 30 s, or no data at all for 30 s (stalls happened repeatedly in testing) |
| Retries | Up to 10, with backoff |
| Verify | SHA-256 before renaming `.part` → final name; a mismatching `.part` is deleted so it isn't resumed forever |
| Implemented in | `crates/lishkara-models` (used by `lishkaractl models install`) |
| Scheduling | `lishkara-models-sync.timer`: AC power and unmetered network only, lowest priority |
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
