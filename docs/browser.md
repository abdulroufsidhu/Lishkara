# Browser: Chrome with sync, tuned for memory and battery

**Status:** design; packaged in the distro milestone.

## Why Google Chrome and not Chromium

Google **blocked Google account sync for third-party Chromium builds in March
2021**. Arch's `chromium` package can't legitimately sync bookmarks, passwords
or history with a Google account. Lishkara's requirement is sync, so the default
browser is **Google Chrome** (proprietary, free, Chromium-based). See
[ADR 0007](decisions/0007-chrome-with-sync.md).

## Tuning

Everything is configured **system-wide** so it applies to every user and
survives Chrome updates.

### 1. Managed policies

File: `/etc/opt/chrome/policies/managed/lishkara.json`

| Setting | Effect |
|---|---|
| Memory Saver on | Inactive tabs are discarded and reload when clicked |
| Energy Saver when unplugged | Lower frame rates, fewer background tasks |
| Background mode off | Chrome exits fully when the last window closes |
| Network prediction off | No speculative preloading of pages |
| Sync and sign-in **allowed** | Google account sync works |

Google renames these policies every few releases. Verify the exact names against
`chrome://policy` on the version being shipped before packaging.

### 2. Launch flags (`~/.config/chrome-flags.conf`, per hardware tier)

| Flag area | Why |
|---|---|
| Native Wayland | Lower latency and better battery than XWayland |
| Hardware video decoding (VA-API) | **The biggest battery win.** Video decodes on the GPU, not the CPU. Check `chrome://gpu` and `chrome://media-internals` |
| Codec choice per GPU | The UHD 620 can't decode AV1 in hardware; YouTube's AV1 streams would decode on the CPU and drain the battery, so prefer VP9 or H.264 there |
| Low-end device mode (≤ 2 GB RAM) | Smaller caches, fewer processes |

VA-API drivers: `intel-media-driver` (Broadwell and newer, including the
reference laptop) or `libva-intel-driver` (Sandy Bridge and older).

### What Lishkara does **not** do

It doesn't disable **site isolation**. That's a common "save RAM" tip, but it
weakens protection against malicious websites, and the savings aren't worth it.
