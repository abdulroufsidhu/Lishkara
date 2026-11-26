# The dock

A floating row of app icons at the bottom of the screen, like GNOME's dash
and the Ubuntu Dock. It replaced the window buttons on the top bar
(2026-11-23); those are still there as an optional bar module
([launcher.md](launcher.md#taskbar-bar-module-taskbar)).

```
                 ╭──────────────────────────────────────╮
                 │  🌐   📁   ▣   📝  │  🎵  │   ⠿       │
                 │       ·   ▬▬▬       │  ·   │           │
                 ╰──────────────────────────────────────╯
                   pinned apps           running   Show Apps
                   (▬ = focused app, · = one dot per window, up to 3)
```

- **One icon per app**, not per window: pinned apps first, then other running
  apps (in the order they started, so icons don't jump around), then
  **Show Apps** (opens the [launcher](launcher.md)).
- **Dots** under an icon count its windows, up to three. The focused app is
  highlighted and its dots turn the accent color. If all of an app's windows
  are minimized, its icon is dimmed.
- A just-started app's icon pulses until its window appears (12 s at most).
- It's part of `lishkara-shell`: no extra process. Every monitor has one.

## Clicking

| Action | Result |
|---|---|
| Click an app that isn't running | Start it |
| Click a running app | Focus its most recently used window (switching workspace if needed) |
| Click the focused app, one window | **Minimize** it |
| Click the focused app, several windows | Go to its next window |
| Click an app whose windows are all minimized | Bring them all back |
| Middle-click | New window |
| Right-click | Menu: its windows, the app's own actions (e.g. *New Private Window*), *New Window*, *Pin to Dock* / *Unpin from Dock*, *Quit* (or *Close N Windows*) |

Minimize works the same as everywhere else in Lishkara: the window moves to the
hidden `special:minimized` workspace ([launcher.md](launcher.md#minimize)).

## Pinned apps

Pin and unpin from the right-click menu. The list is saved to
`~/.config/lishkara/dock.json`, which you can also edit by hand (restart the
shell afterwards):

```json
{
  "pinned": [
    "firefox.desktop",
    "org.gnome.Nautilus.desktop",
    "foot.desktop"
  ]
}
```

Entries are desktop file ids (see `ls /usr/share/applications
~/.local/share/applications`). On first run, Lishkara pins this machine's default
browser, file manager, a terminal and the default text editor.

## Settings

```toml
[dock]
enabled   = true
icon_size = 44      # pixels, 16–128
autohide  = false
```

- **`autohide = false`** (default): the dock is always visible and windows
  are kept clear of it, like the Ubuntu Dock in its default mode.
- **`autohide = true`**: windows use the full height. The dock slides away
  and comes back when the pointer touches the bottom edge of the screen
  below it. It stays visible while a menu is open.

## How it works

- Apps come from `.desktop` files via GIO. A window is matched to its app by
  window class: a desktop file with that name (also lowercased), else one
  whose `StartupWMClass` matches. Windows that match no app get their own
  icon, named after the class. Lookups are cached.
- Running windows come from Hyprland (`j/clients`), refreshed on window
  events (`openwindow`, `closewindow`, `movewindowv2`, `activewindowv2`,
  `windowtitlev2`). Nothing polls, and the dock is only rebuilt when
  something it shows has changed. Outside Hyprland, the dock shows pinned
  apps only.
- The click logic is a pure function with unit tests
  (`crates/lishkara-shell/src/dock.rs`, `on_click`).
- It's a layer-shell surface anchored to the bottom edge (namespace
  `lishkara-dock`), centered, as wide as its icons.

## Styling

In `~/.config/lishkara/style.css` (reloaded live):

| Selector | What |
|---|---|
| `window.lishkara-dock` | The (transparent) dock window |
| `.lishkara-dock .dock` | The panel: background, corners, shadow |
| `.dock-item`, `.dock-item.running`, `.focused`, `.minimized`, `.starting` | App icons and their states |
| `.dot`, `.dock-item.focused .dot` | Window dots |
| `.dock-separator` | Separators |
| `.show-apps` | The Show Apps button |

## Not done yet

- Drag icons to reorder pins, or drag an app from the launcher to pin it.
- Window previews on hover.
- "Intellihide": hide only when a window would overlap the dock.

## Testing notes

Checked in the nested [test session](trying-lishkara.md): pinned apps, the
running-app dots, the focused highlight, windows kept clear of the dock, the
click logic (unit tests) and the pins file. Mouse clicks and autohide weren't
exercised by script (Hyprland ignores scripted input, and no virtual-pointer
tool was installed), so try those by hand.

The nested session has one quirk: when its window is resized on the host,
Hyprland doesn't re-place layer surfaces, so the bar and dock keep their old
size and position until the shell restarts (Alt+Shift+B). Real monitors
aren't affected.
