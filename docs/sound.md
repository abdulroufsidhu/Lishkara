# Lishkara Sound Tuning

Small laptop speakers sound thin, and turning the volume past 100% makes them
distort: the computer amplifies digitally, the loud parts get cut flat
(clipped), and clipped sound is both harsh and hard on small speakers.

Lishkara Sound Tuning fixes both, and tunes every other output too:
headphones, Bluetooth, HDMI and USB devices each get a tuning of their own.
It works through [EasyEffects](https://github.com/wwmm/easyeffects) (PipeWire
effects); Lishkara Sound Tuning is its face. `lishkara-setup` turns it on;
`install-arch.sh` installs EasyEffects and its plugins
(`easyeffects lsp-plugins-lv2 calf`) first.

## The chain

Every device gets the same chain, set by its goal:

1. **Low cut.** Nothing below it is played. Laptop speakers can't play deep
   bass, and pushing them to only makes them strain and rattle: this is what
   keeps them safe. Headphones keep everything you can hear (20 Hz).
2. **Equalizer**, after lowering the level by its biggest boost, so the
   boosts can't clip.
3. **Bass enhancer** (speakers). Adds overtones of the bass, which the ear
   hears as the bass the speakers can't play.
4. **Limiter, last.** Holds everything under full level (1 dB or more), so
   nothing reaches the device clipped, at any volume.

## Goals

| Goal | Built-in and external speakers | Headphones |
|---|---|---|
| **Max bass** | Lower cut, +3.5 dB at 180 Hz, twice the bass enhancer (built-in); +3 dB at 64 Hz (external) | +3 to +4 dB from 32 to 125 Hz |
| **Max quality** | A gentle correction (built-in), flat (external) | Flat: as recorded, with only the limiter |
| **Max volume** | +6 dB into the limiter: about as loud as 150% volume, with the loud parts held under the limit instead of clipped | The same |
| **Max speaker life** | Higher cut, no bass boost, the limiter at −3 dB | Not offered: nothing to spare |
| **Safest for ears** | Built-in: cut 20 Hz higher, −2.5 dB at 4 kHz, the limiter at −6 dB. External: −2.5 dB at 4 kHz, the limiter at −8 dB | −3 dB at 4 kHz (−1.5 dB at 2 and 8 kHz), the limiter at −12 dB |

**Safest for ears** works on the two things that hurt hearing. Sudden loud
sounds (an explosion in a film, a notification at full level) are held far
under full level by the limiter, while quiet and normal sound keeps its
level, so you don't turn the volume up to make up for it. And the range
the ear is most sensitive to and tires first in, about 2 to 5 kHz (the ear
canal resonates near 3 kHz), is softened, so long listening is less
fatiguing. It's tuned to the device: headphones, right at the ear, are held
lowest; external speakers less; the built-in speakers least, and also keep
a cut above Max quality's to stay clean (harsh, straining speakers are
tiring too). It doesn't measure loudness at your ear, and it isn't a
substitute for keeping the volume moderate.

Each device keeps its own goal. A device used for the first time starts
with the goal last chosen for its kind (speakers, headphones, other), or
Max quality.

## Tuned to the device

