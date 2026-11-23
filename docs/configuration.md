# Configuration

All user configuration lives in **one TOML file**, `~/.config/noor/noor.toml`.
The Settings app (planned) is just a front-end for this file. Power users edit
text, and everyone else clicks.

- Missing file or missing keys → built-in defaults. A file with only the keys
  you want to change is valid.
- Unknown keys are reported as warnings, not errors, so newer config files work
  with older versions.
- Packaged defaults: `/usr/share/noor/noor.toml` (`data/config/noor.toml` in
  the repo).

## Full reference

```toml
[intelligence]
enabled = true            # master switch: false = assistd never loads a model

[features]                # one switch per feature
ocr      = true
explain  = true           # Explain / Summarize / Translate / Ask (needs ~1.5 GB of models)
describe = false          # Milestone 4
speak    = false          # Milestone 3

[assist]
threads = 0               # 0 = number of physical cores (from the hardware probe)
engine_idle_seconds = 300 # unload an engine after this much idle time
exit_idle_seconds   = 600 # exit assistd when nothing is loaded for this long

[ocr]
notify = true             # desktop notification after copying

[llm]                     # text model engine — see explain.md
server = ""               # path to llama-server; "" = search standard places
short_model = "auto"      # model for short input: catalog id or "auto"
long_model  = "auto"      # model for long input:  catalog id or "auto"
long_input_tokens = 600   # route longer input to long_model (until speeds are learned)
context = 4096            # tokens of input + output; bigger = more RAM
max_output_tokens = 768
translate_to = "English"
kv_cache = "q8_0"         # "q8_0" saves ~230 MB vs "f16" at the same speed

[shell]
position   = "top"        # "top" or "bottom"
height     = 32
animations = true         # false = all CSS transitions and animations off
modules    = ["workspaces", "clock", "intelligence", "network", "volume", "battery"]
clock_format = "%a %d %b  %H:%M"
# Optional extra modules: "launcher" (Apps button), "taskbar" (open windows).

[dock]                    # pinned apps live in ~/.config/noor/dock.json
enabled   = true
icon_size = 44
autohide  = false         # true = hidden until the pointer touches the bottom edge

[clipboard]               # history: Super+V; see clipboard.md
enabled   = true
max_items = 200           # not counting pinned items
ocr       = true          # read the text in copied images, on this machine

[hardware]
tier = "auto"             # "auto" | "essential" | "lite" | "full" | "accelerated"
```

## Choosing text models

`"auto"` picks the catalog's default for your hardware tier: Ternary Bonsai
1.7B for short input and Qwen3 1.7B for long input on `lite` and up, nothing on
`essential`. To use another model, set its id (from `noorctl models list`):

```toml
[llm]
short_model = "bonsai-4b"   # better answers, ~2× slower
long_model  = "bonsai-4b"   # the same model for everything: no switching
```

An explicit choice works on any tier. How requests are routed between the
two: [explain.md](explain.md#picking-a-model-per-request).

## Feature switches

A feature works only when **both** `intelligence.enabled` and the feature's own
switch are `true`. Turning a feature off:
- makes `assistd` reject requests for it,
- hides it in the shell,
- leaves its downloaded model in place. "Remove model" in Settings or
  `noorctl models remove <feature>` deletes it.

## CSS

`~/.config/noor/style.css` overrides the shell's appearance. It's reloaded
live. See [shell.md](shell.md#theming).

## Files Noor writes

| Path | Contents |
|---|---|
| `~/.local/share/noor/models/` | Downloaded models |
| `~/.local/state/noor/speeds.json` | Measured speed of each text model on this machine (routing) |
| `~/.local/state/noor/llama-server.log` | Output of the last text model server |
| `$XDG_RUNTIME_DIR/noor/` | The model server's private socket (in RAM, gone at logout) |

## Environment variables

| Variable | Effect |
|---|---|
| `NOOR_CONFIG` | Use this config file instead of `~/.config/noor/noor.toml` |
| `NOOR_LLAMA_SERVER` | Path to `llama-server` (when `[llm] server` is empty) |
| `RUST_LOG` | Log level filter, e.g. `noor_assistd=debug` |
