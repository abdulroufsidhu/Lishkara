# Display colours

**Settings › Displays › Colours** sets each display's colours: a preset,
and Saturation and Warmth to fine-tune them (the undo button next to each
puts it back to 0). Each display keeps its own, following it from port to
port: they're stored by the maker, product and serial number in its EDID
(the port's name for a display without one), in COSMIC's compositor
settings, `display_colors`. Changes show at once.

| Preset | What it does |
|---|---|
| **Automatic** (the default) | Tuned to the display (below) |
| **Natural** | True, standard (sRGB) colours, where the display can show more |
| **Vivid** | Richer, more saturated colours |
| **Warm** / **Cool** | Warmer or cooler whites |
| **Display's own** | The display's colours, unchanged |

## Automatic

Every display reports its colour primaries in its EDID. Automatic compares
the colours it can show with standard sRGB:

- **Wide colour** (above 115% of sRGB, many OLED and premium screens):
  photos and pages made for standard screens look oversaturated on it, skin
  sunburnt. Automatic maps sRGB to the display's primaries, so colours are
  true.
- **Limited colour** (below 85%, many budget laptop panels; a ThinkPad
  T480s's reads 67%): colours look washed out. Automatic makes them up to
  20% richer, more the more limited the panel.
- **Standard**, or a display that doesn't report its colours: unchanged.

White stays white in every preset, and nothing goes brighter than the
display's full output.

## How

The compositor (Lishkara's cosmic-comp patch,
`packaging/cosmic/cosmic-comp/display-colors.patch`) turns the settings into
a colour matrix the GPU's display hardware applies (the CRTC's CTM): no
extra rendering, no battery cost. Displays whose driver has no colour
matrix are left as they are. Settings' page is Lishkara's cosmic-settings
patch (`packaging/cosmic/cosmic-settings/display-colors.patch`).

The matrix works on the display signal as it is (gamma-encoded), as night
lights do; it isn't a calibrated colour profile, which needs a
colorimeter.

## When nothing changes

The compositor logs each display's colours as it sets them:

```sh
journalctl -b | grep -i "display colours\|colour matrix"
```

No line at all: the compositor running isn't Lishkara's (`pacman -Q
lishkara-cosmic-comp`; log out and in after installing it). "has no colour
matrix (CTM)": that display's driver can't change colours.
