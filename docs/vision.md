# Vision

## What Lishkara is

A Linux desktop that is:

1. **Light**: a lean Wayland session that idles at roughly 200–300 MB of RAM
   (*estimate, to be measured*). It still boots on 512 MB machines with
   intelligence off.
2. **Fast and battery-friendly**: tuned for the machine it runs on. Effects
   are configurable and switch off automatically on weak GPUs, and nothing
   polls in the background.
3. **Easy on the eyes**: a gentle warm white point schedule, soft light and
   dark palettes, and calm, vibrant wallpapers with light and dark variants.
4. **Quietly intelligent**: small local models that help when asked:
   - copy text from anything on screen,
   - explain, translate or summarize it,
   - read it aloud, including in your own voice,
   - describe the screen for people who can't see it when an app has no
     accessibility support.

## Principles

| Principle | In practice |
|---|---|
| Nothing runs unless the user asks | Models load on request and unload when idle; `assistd` exits entirely when unused |
| Smallest model that does the job | A 10 MB OCR model before a 2 GB vision model; text-first routing |
| Race to idle | Finish quickly on the most efficient hardware, then sleep |
| Hide latency | Start loading the model the moment a hotkey is pressed, while the user is still selecting |
| Measure, don't guess | Model choice comes from an on-device calibration benchmark, not from spec sheets |
| Every feature is a switch | Master "Intelligence" switch plus one switch per feature, each showing its RAM and disk cost |
| Local by default | Cloud providers are opt-in, per request |
| One toolkit in the base | GTK4 + libadwaita only; Qt is installed only if the user installs a Qt app |

## What Lishkara is not

- **Not a new kernel or compositor.** Lishkara builds a shell and services on top of
  Arch Linux and an existing Wayland compositor.
- **Not a cloud assistant.** Cloud models may be offered later as an opt-in
  provider, but the core works offline.
- **Not a GNOME or KDE fork.** It borrows GNOME's look through libadwaita, but not
  GNOME Shell's weight.

## Target users

- People on older or modest hardware who want a modern, smooth desktop.
- Content creators who want local text-to-speech in their own voice.
- People with disabilities using apps that lack accessibility support.
