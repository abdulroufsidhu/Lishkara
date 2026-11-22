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

## Full reference (Milestone 1)

```toml
[intelligence]
enabled = true            # master switch: false = assistd never loads a model

[features]                # one switch per feature
ocr      = true
explain  = false          # Milestone 2
describe = false          # Milestone 4
speak    = false          # Milestone 3

[assist]
threads = 0               # 0 = number of physical cores (from the hardware probe)
engine_idle_seconds = 300 # unload an engine after this much idle time
exit_idle_seconds   = 600 # exit assistd when nothing is loaded for this long

[ocr]
notify = true             # desktop notification after copying

[shell]
position   = "top"        # "top" or "bottom"
height     = 32
animations = true         # false = all CSS transitions and animations off
modules    = ["workspaces", "clock", "intelligence", "battery"]
clock_format = "%a %d %b  %H:%M"

[hardware]
tier = "auto"             # "auto" | "essential" | "lite" | "full" | "accelerated"
```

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

## Environment variables

| Variable | Effect |
|---|---|
| `NOOR_CONFIG` | Use this config file instead of `~/.config/noor/noor.toml` |
| `RUST_LOG` | Log level filter, e.g. `noor_assistd=debug` |
