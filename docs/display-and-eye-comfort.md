# Display and eye comfort

**Status:** brightness slider done (COSMIC patch); the rest is design, implemented in the shell and session milestones.

## A "True Tone"-like white point

Apple's True Tone uses an ambient **color** sensor. The reference laptop, like
most PC laptops, has none, so Lishkara approximates it:

| Source | Behavior | Default |
|---|---|---|
| Time of day | ~6500 K day → ~5000 K evening → ~4200 K late night; 30-minute transitions so the shift is never noticed. Subtle, not an orange "night mode" | On |
| Ambient light sensor (if present, via `iio-sensor-proxy`) | Adjusts brightness, and warmth where possible | On if the hardware exists |
| Webcam light sampling (about 1 frame per minute) | Estimates room light color | **Off**. Clearly labeled, since it costs privacy and a little battery |

Implementation: the compositor's color temperature control (`hyprsunset` on
Hyprland).

## Brightness

COSMIC's own brightness slider (in the battery menu of the top panel) is
patched, no add-on. It looks exactly like stock COSMIC; only how it moves
changes:

| Slider position | 0% | 10% | 25% | 50% | 75% | 100% |
|---|---|---|---|---|---|---|
| Brightness | 0% | 1.8% | 9.0% | **30%** | 61% | 100% |

- **The left half is the dark range** (0–30%), the right half the rest
  (30–100%), along one smooth curve (`light = position^1.737`). The dimmest
  values get the most room, and every one of the 20 lowest raw steps can be
  reached. The stock straight slider gives the dimmest 1% about two pixels.
  Panels with 20 steps or fewer keep a straight slider.
- **It reaches zero.** Stock COSMIC stops at 1 (out of 1515 here). The
  settings daemon now allows 0; on many laptops that turns the backlight off,
  as on a Mac. The brightness-up key brings it back.
- **Only the slider, no number**: the slider's spot isn't the share of light,
  so a percentage would only confuse.
- **The brightness keys move along the same curve**: 20 even steps of the
  slider (raw 0, 8, 28, 56 … 1515 here), so the dark end gets fine steps and
  the lowest one goes to 0.
- **The on-screen indicator** that pops up for the keys sits at the same spot
  as the panel's slider, also without a number.
- The slider keeps its exact spot unless something else (keys, Settings)
  changes the brightness.

### The patches

| Package | Patch | What it changes |
|---|---|---|
| `cosmic-applets` | `packaging/cosmic/cosmic-applets/brightness-slider.patch` | Battery applet: dark-first slider curve (`brightness_curve.rs`), no number |
| `cosmic-applets` | `packaging/cosmic/cosmic-applets/sound-effects-toggle.patch` | Sound applet: a Sound effects switch ([sound.md](sound.md)) |
| `cosmic-settings-daemon` | `packaging/cosmic/cosmic-settings-daemon/brightness.patch` | `min_brightness()` is 0; brightness keys step along the curve |
| `cosmic-osd` | `packaging/cosmic/cosmic-osd/brightness-slider.patch` | On-screen indicator on the curve, no number |

The three packages carry the same `brightness_curve.rs`; change it in all
three together.

`scripts/cosmic-patches.sh` rebuilds the installed versions from Arch's
packaging with these patches (`pkgrel` + `.1`) and installs them; it asks for
your password. A system update to a newer COSMIC brings back the stock
packages, so run it again after one (if a patch no longer applies, it stops
there and the stock package stays).

Testing: `cargo test -p cosmic-applet-battery brightness` in the patched
source checks the curve (ends at 0 and full, half-way = 30%, every one of the
20 dimmest steps reachable, coarse panels straight, round trips).

## Light and dark mode

One system-wide switch, through the **freedesktop `color-scheme`** setting
(`org.freedesktop.appearance color-scheme`). GTK4/libadwaita apps, Qt apps,
Firefox and websites (`prefers-color-scheme`) all follow it.

Modes: **Light / Dark / Automatic** (at sunset or on a schedule).

## Palette rules

- No pure black (`#000`) or pure white (`#fff`) backgrounds; use soft
  near-black and warm off-white.
- Text contrast meets **WCAG AA** at least.
- Calmer, slightly desaturated accents in dark mode.
- Grayscale font antialiasing; hinting tuned for ~1080p panels.
- Optional ICC color profile for calibrated panels.

## Wallpapers

- **Style:** minimal, vibrant and easy on the eyes. Soft abstract gradients or
  smooth organic shapes in 2–3 harmonious colors, with no busy texture.
- **Every wallpaper has a light and a dark variant** from the same design. The dark
  variant lowers brightness and saturation so it doesn't glow at night.
- Switching the theme mode **crossfades** between them.
- The system **accent color** can be taken from the wallpaper.
- Made as SVG or generated procedurally: sharp at any resolution, tiny files,
  and the project owns the license.
