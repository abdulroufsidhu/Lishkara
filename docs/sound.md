# Lishkara Sound Tuning

Small laptop speakers sound thin, and turning the volume past 100% makes them
distort: the computer amplifies digitally, the loud parts get cut flat
(clipped), and clipped sound is both harsh and hard on small speakers.

Lishkara Sound Tuning fixes both, and tunes every other output too:
headphones, Bluetooth, HDMI and USB devices each get a tuning of their own.
The sound work is PipeWire's own **filter-chain**, in a small process of
its own (`lishkara-sound-engine.service`, about 10 MB), with one plugin:
the limiter from `swh-plugins` (a dependency of the `lishkara` package).
Lishkara Sound Tuning is its face; there's no other app. `lishkara-setup`
turns it on.

The chain is a WirePlumber *smart filter*: it sits in front of whatever
output is the default and follows it, while the default stays the real
device (the panels show your speakers or headphones, not the filter).

## The chain

Every device gets the same chain, set by its goal:

1. **Low cut.** Nothing below it is played. Laptop speakers can't play deep
   bass, and pushing them to only makes them strain and rattle: this is what
   keeps them safe. Headphones keep everything you can hear (20 Hz).
2. **Equalizer**, after lowering the level by its biggest boost, so the
   boosts can't clip.
3. **Bass shelf** (speakers). Lifts the lowest bass the speakers can play,
   just above the low cut.
4. **Limiter, last.** Holds everything under full level (1 dB or more), so
   nothing reaches the device clipped, at any volume.

## Goals

| Goal | Built-in and external speakers | Headphones |
|---|---|---|
| **Max bass** | Lower cut, +3.5 dB at 180 Hz, +4 dB bass shelf (built-in); +3 dB at 64 Hz (external) | +3 to +4 dB from 32 to 125 Hz |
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
device for its goal, setting the running chain live (no gap in the sound).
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
| Bass | off to +6 dB | A shelf just above the low cut |
| Loudness | 0 to +9 dB | Into the limiter |
| Ceiling | −12 to −0.5 dB | The limiter's limit |
| Equalizer | −6 to +6 dB a band | The bands of the goal it started from |

The ranges stop short of what could harm the speakers, the limiter can't be
turned off, and the equalizer's input is lowered by its biggest boost so the
boosts can't clip. Changes are heard as soon as a slider rests; they're saved
to the device's preset, as goal *custom*. **Reset to Max quality** starts
over.

The live sound stays in view: at the bottom of the main page and at the
top of Advanced, above the controls. **Original** is the sound as the apps
play it (the monitor of the chain's input, `lishkara_sound`), **Tuned** is
what reaches the device (its monitor), the last 4 seconds, so you can see
what each goal or slider does. With the effects off both show the device.
It's read with `parec` (libpulse) only while the window is open, and
nothing is kept.

## On and off

To hear the difference, turn the effects off and on:

- **Lishkara Sound Tuning:** the **Sound effects** switch at the top.
- **COSMIC:** the **Sound effects** switch in the sound menu on the panel
  (a Lishkara patch to COSMIC's sound applet, which also lists the goals,
  `packaging/cosmic/cosmic-applets/sound-effects-toggle.patch`).
  The same patch keeps the chain's input (`lishkara_sound`, and EasyEffects'
  `easyeffects_sink` and `easyeffects_source`) out of the menu's device
  lists: they aren't devices,
  and choosing one would send the sound into itself. On Omarchy, list them in
  `/usr/share/omarchy-platform/audio.json` (`{ "hidden": [...] }`) for the
  same effect.
- **Anywhere:** `lishkara-sound toggle` (or `on`, `off`, `status`).

Off stops the engine (and keeps it off at the next login): the sound goes
straight to the device. On starts it again in a moment.

## Loud and safe

Get extra loudness from the **Max volume** goal, not from volume above 100%.
The limiter can only protect against what comes before it. Keep the device's
own volume at 100% or below.

## Files

- Goals: `~/.local/state/lishkara/sound.json` (each device's, and the last
  one for each kind); hand-made tunings: `sound-custom.json` beside it.
- The engine's configuration: `~/.local/state/lishkara/sound-chain.conf`,
  written by `lishkara-sound-tuning` for the device playing.
- Services (user): `lishkara-sound-engine.service` (the chain,
  `pipewire -c` that file) and `lishkara-sound-watch.service`.
- Earlier versions used EasyEffects (100 to 250 MB); `lishkara-setup` hands
  over from it, and it can be removed:
  `sudo pacman -Rns easyeffects calf lsp-plugins-lv2`.
