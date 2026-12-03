# Enhance

Improve a photo **on this computer**, like the one-tap fixes on Samsung and
vivo phones. It lives in COSMIC's image viewer, next to
[Live Text](livetext.md): the **Enhance** button (a magic wand) opens a menu.

| Choice | What it does | Speed |
|---|---|---|
| **Auto fix** | Brightens dark photos, balances flat or washed-out ones, brings out shadow detail, lifts dull colours a little | Instant (0.1 s for 1280×720), no model |
| **Clean up** | Same size; removes noise and JPEG blocks (grainy phone photos, screenshots of screenshots) | About 5 s for 640×360 |
| **Upscale 2×** / **4×** | Bigger and sharper; removes noise and JPEG blocks | About 4 s for 640×360, 35 s for full HD (8-thread laptop CPU) |
| **Copy subject** | The main person or thing without its background, on the clipboard (a PNG with transparency): paste it into a chat, a document or another picture | Under a second |
| **Blur background** | The portrait look: the main person or thing stays sharp, the rest is blurred | Under a second |
| **Erase objects** | Paint over something unwanted (a person in the back, a bin, a wire); it's filled in with what would plausibly be behind it | About 2 s, any picture size |

While Clean up or Upscale works, the toolbar shows how far it has got
(*37%*). The result is an ordinary edit, like a crop: a message says
*Enhanced* with **Undo**; Ctrl+Z, redo and **Save** / **Save as** work as
usual. Nothing leaves the computer.

**Compare**: after an enhance, a split-picture button appears next to the
wand. **Hold** it to see the picture as it was (at the same size and place, so
nothing jumps); let go to see the result again.

Clean up and Upscale are greyed out, with the reason, for pictures bigger than
full HD (1920×1080; they rarely need it and it would take minutes). Upscale is
also greyed out while the picture has markup (it would no longer line up);
enhance first, then mark up.

## Auto fix

Classic image processing, no AI (`lishkara-enhance`, `auto.rs`):

1. **Levels**: the darkest 0.5 % becomes black and the brightest 0.5 % white,
   limited so fog and night scenes stay believable.
2. **Brightness curve**: a gamma that brings the middle tone of a dark (or
   blown-out) photo towards normal. Photos already near normal are left alone.
3. **Local contrast**: CLAHE on the brightness at half strength, which
   brings out detail in shadows without the over-processed "HDR" look.
4. **Colour**: hue never changes; colour is carried over to the new
   brightness and dull colours are lifted more than vivid ones.

We looked at small "low-light" models first. The good small one (Zero-DCE++)
is licensed for non-commercial use only, and the classic method is instant
and predictable.

## Copy subject and Blur background

Both start from a mask of the photo's main subject, made by U²-Netp (Xuebin
Qin et al., [U²-Net](https://github.com/xuebinqin/U-2-Net), Apache-2.0; 4.6
MB), the small version of a "salient object" model: it finds whatever the
photo is *of*. It reads a 320×320 copy; the mask is scaled back up and its
edge softened, so hair and fur fade out instead of being cut with a hard line.

- **Copy subject** trims the picture to the subject (plus a small margin)
  and makes everything else transparent. It's put on the clipboard, not
  applied as an edit.
- **Blur background** blurs the whole picture (the strength grows with its
  size), then puts the subject back sharp, with a feathered edge. It's an
  edit like the others: Compare, undo and Save work.

It picks the *main* subject: in a picture of many things, small ones count as
background. When nothing stands out it says *no clear subject found*.

The model file is rembg's ONNX conversion (rembg is MIT), downloaded once:
`lishkaractl models install u2netp`.

## Erase objects

**Enhance → Erase objects** switches the toolbar to a brush: paint over what
to remove (it shows in translucent red), as many strokes as needed. The
slider sets the brush size; **↶** or Ctrl+Z takes back the last stroke;
**Erase** fills it in, **Cancel** leaves without changes. The result is an
edit like the others: Compare, undo and Save work.

Paint a little beyond the object, over its shadow too; the painted area is
also grown by a few pixels so edges don't leave a halo. Best on smallish
things against a fairly regular background (sky, grass, a wall, a floor).
Large objects or busy backgrounds can leave a smudge: undo and paint a
smaller part at a time.

