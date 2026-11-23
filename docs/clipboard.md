# Clipboard history

Everything you copy, in a row of cards along the bottom of the screen, like
GNOME's Pano. **Copied images are read automatically**, on this machine, so
you can search screenshots by the words in them and copy their text.

```
╭─ Clipboard  [🔍 search…        ]  ✓All │ Text │ Images │ Pinned     5 items  Clear  ✕ ─╮
│ ┌──────────────┐ ┌──────────────┐ ┌──────────────┐ ┌──────────────┐                      │
│ │ Text · now  ☆│ │ Text · 2 min ☆│ │ Image · 5 min☆│ │ Text · 1 h   ★│                      │
│ │ sudo pacman  │ │ https://wiki…│ │   [picture]  │ │ Meeting moved│                      │
│ │  -Syu        │ │              │ │ Text: Total… │ │ to Thursday… │                      │
│ │     Ask Noor │ │     Ask Noor │ │ Copy text  … │ │     Ask Noor │                      │
│ └──────────────┘ └──────────────┘ └──────────────┘ └──────────────┘                      │
╰──────────────────────────────────────────────────────────────────────────────────────────╯
```

## Using it

**Super+V** opens it (or *Clipboard History* in the app launcher). Press
Super+V again or Esc to close it.

| Action | Result |
|---|---|
| Type | Search the text, and the text found in images. Every word must appear, in any order |
| ← → | Choose a card |
| Enter, or click a card | Put it back on the clipboard and close; then paste with Ctrl+V |
| Shift+Enter, or **Copy text** | For an image: copy the text found in it |
| **Ask Noor** | Open the [assistant](explain.md) on that text (explain, summarize, translate, ask) |
| ☆ | Pin it: pinned items are kept forever and survive **Clear** |
| 🗑 or Delete | Remove it (Delete works while the search field is empty) |
| **Clear** | Remove everything except pinned items |

Newest first. Copying something that's already in the history moves it to
the front instead of adding it twice.

## Text in images

When you copy an image (a screenshot, an image from a web page or a chat),
Noor's OCR model reads it in the background. The card says *Reading text…*,
then shows what it found. This takes about a second and happens only once per
image; the model is unloaded again when idle ([assistd](assistd.md)). The
text is saved with the item, so search and *Copy text* are instant
afterwards.

Turn it off with `ocr = false` (below), or with the OCR feature switch.

Coming next: **Live Text**, selecting text directly on the picture. The OCR
results already include where each line is on the image; the
[roadmap](roadmap.md) has the plan.

## Settings

```toml
[clipboard]
enabled   = true   # false: nothing new is saved (the window still opens)
max_items = 200    # not counting pinned items; the oldest go first
ocr       = true   # read the text in copied images
```

## Privacy

- Everything stays on this machine, in `~/.local/share/noor/clipboard/`.
  Nothing is uploaded, and OCR runs locally.
- Passwords copied from a password manager are **not saved**: managers mark
  them as secret (`x-kde-passwordManagerHint`, or wl-clipboard's "sensitive"
  state) and Noor skips them.
- The history isn't encrypted; it's protected like your other files. Use
  **Clear**, or delete that folder, to remove it.
- Very large copies (text over 4 MB, images over 32 MB) are skipped.

## How it works

- **Recording:** `noor-clipboard watch` is started with a COSMIC session (an
  autostart entry with `OnlyShowIn=COSMIC`, so other desktops with their
  own clipboard history, like Omarchy, aren't affected). It replaces itself
  with `wl-paste --watch noor-clipboard store`, which runs `store` once per
  copy with that copy's content: about 0.2 MB of memory between copies.
  Taking the content from `wl-paste` (not asking the clipboard again) means
  quick successive copies are all saved correctly.
- **Images:** saved as PNG; `noor-clipboard ocr <id>` then asks
  `noor-assistd` to read it and stores the text and the position of each
  line.
- **Storage:** `index.json` (newest first) plus one file per image or long
  text. Every change takes a file lock and writes the index atomically, so
  the recorder, OCR and the window never get in each other's way.
- **Window:** libcosmic, so it follows the COSMIC theme. It's a layer-shell
  surface (namespace `noor-clipboard`) above the dock. It holds a lock while
  open; starting it again closes it, and a crashed window never blocks the
  next one.
- **Shortcut:** `scripts/install-user.sh` adds Super+V to COSMIC's custom
  shortcuts (`~/.config/cosmic/com.system76.CosmicSettings.Shortcuts/v1/custom`)
  only if you have none yet; otherwise add it in COSMIC Settings → Keyboard
  → Custom shortcuts: command `noor-clipboard`.

From a terminal:

```sh
noor-clipboard list     # the history, newest first
noor-clipboard clear    # delete all but pinned items
```

## Testing notes

Checked in a nested COSMIC session (`scripts/dev-cosmic.sh`), with keyboard
input sent by `wtype`:

- Five copies 0.3 s apart (text, an image, text again) were all saved, in
  order; a repeat moved to the front.
- A copied screenshot was read automatically, and searching for a word in it
  found it.
- Enter put the exact same image bytes back on the clipboard; Shift+Enter
  copied its text; search, ←, and Enter on text worked.
- Storage: 5 unit tests (order, duplicates, pruning, pinning, long text, OCR
  results, search).

Not checked yet: clicking (the buttons and cards), Super+V from COSMIC's
shortcut settings, and the autostart at a real COSMIC login.