What Lishkara knows about the device decides the tuning. Nothing is
measured (a speaker's real limits need a microphone); the app says what the
tuning is based on.

**Built-in speakers:** the low cut, the part that protects them.

| What | From | Max quality's low cut |
|---|---|---|
| A model in Lishkara's table | the computer's firmware (SMBIOS) | as tuned by ear on that model (ThinkPad T480s: 120 Hz) |
| Otherwise, the kind of computer | the same | laptop 120 Hz; tablet, convertible, detachable 160 Hz; all-in-one, desktop 100 Hz |
| A woofer | the sound chip's controls (`Bass Speaker` in `/proc/asound/card*/codec#*`) | 30 Hz lower (80 Hz at the lowest) |

The other goals move it: Max bass 10 Hz lower, Max volume 20 Hz higher, Max
speaker life 40 Hz higher, Safest for ears 20 Hz higher. The model table is `SPEAKER_MODELS` in
`crates/lishkara-sound-tuning/src/profile.rs`; tunings for more models are
welcome.

**Headphones** (a headphone port, or a device that says it's headphones or
a headset, wired, USB or Bluetooth) and **other devices** (HDMI, USB sound
cards, Bluetooth and desk speakers) get the tuning for their kind.

### Following the device

`lishkara-sound-watch.service` (a user service `lishkara-setup` turns on)
runs `lishkara-sound-tuning watch`: whenever the output changes (another
default device, headphones plugged in, Bluetooth connected) it tunes the new
device for its goal. EasyEffects then loads that device's preset whenever it
plays (an autoload per device), so switching back and forth is instant.
Lishkara Sound Tuning's window follows the device too.

## Choosing

- **Lishkara Sound Tuning** (in the app launcher, or *Sound tuning…* in the
  panel's sound menu): the device and what its tuning is based on, and the
  goals as cards (five; four for headphones), the current one highlighted. Choosing one also turns
  the sound effects on.
- **COSMIC:** the sound menu on the panel. With **Sound effects** on, the
  goals for the device playing are listed; the current one has a check mark.
- **Anywhere:** `lishkara-sound goal bass` (or `quality`, `loud`, `life`, `ears`);
  `lishkara-sound goal` prints the current one, `lishkara-sound-tuning
  device` the device and what its tuning is based on.

## Advanced

**Advanced** in Lishkara Sound Tuning (or `lishkara-sound-tuning --advanced`,
or the launcher entry's *Advanced* action) changes the device's tuning by
hand:

| Control | Range | |
|---|---|---|
| Low cut | 80–250 Hz (speakers), 20–250 Hz (others) | Nothing below it is played |
| Bass enhancer | off–10 | |
| Loudness | 0 to +9 dB | Into the limiter |
| Ceiling | −12 to −0.5 dB | The limiter's limit |
| Equalizer | −6 to +6 dB a band | The bands of the goal it started from |

The ranges stop short of what could harm the speakers, the limiter can't be
turned off, and the equalizer's input is lowered by its biggest boost so the
boosts can't clip. Changes are heard as soon as a slider rests; they're saved
to the device's preset, as goal *custom*. **Reset to Max quality** starts
over.

Behind the controls, the live sound: on top **as the apps play it** (the
monitor of EasyEffects' input, `easyeffects_sink`), below **after tuning**
(the device's monitor), the last 4 seconds, so you can see what the tuning
does. It's read with `parec` (libpulse) only while Advanced is open, and
nothing is kept.

## On and off

To hear the difference, turn the effects off and on:

- **Lishkara Sound Tuning:** the **Sound effects** switch at the top.
- **COSMIC:** the **Sound effects** switch in the sound menu on the panel
  (a Lishkara patch to COSMIC's sound applet, which also lists the goals,
  `packaging/cosmic/cosmic-applets/sound-effects-toggle.patch`).
  The same patch keeps EasyEffects' own input and output (`easyeffects_sink`,
  `easyeffects_source`) out of the menu's device lists: they aren't devices,
  and choosing one would send the sound into itself. On Omarchy, list them in
  `/usr/share/omarchy-platform/audio.json` (`{ "hidden": [...] }`) for the
  same effect.
- **Anywhere:** `lishkara-sound toggle` (or `on`, `off`, `status`).

Off is EasyEffects' bypass: the sound passes through untouched, and EasyEffects
keeps running, so turning it back on is instant.

## Loud and safe

Get extra loudness from the **Max volume** goal, not from volume above 100%.
The limiter can only protect against what comes before it. Keep the device's
own volume at 100% or below.

## Files

- Presets: `~/.local/share/easyeffects/output/Lishkara Speakers.json` for
  the built-in speakers, `Lishkara - <device>.json` for the others.
- Autoloads: `~/.local/share/easyeffects/autoload/output/<device>:<port>.json`.
- Goals: `~/.local/state/lishkara/sound.json` (each device's, and the last
  one for each kind).
- EasyEffects' own window is kept out of the app launcher (`lishkara-setup`
  adds a hidden copy of its launcher entry to `~/.local/share/applications`).