It uses MI-GAN (Picsart AI Research, MIT; 28 MB), the authors' ONNX
pipeline: it crops around the painted area itself, fills it in at 512×512
and puts it back, so the rest of the picture is untouched and size doesn't
matter. Installed once with `lishkaractl models install migan-pipeline-v2`.

## Upscale

[Real-ESRGAN](https://github.com/xinntao/Real-ESRGAN)'s small general model,
`realesr-general-x4v3` (BSD-3-Clause; 1.2 M parameters, 4.9 MB), made for
real-world photos. It runs on the CPU with
[rten](https://github.com/robertknight/rten), the engine OCR already uses:

- The picture is processed in 192-pixel tiles with 12 pixels of context
  around each, so memory stays small and there are no seams.
- The model always makes it 4× bigger; for 2× the result is scaled back down
  (Lanczos), as Real-ESRGAN's own tool does. That is still much sharper than
  plain resizing. Clean up scales it all the way back to 1×.

### The model file

Real-ESRGAN publishes PyTorch weights only, so Lishkara makes the ONNX file
itself from the official `realesr-general-x4v3.pth` (release v0.2.5.0).
`scripts/convert-esrgan.py` defines the network (SRVGGNetCompact, from the
paper's code) and exports it; with torch 2.15.0 the file is byte-identical on
every run, so the [catalog](models.md) pins its checksum.

It's hosted on Lishkara's
[`models-1` release](https://github.com/abdulroufsidhu/Lishkara/releases/tag/models-1),
with Real-ESRGAN's license, and installed once with:

```sh
lishkaractl models install realesr-general-x4v3
```

To make it yourself instead (the result is the same file):

```sh
curl -LO https://github.com/xinntao/Real-ESRGAN/releases/download/v0.2.5.0/realesr-general-x4v3.pth
uv run --index https://download.pytorch.org/whl/cpu --index-strategy unsafe-best-match \
    --with torch --with onnx scripts/convert-esrgan.py realesr-general-x4v3.pth realesr-general-x4v3.onnx
lishkaractl models import realesr-general-x4v3.onnx
```

Without it, Clean up and Upscale say the model isn't installed; Auto fix
always works.

## From a terminal

```sh
lishkaractl enhance auto photo.jpg -o fixed.png
lishkaractl enhance upscale photo.jpg -o bigger.png            # 2×
lishkaractl enhance upscale --scale 4 photo.jpg -o bigger.png
lishkaractl enhance clean photo.jpg -o clean.png               # same size
lishkaractl enhance clean --progress photo.jpg -o clean.png     # "progress 0.42" lines on stderr
lishkaractl enhance cutout photo.jpg -o subject.png             # transparent around the subject
lishkaractl enhance blur photo.jpg -o portrait.png
lishkaractl enhance erase --mask mask.png photo.jpg -o erased.png   # mask: white where to erase
lishkaractl enhance auto - < photo.png > fixed.png              # stdin → stdout
```

Input: PNG, JPEG or WebP. Output: PNG.

## How it fits together

- `crates/lishkara-enhance`: the auto fix, the upscaler, the subject mask
  and the eraser (a library).
- `lishkaractl enhance`: runs them in its own process, so nothing stays in
  memory afterwards; no daemon is involved.
- COSMIC's image viewer, patched (`packaging/cosmic/cosmic-viewer/`, built
  and installed by `scripts/cosmic-patches.sh`): the button and menu, the
  progress (read from `--progress` on a worker thread), and an
  `EnhanceOperation` that keeps the picture before and after, for Compare,
  undo, redo and saving. The
  viewer calls `lishkaractl`, so it gains no dependencies, and the button only
  appears where Lishkara is installed.

## Testing notes

Checked from the terminal on a darkened 1280×720 photo (Auto fix: much
brighter, natural colour, 0.1 s) and a 640×360 JPEG (Upscale 2×: clean edges,
blocks gone, no tile seams, 4.3 s). The viewer's button and menu were built
and opened in a nested COSMIC session; clicking through them is still to be
checked by hand (COSMIC has no virtual pointer for scripts).
