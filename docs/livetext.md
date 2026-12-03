# Live Text

Select the text in a picture **right on the picture**, like on a phone. It's
read on this computer by [`lishkara-assistd`](assistd.md)'s OCR. Live Text is
in two places:

- **[Lishkara Viewer](viewer.md)** (COSMIC's image viewer, forked): every
  picture you open.
- The [clipboard history](clipboard.md#live-text-select-text-on-the-image):
  copied images.

## In the image viewer

Open any picture as usual (Files, or the app list). After about a third of a
second (so flipping through photos stays quick) its text is read, and
lightly tinted in your accent colour. There is no mode to enter:

| Action | Result |
|---|---|
| Point at text | The pointer turns into a text cursor |
| Press on a word and drag | Select; highlighted in your accent colour, across lines |
| Drag anywhere else | Pans the picture, as before |
| Ctrl+C | Copy the selection (lines keep their line breaks) |
| Esc | Clear the selection |
| **Live Text** button (first on the toolbar) | The focused mode: the picture is dimmed so the text stands out, with **Select all** and **Copy text**; Esc or **Done** leaves |

The text is read again after a crop, rotation, [enhance](enhance.md) or undo.
Pictures larger than 2800 pixels on the long side are scaled down for reading
(faster; text that small isn't readable anyway). The picture is never changed.

Icons aren't text: the OCR model reads any small shape as letters (a panel's
Wi-Fi and battery icons come out as `88D` or `$n`), so `lishkara-assistd`
leaves out "words" that have no letters or digits, are far wider than their
letters could be, or are a short odd mix standing on their own. Short words
in sentences ("I", "a", "5%") are kept.

## How it works

- [Lishkara Viewer](viewer.md), a fork of COSMIC's viewer, asks Lishkara for
  the words with `lishkaractl words -` (a PNG in, one word per line out:
  `x  y  width  height  line  text`), so the viewer gains no dependencies,
  and none of this appears where Lishkara isn't installed.
- The overlay is a tool like crop and markup (`viewer_tools::live_text`).
  With no tool active it still takes presses that land on words; everything
  else pans and zooms as usual.
- The clipboard history uses the same selection logic, from the
  `lishkara-livetext` library (a libcosmic widget).

The Live Text app (Open With → Live Text) was retired once the viewer had it.

## Testing notes

Checked in a nested COSMIC session with the viewer (then a patch of COSMIC's
own viewer, now [Lishkara Viewer](viewer.md)): a
Chromium screenshot of a GitHub page opened from Files had its text read and
tinted without pressing anything, and the panel icons in an earlier
screenshot were no longer read as words. Dragging to select and Ctrl+C are
still to be checked by hand (COSMIC has no virtual pointer for scripts).
