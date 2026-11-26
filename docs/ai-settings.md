# Settings (AI and clipboard)

One place to control Lishkara's on-device AI: open the
[clipboard history](clipboard.md) (Super+V, or the clipboard button in the
top panel) and click **⚙**. The settings open over the screen; **Esc** or ✕
goes back to the cards. Changes apply right away; there's no Save button.

```
Settings                                                          ✕
AI
┌────────────────────────────────────────────────────────────────┐
│ Use AI on this computer                                   [on] │
└────────────────────────────────────────────────────────────────┘
Features
┌────────────────────────────────────────────────────────────────┐
│ Read text in images             Model: 12 MB, downloaded  [on] │
│ Read copied images                                        [on] │
│ Explain, summarize and translate                          [on] │
└────────────────────────────────────────────────────────────────┘
Text model
┌────────────────────────────────────────────────────────────────┐
│ Model            [Automatic (Ternary Bonsai 1.7B + Qwen3 1.7B)▾]│
│ Translate into                                     [English ▾] │
└────────────────────────────────────────────────────────────────┘
Downloaded models · 2.7 GB on disk
┌────────────────────────────────────────────────────────────────┐
│ Ternary Bonsai 4B   best answers… · 1.1 GB · not in use [Remove]│
│ …                                                              │
└────────────────────────────────────────────────────────────────┘
Clipboard history
┌────────────────────────────────────────────────────────────────┐
│ Save what you copy                                        [on] │
└────────────────────────────────────────────────────────────────┘
```

## What each setting does

| Setting | Effect | In `lishkara.toml` |
|---|---|---|
| **Use AI on this computer** | The master switch. Off: no model is ever loaded, and every AI feature is unavailable | `[intelligence] enabled` |
| **Read text in images** | Live Text, OCR of screenshots and pictures | `[features] ocr` |
| **Read copied images** | The clipboard history reads images as you copy them | `[clipboard] ocr` |
| **Explain, summarize and translate** | The [assistant](explain.md) | `[features] explain` |
| **Model** | The text model. *Automatic* picks for this computer: a fast model for short text and one that reads long text faster. Choosing a model uses it for everything | `[llm] short_model`, `long_model` |
| **Translate into** | The default language for Translate | `[llm] translate_to` |
| **Save what you copy** | The clipboard history records new copies (what's saved stays) | `[clipboard] enabled` |

Feature switches can be changed only while AI is on. If you've set different
short and long models by hand, the Model list shows *Custom* and leaves them
alone until you pick something else.

## Models

**Downloaded models** lists every model Lishkara knows, its size, and whether
it's downloaded and in use. **Download** fetches it (checksum-verified, the
same as `lishkaractl models install`); **Remove** deletes it. A model the
current settings use can't be removed: choose another model or turn the
feature off first. If the chosen text model isn't downloaded yet, the Model
row has a **Download** button too.

## How it works

- Each change edits `~/.config/lishkara/lishkara.toml` in place, keeping your
  comments and layout (`Config::set` in `lishkara-config`, written atomically).
  If the file doesn't exist yet, it's created from the documented defaults.
- Then `lishkara-assistd` is restarted if it's running (`systemctl --user
  try-restart lishkara-assistd`), so it uses the new settings; an answer being
  written at that moment stops. If it isn't running, it reads them when it's
  next started.
- The page is the `lishkara-settings` library (a libcosmic component: state,
  `update`, `view`); `lishkara-clipboard` shows it on a layer surface of its own
  (namespace `lishkara-settings`), since the history bar is too low for it.
  It follows the COSMIC theme.

## Testing notes

- `Config::set`: 2 unit tests (comments and the comment after a value are
  kept; a missing file is created from the defaults).
- On screen (as a standalone window, before it moved into the clipboard),
  in nested COSMIC and on Hyprland: every section shows the
  real state of this machine (tier *full*: Automatic = Ternary Bonsai 1.7B +
  Qwen3 1.7B, five models downloaded, 2.7 GB on disk); Remove is enabled
  only for the model not in use.
- `systemctl --user try-restart lishkara-assistd` restarts a running daemon
  (new PID, answers on D-Bus).
- Not checked yet: the ⚙ button and the page inside the clipboard; clicking
  switches, the dropdowns and the buttons (no
  scripted pointer, and the switches don't take keyboard focus), and a
  download started from the app.
