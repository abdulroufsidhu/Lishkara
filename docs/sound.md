# Laptop speaker sound

Small laptop speakers sound thin, and turning the volume past 100% makes them
distort: the computer amplifies digitally, the loud parts get cut flat
(clipped), and clipped sound is both harsh and hard on small speakers.

Lishkara's speaker presets fix both, with [EasyEffects](https://github.com/wwmm/easyeffects)
(PipeWire effects). `lishkara-setup` offers them when the computer has
built-in speakers; `install-arch.sh` installs EasyEffects and its plugins
(`easyeffects lsp-plugins-lv2 calf`) first.

## What the presets do

In order:

1. **Low cut at 120 Hz.** Laptop speakers can't play lower, and pushing them
   to only makes them strain and rattle. This is what keeps them safe.
2. **Bass enhancer** (below 120 Hz). Adds overtones of the bass, which the ear
   hears as the bass the speakers can't play.
3. **Equalizer**, after −3 dB so its boosts can't clip:

   | Hz | 250 | 500 | 1k | 2k | 4k | 8k | 16k |
   |---|---|---|---|---|---|---|---|
   | dB | +2 | +1 | −1 | 0 | +1 | +1.5 | +1 |

4. **Limiter, last.** Holds everything 1 dB under full level, so nothing
   reaches the speakers clipped, at any volume.

Tuned on a ThinkPad T480s; a starting point for other laptops, to adjust by
ear in Easy Effects.

| Preset | |
|---|---|
| **Laptop Speakers** | The above |
| **Laptop Speakers Loud** | +6 dB into the limiter: about as loud as 150% volume, with the loud parts held under the limit instead of clipped |

EasyEffects loads the chosen preset whenever the built-in speakers play
(an autoload for that device); headphones and Bluetooth are left alone. Switch
presets in Easy Effects, or with `easyeffects -l "Laptop Speakers Loud"`.

## On and off

To hear the difference, turn the effects off and on:

- **COSMIC:** the **Sound effects** switch in the sound menu on the panel
  (a Lishkara patch to COSMIC's sound applet,
  `packaging/cosmic/cosmic-applets/sound-effects-toggle.patch`, installed with
  `scripts/cosmic-patches.sh cosmic-applets`). It shows where EasyEffects is
  installed.
- **Anywhere:** `lishkara-sound toggle` (or `on`, `off`, `status`).

Off is EasyEffects' bypass: the sound passes through untouched, and EasyEffects
keeps running, so turning it back on is instant.

## Loud and safe

Get extra loudness from the **Loud** preset, not from volume above 100%. The
limiter can only protect against what comes before it. Keep the speakers'
own volume at 100% or below.

Files: `data/audio/easyeffects/*.json`, installed to
`~/.local/share/easyeffects/output/`.
