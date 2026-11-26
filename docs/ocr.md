# Copy text from screen (OCR)

Select any region of the screen, and the text in it lands on the clipboard. This
works on images, videos, error dialogs, and apps that don't let you select text.
It's the equivalent of macOS Live Text.

## Usage

```sh
lishkaractl ocr                 # select a region with the mouse → text copied
lishkaractl ocr --print         # also print the text to stdout
lishkaractl ocr --file img.png  # OCR an existing image (no selection, no clipboard)
```

### Hotkey (Hyprland)

Add a bind to your Hyprland config, for example **Super+Shift+T**:

```
bind = SUPER SHIFT, T, exec, lishkaractl ocr
```

On Omarchy, put it in `~/.config/hypr/bindings.conf`. Lishkara's own session will
ship this bind by default.

## Pipeline

```
1. lishkaractl calls Prepare("ocr")  → assistd starts loading models (≈ in parallel)
2. slurp                          → user selects a region (Esc cancels, nothing happens)
3. grim -g <region> -             → PNG bytes (never written to disk)
4. Ocr(png)                       → assistd:
       a. decode PNG, convert to greyscale tensor
       b. text detection model    → word boxes
       c. group words into lines (reading order)
       d. text recognition model  → text per line
5. wl-copy                        → clipboard
6. notify-send                    → "Copied 3 lines" (switchable)
```

**Privacy:** the screenshot goes straight from `grim` to `assistd` in memory,
is never written to disk, and never leaves the machine.

## Engine

Milestone 1 uses [`ocrs`](https://github.com/robertknight/ocrs) 0.14, a
pure-Rust OCR engine. Its two ONNX models (detection 2.5 MB plus recognition
9.7 MB) run on the pure-Rust RTen runtime, with no native ONNX Runtime library
needed. See [ADR 0005](decisions/0005-ocrs-first.md).

**Line order:** ocrs orders lines for multi-column documents, which scrambled
dialogs in testing (a short last line came out first). Lishkara re-sorts lines
top-to-bottom, and left-to-right within a row (e.g. `Cancel` before `Retry`).

**Known limitation:** trailing punctuation right after a closing quote is
sometimes dropped (`"mesa 26.2.5".` → `"mesa 26.2.5"`).

| | ocrs (Milestone 1) | PP-OCRv5 via `oar-ocr` (later) |
|---|---|---|
| Scripts | Latin alphabet | 100+ languages incl. Arabic, Urdu, CJK |
| Dependencies | Pure Rust | ONNX Runtime (native library) |
| Model size | ~10 MB | ~15–20 MB per language |

The engine is behind the internal engine interface, so adding PP-OCR is a new
engine, not a rewrite.

## Models

```sh
lishkaractl models install ocr
```

This downloads `text-detection.onnx` and `text-recognition.onnx` into
`~/.local/share/lishkara/models/ocrs/`.
Downloads resume after interruption, retry when stalled, and are verified
against the SHA-256 checksums in the model catalog
(see [models.md](models.md)).

## Performance targets

| Step | Target | Measured (release build, reference laptop) |
|---|---|---|
| Model load (cold) | < 500 ms, hidden behind the region selection | **8 ms** |
| OCR of a dialog (720×400 and 1280×720) | < 300 ms | **~310–325 ms** |
| assistd memory with OCR loaded | — | ~78 MB RSS (peak ~170 MB during recognition) |

Recognition time depends mostly on the amount of text, not on the image size.
Full numbers: [benchmarks.md](benchmarks.md#ocr).
