# Clipboard history

Everything you copy, in a row of cards along the bottom of the screen, like
GNOME's Pano. **Copied images are read automatically**, on this machine, so
you can search screenshots by the words in them and copy their text.

```
╭─ Clipboard  [🔍 search…        ]  ✓All │ Text │ Images │ Pinned   5 items  ⚙  Clear  ✕ ─╮
│ ┌──────────────┐ ┌──────────────┐ ┌──────────────┐ ┌──────────────┐                      │
│ │ Text · now  ☆│ │ Text · 2 min ☆│ │ Image · 5 min☆│ │ Text · 1 h   ★│                      │
│ │ sudo pacman  │ │ https://wiki…│ │   [picture]  │ │ Meeting moved│                      │
│ │  -Syu        │ │              │ │ Text: Total… │ │ to Thursday… │                      │
│ │     Ask Lishkara │ │     Ask Lishkara │ │ Select text… │ │     Ask Lishkara │                      │
│ └──────────────┘ └──────────────┘ └──────────────┘ └──────────────┘                      │
╰──────────────────────────────────────────────────────────────────────────────────────────╯
```

## Using it

**Super+V** opens it, or the **clipboard button** on the left of the top
panel, or *Lishkara Clipboard* in the app launcher. Press Super+V (or the
button) again, or Esc, to close it.

To use another shortcut, open ⚙ in the clipboard history, click **Change**
under **Clipboard history → Shortcut** and press the new one. It needs Super,
Ctrl or Alt (or is an F key), so typing never opens the history, and one that
COSMIC or another custom shortcut already uses is refused, with what uses it.
Esc cancels. COSMIC Settings → Keyboard → Custom shortcuts changes the same
entry; the ⚙ page and the panel button's tooltip show whatever is set.

| Action | Result |
|---|---|
| Type | Search the text, and the text found in images. Every word must appear, in any order |
| ← → | Choose a card |
| Enter, or click a card | Put it back on the clipboard and close; then paste with Ctrl+V |
| Shift+Enter | For an image: copy all the text found in it |
| Space, or **Select text** | For an image: open **Live Text**, below |
| **Ask Lishkara** | Open the [assistant](explain.md) on that text (explain, summarize, translate, ask) |
| ☆ | Pin it: pinned items are kept forever and survive **Clear** |
| 🗑 or Delete | Remove it (Delete works while the search field is empty) |
| **Clear** | Remove everything except pinned items |
| **⚙** | [Settings](ai-settings.md): turn AI on or off, choose the text model, download or remove models, stop saving copies |

Newest first. Copying something that's already in the history moves it to
the front instead of adding it twice.

## Text in images

When you copy an image (a screenshot, an image from a web page or a chat),
Lishkara's OCR model reads it in the background. The card says *Reading text…*,
then shows what it found. This takes about a second and happens only once per
image; the model is unloaded again when idle ([assistd](assistd.md)). The
text is saved with the item, so search, Shift+Enter and Live Text are instant
afterwards.

Turn it off with `ocr = false` (below), or with the OCR feature switch.

## Live Text: select text on the image

Choose an image card and press **Space** (or click **Select text**). The
image fills the screen, and you select text **right on it**, like on a phone:

- Move the pointer over the image: the text is faintly tinted, so you can see
  what can be selected, and the pointer turns into a text cursor over words.
- **Press on a word and drag** to select; the selection is highlighted in
  your accent color, one band per line. Press outside the text to clear it.
- **Ctrl+C** or **Copy** copies the selection (lines keep their line
  breaks). **Ctrl+A** or **Select all** selects everything.
- **Copy all text** copies everything and closes; **Ask Lishkara** sends the
  selection (or all of it) to the [assistant](explain.md).
- **Esc** goes back to the cards.

Selection works word by word: `lishkara-assistd` returns a box for every word
(`OcrWords`, see [architecture](architecture.md#d-bus-api-v1)). The widget
is its own crate, `lishkara-livetext`, so the screenshot tool can use it too
(the [image viewer](livetext.md#in-the-image-viewer) has its own, in its patch). Images read by an older `lishkara-assistd` (before Live
Text) get one box per line instead, so a whole line is selected at a time.

## Settings

Click **⚙** in the window ([settings](ai-settings.md)), or edit the file:

```toml
[clipboard]
enabled   = true   # false: nothing new is saved (the window still opens)
max_items = 200    # not counting pinned items; the oldest go first
ocr       = true   # read the text in copied images
```

## Privacy

- Everything stays on this machine, in `~/.local/share/lishkara/clipboard/`.
  Nothing is uploaded, and OCR runs locally.
- Passwords copied from a password manager are **not saved**: managers mark
  them as secret (`x-kde-passwordManagerHint`, or wl-clipboard's "sensitive"
  state) and Lishkara skips them.
- The history isn't encrypted; it's protected like your other files. Use
  **Clear**, or delete that folder, to remove it.
- Very large copies (text over 4 MB, images over 32 MB) are skipped.

## How it works

- **Recording:** `lishkara-clipboard watch` is started with a COSMIC session (an
  autostart entry with `OnlyShowIn=COSMIC`, so other desktops with their
  own clipboard history, like Omarchy, aren't affected). It replaces itself
  with `wl-paste --watch lishkara-clipboard store`, which runs `store` once per
  copy with that copy's content: about 0.2 MB of memory between copies.
  Taking the content from `wl-paste` (not asking the clipboard again) means
  quick successive copies are all saved correctly.
- **Images:** saved as PNG; `lishkara-clipboard ocr <id>` then asks
  `lishkara-assistd` to read it and stores the text and the box of each word
  (`items/<id>.words.json`).
- **Storage:** `index.json` (newest first) plus one file per image or long
  text. Every change takes a file lock and writes the index atomically, so
  the recorder, OCR and the window never get in each other's way.
- **Window:** libcosmic, so it follows the COSMIC theme. It's a layer-shell
  surface (namespace `lishkara-clipboard`) above the dock. It holds a lock while
  open; starting it again closes it, and a crashed window never blocks the
  next one.
- **Panel button:** `lishkara-clipboard-applet`, a COSMIC panel applet
  (`X-CosmicApplet=true`). `scripts/install-user.sh` adds it to the left of
  the top panel (after Workspaces and Applications) through
  `scripts/panel-applet.sh`, which only appends it to your panel's
  `plugins_wings` and leaves everything else as it is. Clicking it runs
  `lishkara-clipboard`, which opens the window, or closes it when it's open.
- **Shortcut:** `scripts/install-user.sh` adds Super+V to COSMIC's custom
  shortcuts (`~/.config/cosmic/com.system76.CosmicSettings.Shortcuts/v1/custom`)
  only if you have none yet; otherwise add it in COSMIC Settings → Keyboard
  → Custom shortcuts: command `lishkara-clipboard`. The ⚙ page changes the
  key of that entry in the same file, or adds the entry if it's missing
  (`lishkara-config`'s `shortcut` module).

From a terminal:

```sh
lishkara-clipboard list     # the history, newest first
lishkara-clipboard clear    # delete all but pinned items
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
- Live Text: a copied invoice image was read into 23 words with boxes in
  under a second; Space opened it full-screen, Ctrl+A highlighted every line
  in the accent color, Ctrl+C copied the text with its line breaks, and Esc
  went back to the cards with the search field focused. Selection logic:
  3 unit tests (hit-testing, dragging across lines, backwards drags).

Not checked yet: anything with the mouse (dragging to select, clicking cards
and buttons), because COSMIC has no virtual-pointer protocol for scripts;
Super+V from COSMIC's shortcut settings; and the autostart at a real COSMIC
login.
