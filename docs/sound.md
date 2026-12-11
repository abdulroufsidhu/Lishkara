# Laptop speaker sound

Small laptop speakers sound thin, and turning the volume past 100% makes them
distort: the computer amplifies digitally, the loud parts get cut flat
(clipped), and clipped sound is both harsh and hard on small speakers.

Lishkara's speaker goals fix both, with [EasyEffects](https://github.com/wwmm/easyeffects)
(PipeWire effects). `lishkara-setup` offers them when the computer has
built-in speakers; `install-arch.sh` installs EasyEffects and its plugins
(`easyeffects lsp-plugins-lv2 calf`) first.

## What the presets do

In order (the **Max quality** goal; the others differ as the table below says):

1. **Low cut at 120 Hz.** Laptop speakers can't play lower, and pushing them
   to only makes them strain and rattle. This is what keeps them safe.
2. **Bass enhancer** (below the low cut). Adds overtones of the bass, which the ear
   hears as the bass the speakers can't play.
3. **Equalizer**, after −3 dB so its boosts can't clip:

   | Hz | 250 | 500 | 1k | 2k | 4k | 8k | 16k |
   |---|---|---|---|---|---|---|---|
   | dB | +2 | +1 | −1 | 0 | +1 | +1.5 | +1 |

4. **Limiter, last.** Holds everything 1 dB under full level, so nothing
   reaches the speakers clipped, at any volume.

Tuned on a ThinkPad T480s; a starting point for other laptops, to adjust by
ear in Easy Effects.

## Goals

Choose what the speakers are tuned for:

| Goal | Low cut | Differences from Max quality |
|---|---|---|
| **Max bass** | 110 Hz | +3.5 dB at 180 Hz, twice the bass enhancer, −5 dB in for headroom |
| **Max quality** | 120 Hz | The above |
| **Max volume** | 140 Hz | +6 dB into the limiter: about as loud as 150% volume, with the loud parts held under the limit instead of clipped |
| **Max speaker life** | 160 Hz | No bass boost or enhancer, −6 dB in, the limiter at −3 dB |

Every goal ends in the limiter, so none can push the speakers past full level.

**Tuned to the computer:** the low cut, the part that protects the speakers,
follows the kind of computer (its SMBIOS chassis type): 40 Hz higher on
tablets, convertibles and detachables, whose speakers are smaller; 20 Hz lower
on all-in-ones. It's a rule of thumb, not a measurement: the goals were tuned
by ear on a ThinkPad T480s.

**Choose one:**

- **Lishkara Sound Tuning** (in the app launcher, or *Sound tuning…* in the
  panel's sound menu): the four goals as cards, the current one highlighted.
  Choosing one also turns the sound effects on.
- **COSMIC:** the sound menu on the panel. With **Sound effects** on, the four
  goals are listed under it; the current one has a check mark.
- **Anywhere:** `lishkara-sound goal bass` (or `quality`, `loud`, `life`);
  `lishkara-sound goal` prints the current one.

`lishkara-sound goal` writes the preset **Lishkara Speakers** from the goal's
template (`data/audio/easyeffects/GOAL.json`, with `@HIPASS@` for the low
cut), and an autoload so EasyEffects loads it whenever the built-in speakers
play; headphones and Bluetooth are left alone. The goal is kept in
`~/.config/lishkara/sound-goal`.

## Advanced

**Advanced** in Lishkara Sound Tuning (or `lishkara-sound-tuning --advanced`,
or the launcher entry's *Advanced* action) changes the tuning by hand:

| Control | Range | |
|---|---|---|
| Low cut | 80–250 Hz | The speakers get nothing below it |
| Bass enhancer | off–10 | |
| Loudness | 0 to +9 dB | Into the limiter |
| Ceiling | −6 to −0.5 dB | The limiter's limit |
| Equalizer | −6 to +6 dB a band | 250 Hz to 16 kHz (the bands of the goal it started from) |

The ranges stop short of what could harm the speakers, the limiter can't be
turned off, and the equalizer's input is lowered by its biggest boost so the
boosts can't clip. Changes are heard as soon as a slider rests; they're saved
to the same preset, as goal *custom*. **Reset to Max quality** starts over.

Behind the controls, the live sound: on top **as the apps play it** (the
monitor of EasyEffects' input, `easyeffects_sink`), below **after tuning**
(the speakers' monitor), the last 4 seconds, so you can see what the tuning
does. It's read with `parec` (libpulse) only while Advanced is open, and
nothing is kept.

EasyEffects' own window is kept out of the app launcher (`lishkara-setup`
adds a hidden copy of its launcher entry to
`~/.local/share/applications`); Lishkara Sound Tuning is its face.

## On and off

To hear the difference, turn the effects off and on:

- **COSMIC:** the **Sound effects** switch in the sound menu on the panel
  (a Lishkara patch to COSMIC's sound applet, which also lists the goals,
  `packaging/cosmic/cosmic-applets/sound-effects-toggle.patch`, installed with
  `scripts/cosmic-patches.sh cosmic-applets`). It shows where EasyEffects is
  installed.
- **Anywhere:** `lishkara-sound toggle` (or `on`, `off`, `status`).

Off is EasyEffects' bypass: the sound passes through untouched, and EasyEffects
keeps running, so turning it back on is instant.

## Loud and safe

Get extra loudness from the **Max volume** goal, not from volume above 100%. The
limiter can only protect against what comes before it. Keep the speakers'
own volume at 100% or below.

Files: `data/audio/easyeffects/*.json` (one template per goal), installed to
`/usr/share/lishkara/setup/easyeffects/`; the preset made from one goes to
`~/.local/share/easyeffects/output/Lishkara Speakers.json`.
