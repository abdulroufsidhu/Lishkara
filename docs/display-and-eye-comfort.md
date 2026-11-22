# Display and eye comfort

**Status:** design; implemented in the shell and session milestones.

## A "True Tone"-like white point

Apple's True Tone uses an ambient **color** sensor. The reference laptop, like
most PC laptops, has none, so Noor approximates it:

| Source | Behavior | Default |
|---|---|---|
| Time of day | ~6500 K day → ~5000 K evening → ~4200 K late night; 30-minute transitions so the shift is never noticed. Subtle, not an orange "night mode" | On |
| Ambient light sensor (if present, via `iio-sensor-proxy`) | Adjusts brightness, and warmth where possible | On if the hardware exists |
| Webcam light sampling (about 1 frame per minute) | Estimates room light color | **Off**. Clearly labeled, since it costs privacy and a little battery |

Implementation: the compositor's color temperature control (`hyprsunset` on
Hyprland).

## Light and dark mode

One system-wide switch, through the **freedesktop `color-scheme`** setting
(`org.freedesktop.appearance color-scheme`). GTK4/libadwaita apps, Qt apps,
Chrome and websites (`prefers-color-scheme`) all follow it.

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
