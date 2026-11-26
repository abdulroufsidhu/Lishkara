# lishkara-shell: the desktop shell

The shell is everything you see around your windows: the bar, the
[dock](dock.md), the [launcher](launcher.md), and later notifications and
on-screen displays. It's a GTK4 + libadwaita app
that uses **gtk4-layer-shell** to place itself on the Wayland desktop. It's
not a compositor; window management stays with the compositor (Hyprland
today, see [ADR 0003](decisions/0003-gtk4-shell.md)).

## Milestone 1: the bar

```
┌──────────────────────────────────────────────────────────────────────────┐
│ [1] [2] 3  4                  Sun 23 Nov  14:05                ◉ OCR  ▮ 82% │
└──────────────────────────────────────────────────────────────────────────┘
  1 2 3                         Mon 23 Nov  01:50     ● Assist  ᯤ  🔈  ⚡ 75%
  workspaces                    clock                 intelligence, network, volume, battery
```

Running apps are on the [dock](dock.md) at the bottom of the screen, which
`lishkara-shell` shows too (`[dock] enabled`). Two more bar modules are
available but off by default, since the dock covers them: `launcher` and
`taskbar`.

```
```

| Module | Source of truth | Updates |
|---|---|---|
| `launcher` (optional) | — | Apps button; opens `lishkara-launcher` ([launcher](launcher.md)) |
| `taskbar` (optional) | Hyprland IPC: `j/clients` + window events | On events, rebuilt only when something shown changed. Click = focus / minimize / restore, middle-click = close, right-click = menu ([launcher](launcher.md#taskbar-bar-module-taskbar)) |
| `workspaces` | Hyprland IPC: `j/workspaces`, `j/monitors`, event socket 2 | On events (bursts coalesced), no polling. Each bar shows its own monitor's workspaces. Click = switch workspace. Hidden outside Hyprland |
| `network` | NetworkManager (system D-Bus): primary connection, state, connectivity, access point strength | On `PropertiesChanged` signals. Icon only: Wi-Fi strength, wired, VPN, connecting, offline, "no internet" variants. Tooltip: name, strength, "No internet access". Click = network settings (GNOME Settings, `nm-connection-editor`, or `nmtui` in a terminal, whichever is installed). Hidden until NetworkManager answers |
| `volume` | PipeWire: `wpctl get-volume @DEFAULT_AUDIO_SINK@` | On `pactl subscribe` events (one listener for all bars; restarted if the audio server restarts). Scroll = ±5% (never above 100%), middle-click = mute, click = slider + mute button. Hidden without PipeWire |
| `clock` | System time, `[shell] clock_format` (strftime) | One timer per minute, aligned to the minute boundary (per second only if the format shows seconds) |
| `battery` | UPower `DisplayDevice` (system D-Bus) | On `PropertiesChanged` signals. `.charging` and `.low` (≤ 15%) CSS classes. Hidden without a battery |
| `intelligence` | `assistd`'s `EngineStateChanged` signal plus `NameOwnerChanged` | On signals. Shown as **Assist** with a status dot for all models together: grey = nothing loaded, pulsing amber = loading, green = ready, red = error (error wins, then loading, then ready). The tooltip lists each model. Click = menu: *Copy text from screen*, *Explain part of the screen*, *Explain selected text*, *Explain clipboard*. Hidden if OCR and Explain are both off |

The intelligence module **never starts `assistd` by itself**. Subscribing to
signals doesn't trigger D-Bus activation, and the initial status is only
queried if `assistd` is already running.

Measured memory: 59 MB RSS, but only **23 MB PSS**, since most of it is GTK
libraries shared with other apps (see [benchmarks](benchmarks.md#memory-of-lishkaras-own-processes)).

### CSS classes

| Selector | Element |
|---|---|
| `window.lishkara-bar` | The bar window |
| `.section` | Left, center and right groups |
| `.module` | Every module |
| `.workspace`, `.workspace.active`, `.workspace.occupied` | Workspace buttons |
| `.clock` | Clock label |
| `.launcher` | Apps button |
| `.task`, `.task.active`, `.task.minimized` | Taskbar window buttons |
| `.battery`, `.battery.charging`, `.battery.low` | Battery label |
| `.volume > button`, `button.network`, `button.network.offline` | Volume and network buttons |
| `.intelligence > button`, `.status-dot.loading` / `.ready` / `.error` | Assist menu button and its dot |
| `popover.lishkara-menu` | The Assist menu and the right-click menus |
| `.lishkara-dock …` | The dock, see [dock.md](dock.md#styling) |

Use `GTK_DEBUG=interactive lishkara-shell` to inspect and live-edit CSS.

Each module can be turned off in `[shell]` (see [configuration.md](configuration.md)),
and disabled modules aren't even created.

## Theming

The shell is styled with **plain GTK CSS**, the same CSS dialect GTK apps use.
Loading order (later wins):

1. Built-in default stylesheet (`data/css/lishkara.css`, compiled into the binary).
2. `~/.config/lishkara/style.css`, your overrides. Changes are picked up live
   (file monitor), with no restart needed.

Light and dark mode follow the system-wide **freedesktop `color-scheme`**
setting through libadwaita, so the shell, GTK apps, Qt apps and websites all
switch together. Colors use libadwaita's named colors (`@window_bg_color`,
`@accent_color`, …), so a theme change recolors everything.

### Effects and animations

GTK CSS supports `transition` and `@keyframes` animations, which is how Lishkara does
effects. Turning effects off is just CSS:

```css
/* ~/.config/lishkara/style.css — example: slower, softer workspace highlight */
.workspace.active {
  transition: background-color 250ms ease-out;
}
```

`[shell] animations = false` (or the minimum hardware tier) loads an extra
stylesheet that sets every transition and animation duration to `0`.

## Several monitors

Every monitor gets its own bar and dock, and they follow monitors as they're
plugged in and out (no restart). Each bar's workspace buttons show that
monitor's workspaces. A new monitor's bar appears a moment after the monitor:
GTK learns the monitor's name ("HDMI-A-1") slightly later, and the bar waits
for it so the workspace buttons are right from the start.

Measured: two monitors (two bars, two docks) 66 MB RSS / **28 MB PSS**.

To try it without a second screen, add a virtual one to the
[test session](trying-lishkara.md):

```sh
hyprctl -i 1 output create headless LISHKARA-TEST     # plug in
WAYLAND_DISPLAY=wayland-2 grim -o LISHKARA-TEST shot.png
hyprctl -i 1 output remove LISHKARA-TEST               # unplug
```

## Running alongside an existing desktop

During development the bar runs **next to** your current bar, so you
don't lose anything. See [development.md](development.md#running-the-shell-safely).

```sh
lishkara-shell                      # bar at the top
lishkara-shell --position bottom    # bar at the bottom (avoids overlapping another top bar)
```

The dock reserves space at the bottom of the screen. Next to another desktop's
dock or bottom bar, set `[dock] autohide = true` or `enabled = false`.

## Later milestones

- Notification center, OSDs for volume and brightness, system tray.
- Settings app (GTK4 + libadwaita) that edits the same TOML config.
- Wallpaper service with light and dark variants and a crossfade.
