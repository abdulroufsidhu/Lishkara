# Hardware tiers and system requirements

## System requirements

| | Minimum (it runs) | Minimum for web browsing | Recommended |
|---|---|---|---|
| CPU | 1 GHz x86-64 | 2 cores, ~1.5 GHz+ | 4 cores / 8 threads with AVX2 (e.g. i5-8250U) |
| RAM | 512 MB | 2 GB | 8–16 GB |
| Disk | 4 GB | 8 GB | 32 GB+ (AI models take ~3–5 GB) |
| Intelligence | Off | Off, or OCR only | Full |
| Experience | Desktop, files, settings, light apps | Comfortable everyday browsing | Everything, smooth |

**Why 512 MB isn't enough for browsing:** A browser needs about 150 MB just to start, and
100–400 MB per modern website. The desktop itself fits, but the web doesn't.

### Notes for very old machines (e.g. Intel i3-2100)

- Packages are built for baseline **x86-64**. An i3-2100 has no AVX2, so
  binaries built for x86-64-v3 would crash. An optional v3 repository can serve
  faster builds to CPUs that support it.
- Sandy Bridge GPUs have no usable Vulkan and only older OpenGL. Use a
  compositor that supports GLES2 (wlroots- or Smithay-based), and turn
  effects off automatically.
- The installer must support **legacy BIOS** as well as UEFI.

## Tiers

`lishkara-hwprobe` assigns a tier on first boot. The user can override it.

| Tier | Rule (all must hold) | Intelligence defaults |
|---|---|---|
| `essential` | Anything else | Off. OCR available as opt-in |
| `lite` | RAM ≥ 6 GB and AVX2 | OCR, Bonsai 1.7B for explain and chat, Pocket TTS |
| `full` | RAM ≥ 12 GB, AVX2, ≥ 4 physical cores | OCR, Qwen3 1.7B (long input), Bonsai 1.7B (chat), Pocket TTS; image description opt-in |
| `accelerated` | `full` + supported NPU or discrete GPU | As `full`, larger models after calibration |

The reference laptop (T480s: 16 GB, 4 cores, AVX2, no NPU) is **`full`**.

Other defaults that follow the tier:

| | essential | lite | full / accelerated |
|---|---|---|---|
| Animations and effects | Off | On (no blur) | On |
| zram | 100% of RAM | 75% | 50% |
| Firefox | 4 content processes, tabs unloaded on low memory | The same | The same |
| btrfs snapshots | Off below 32 GB disk | On | On |

## The probe

```sh
lishkara-hwprobe          # human-readable summary
lishkara-hwprobe --json   # machine-readable, used by the installer and Settings
```

| What | Where it comes from |
|---|---|
| RAM | `/proc/meminfo` (`MemTotal`) |
| Physical cores | `/sys/devices/system/cpu/cpu*/topology/core_id` (unique per package) |
| CPU features | `/proc/cpuinfo` flags: `avx2`, `fma`, `avx512f`, `avx512_vnni`, `avx_vnni` |
| GPU | `/sys/class/drm/card*/device/vendor` and `uevent` driver |
| NPU | `/dev/accel/*` (Intel `intel_vpu`, AMD `amdxdna`) |
| Battery | `/sys/class/power_supply/BAT*` |
| Disk free | `statvfs` on the home filesystem |

Probing reads only these files and takes milliseconds. There's no benchmarking
at this step; that's calibration, described in [models.md](models.md).
