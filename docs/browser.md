# Browser: Firefox, tuned for battery and memory

Lishkara's browser is **Firefox** from Arch's repositories, with **uBlock
Origin**. Why not Chrome: [ADR 0010](decisions/0010-firefox.md).

`install-arch.sh` offers it (`firefox firefox-ublock-origin`) and the ISO
installer always installs it. Sync is Firefox's own: sign in with a Mozilla
account in Firefox's settings.

## Tuning

Set system-wide by the `lishkara` package, so it applies to every user and
survives Firefox updates: `/etc/firefox/policies/policies.json` (from
`data/firefox/policies.json`). Firefox lists them at `about:policies`.

| Setting | Why |
|---|---|
| uBlock Origin | Ads and trackers are most of the work many pages make the computer do: the biggest battery and memory saving on the web |
| Hardware video decoding (VA-API) | Video decodes on the GPU, not the CPU: the biggest battery saving for video. Needs the GPU's VA-API driver (`intel-media-driver` on Intel, which the installer adds; Mesa on AMD) |
| 4 content processes (default 8) | Less memory, with every site still isolated |
| Unload tabs when memory runs low | Background tabs are freed and reload when clicked |
| Session saved every 60 s (default 15 s) | Fewer disk writes |
| No telemetry, studies, Pocket, sponsored tiles or feature tips | Less background work and network |

The preferences are defaults, not locks: change them in `about:config` or
Firefox's settings and your choice stays. The package keeps the file if you
edit it (`backup`).

Check video decoding at `about:support` (*Media*, *Hardware decoding*) while
a video plays.

### What Lishkara does **not** do

It doesn't turn off **site isolation** (Fission). That's a common "save RAM"
tip, but it weakens protection against malicious websites, and the savings
aren't worth it.
