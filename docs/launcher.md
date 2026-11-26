# Apps and windows: launcher, taskbar, minimize

The basics every desktop needs. All three were missing in the first test
session (2026-11-23) and were added right after Milestone 2.

## App launcher (`lishkara-launcher`)

```
┌────────────────────────────────────────────────┐
│ 🔍 chr                                          │
│ ┌────────────────────────────────────────────┐ │
│ │ ◉ Chromium         Access the Internet     │ │  ← Enter starts it
│ └────────────────────────────────────────────┘ │
│   ◉ Google Chrome    Access the Internet       │
│   …                                            │
└────────────────────────────────────────────────┘
```

- Opens from **Show Apps** (⠿) on the [dock](dock.md), or a hotkey.
- **Type to search.** Matches the app name first, then generic names,
  keywords, descriptions and the program name. "browser" finds Chromium,
  and "chrm" finds it too (letters in order).
- **↑ ↓** move the selection, **Enter** or a click starts the app, **Esc**
  closes.
- **Your most-used apps come first**, both before you type and among equal
  matches. Counts are kept in `~/.local/state/lishkara/launcher.json`.
- Running it again while it's open closes it, so one hotkey toggles it.
- Apps come from the standard `.desktop` files through GIO. Hidden entries
  (`NoDisplay`, `OnlyShowIn` for other desktops) are respected.
- It's a separate process that exits after starting an app, so it uses no
  memory while closed.

## Taskbar (bar module `taskbar`)

Off by default since the [dock](dock.md) arrived; add `"taskbar"` (and
`"launcher"` for an Apps button) to `[shell] modules` to get them back. Your
open windows, after the workspace buttons:

| Action | Result |
|---|---|
| Click a window | Focus it (switches workspace if needed) |
| Click the focused window | **Minimize** it |
| Click a minimized (faded, italic) window | Bring it back to the current workspace and focus it |
| Middle-click | Close it |
| Right-click | Menu: Minimize / Restore, Close |

- Icons come from the app's `.desktop` file, matched by window class or
  `StartupWMClass`, with a fallback to an icon theme lookup. Cached.
- Titles are shortened to the part before " — " or " - "
  ("Notes.txt — Editor" → "Notes.txt"). The full title is in the tooltip.
- Order: by workspace, then left to right, with minimized windows last. The
  order is stable, so buttons don't jump around.
- Updates come from Hyprland events (`openwindow`, `closewindow`,
  `movewindow`, `activewindowv2`, `windowtitlev2`). Nothing polls, and the
  taskbar isn't rebuilt when nothing it shows has changed.

## Minimize

Hyprland has no minimize. Lishkara moves the window to a hidden special workspace,
**`special:minimized`**, and back. Any tool can use this, so minimize from the
taskbar, a hotkey or a script all behave the same.

Hotkeys, Hyprland **Lua** config (Hyprland 0.55+, like Omarchy's current one):

```lua
hl.bind("SUPER + SPACE", hl.dsp.exec_cmd("lishkara-launcher"))
hl.bind("SUPER + M", hl.dsp.window.move({ workspace = "special:minimized", follow = false }))
hl.bind("SUPER + SHIFT + M", hl.dsp.workspace.toggle_special("minimized"))  -- peek at minimized windows
```

Classic **hyprlang** config:

```
bind = SUPER, SPACE, exec, lishkara-launcher
bind = SUPER, M, movetoworkspacesilent, special:minimized
bind = SUPER SHIFT, M, togglespecialworkspace, minimized
```

Pick keys your desktop doesn't use already. Omarchy, for example, uses
Super+Space for its own launcher. In the [test session](trying-lishkara.md) they
are Alt+Space, Alt+M and Alt+Shift+M.

## Hyprland compatibility

With a Lua config, Hyprland 0.55+ treats `dispatch` arguments as Lua
(`hl.dsp.focus({ workspace = 2 })`), and the classic `dispatch workspace 2`
fails. That's how the first version of the workspace buttons broke. The bar
now sends each action in the Lua form first, falls back to the classic form,
and remembers which one works (`crates/lishkara-shell/src/hyprland.rs`). Both forms
were tested against Hyprland 0.56.2.

## Measured

| | |
|---|---|
| `lishkara-shell` with launcher button + taskbar (6 modules, 3 windows) | 64 MB RSS / **31 MB PSS** (was 59 / 23 with 4 modules) |
| `lishkara-launcher` while closed | 0 (not running) |
