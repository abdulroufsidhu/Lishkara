# Live Text

Open any image and select its text **right on the picture**, like on a phone.
It's the same Live Text as in the [clipboard history](clipboard.md#live-text-select-text-on-the-image),
as an app of its own.

## Opening an image

- In **Files**: right-click an image → **Open With** → **Live Text**.
- From the app list: **Live Text**, then choose an image.
- From a terminal: `lishkara-livetext picture.jpg`.

PNG, JPEG, WebP and BMP images open. The text is read on this machine by
[`lishkara-assistd`](assistd.md) when the image opens (about a second); the bar at
the bottom says *Reading the text…* until then.

## Selecting text

| Action | Result |
|---|---|
| Point at the image | The text is faintly tinted; the pointer turns into a text cursor over words |
| Press on a word and drag | Select; highlighted in your accent color, one band per line |
| Ctrl+C, or **Copy** | Copy the selection (lines keep their line breaks) |
| Ctrl+A, or **Select all** | Select everything |
| **Copy all text** | Copy all the text in the image |
| **Ask Lishkara** | Send the selection (or all the text) to the [assistant](explain.md) |
| Ctrl+O | Open another image |
| Esc | Clear the selection; with nothing selected, close |

## How it works

- `lishkara-livetext` is a libcosmic app, so it follows the COSMIC theme. The
  selection logic and the widget live in the `lishkara-livetext` library, shared
  with the clipboard history (and later the screenshot tool and image viewer).
- Images that aren't PNG are converted to PNG in memory for the OCR
  (`OcrWords`, see [architecture](architecture.md#d-bus-api-v1)). The file is
  never changed.
- The chooser is the desktop's file chooser (XDG portal).
- `scripts/install-user.sh` installs the app entry
  (`io.github.abdulroufsidhu.Lishkara.LiveText.desktop`, with the image MIME
  types, so it appears in Open With).

## Testing notes

Checked on Hyprland and in a nested COSMIC session: a 1910×1044 Chromium
screenshot of a GitHub page opened from the app entry, every block of text on
it was read, and Ctrl+A / Ctrl+C worked. Without a file, the window asked for
one with the portal's chooser.

Not checked yet: GIF and TIFF (left out for now), and clicking Open With in
COSMIC Files and dragging to select, because COSMIC has no virtual-pointer
protocol for scripts.
