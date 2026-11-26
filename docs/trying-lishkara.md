# Trying Lishkara

There are three ways to try Lishkara, from lightest to most complete.

| Way | What you get | Touches your desktop? |
|---|---|---|
| **Nested session** (recommended) | The Lishkara bar and dock, hotkeys and model service, inside a window | No: everything runs in its own window. Only the user install in `~/.local` is shared |
| Side by side | `lishkara-shell --position bottom` next to your current bar, plus `lishkaractl ocr` on a hotkey | Adds a second bar and the dock until you close it (`[dock] enabled = false` to skip the dock) |
| Full session | Log out and pick a Lishkara session at the login screen | Planned for Milestone 6 |

## COSMIC in a window

Lishkara now builds on COSMIC ([roadmap](roadmap.md)). To try its COSMIC tools
without logging out (needs `sudo pacman -S cosmic` once):

```sh
./scripts/dev-cosmic.sh        # a COSMIC desktop in a window; close it to stop
ss -xlp | grep cosmic-comp     # its socket, e.g. /run/user/1000/wayland-2
WAYLAND_DISPLAY=wayland-2 lishkara-clipboard watch &   # record copies made inside it
WAYLAND_DISPLAY=wayland-2 lishkara-clipboard           # open the history inside it
```

It runs on a private D-Bus bus with a do-nothing `systemctl`, so COSMIC can't
change your real session's environment, and it leaves your theme settings
alone; it does create `~/.config/cosmic/`. Whole desktop: about 590 MB.
Keyboard input can be scripted inside it with `wtype` (unlike nested
Hyprland), but the first key `wtype` sends to a newly focused window can
arrive as Escape. When your screen is asleep the window doesn't draw, and
screenshots and `wtype` hang.

## Nested session

```sh
./scripts/dev-session.sh            # build, update ~/.local install, launch
./scripts/dev-session.sh --no-build # launch what's already built
```

This opens a second Hyprland **inside a window** on your current desktop, with
its own config (`data/dev-session/hyprland.lua`), its own workspaces and its own
clipboard. Inside it, the Lishkara bar and [dock](dock.md) start automatically, along with a terminal
showing a cheat sheet (`data/dev-session/welcome.txt`).

**Keys inside the session use ALT**, because your real desktop keeps SUPER:

| Keys | Action |
|---|---|
| Alt+Shift+T | Copy text from screen (drag a box) |
| Alt+Shift+X | Explain part of the screen (drag a box) |
| Alt+Shift+A | Explain the selected (highlighted) text |
| Alt+Space | App launcher |
| Alt+M / Alt+Shift+M | Minimize window / peek at minimized windows |
| Alt+Return | Terminal (foot) |
| Alt+1…5 / Alt+Shift+1…5 | Switch workspace / move window |
| Alt+Q | Close window |
| Alt+Shift+B | Restart the bar and dock (after editing `lishkara.toml` or `dock.json`) |
| Alt+Shift+E | End the session (closing the window also works) |

Things to try inside:

```sh
lishkaractl explain --file "$LISHKARA_DEV_FIXTURE"  # streams an explanation
lishkara-assist --text "some text"           # the assistant popup
lishkaractl ocr --file "$LISHKARA_DEV_FIXTURE"   # sample dialog; prints the text
lishkaractl status                           # what the model service has loaded
lishkara-hwprobe                             # your hardware tier
$EDITOR ~/.config/lishkara/style.css         # restyle the bar; applies on save
```

Click **Assist** on the bar for the same actions. Watch its dot: grey = nothing loaded, amber =
loading, green = ready. After 5 minutes idle it goes grey again, and 10 minutes
later `lishkara-assistd` exits completely.

### What's shared with your real desktop

- The user install in `~/.local/bin`, `~/.config/lishkara` and the downloaded
  models. The script refreshes the install so D-Bus starts the build you're
  testing.
- `lishkara-assistd` runs once per login (on the session D-Bus), so the nested
  session and your real desktop share it. That's intentional: it's how the
  real OS works too.

Undo everything with `./scripts/uninstall-user.sh`.

### Known issues

- Hotkeys can't be tested with `wtype`: Hyprland ignores keyboard shortcuts
  from virtual keyboards, so only real key presses trigger them.
- When the session's window is resized, Hyprland doesn't re-place the bar and
  dock; press Alt+Shift+B. Real monitors aren't affected.
- A hidden session (another workspace, or the screen asleep) doesn't draw, so
  screenshots of it hang. A virtual monitor draws on its own: see
  [shell.md](shell.md#several-monitors).

- **Invisible mouse pointer:** fixed. The first version used the host's
  hardware cursor, which nested sessions can't show. The session config now
  sets `cursor.no_hardware_cursors`.
- The session is started with `start-hyprland` (Hyprland's watchdog launcher)
  when it's installed, which also avoids Hyprland's "started without
  start-hyprland" warning.

## Why not Docker?

Lishkara is a **desktop**, so it needs things containers deliberately hide: the
Wayland compositor, the user D-Bus session, systemd user services, UPower
(battery), the screen (`grim`) and the clipboard. Getting them into a container
means mounting the Wayland socket, the D-Bus socket and `/run/user/…` anyway,
so the container stops isolating anything while making debugging harder. A
nested compositor gives the same "doesn't touch my desktop" result with none of
that.

Containers do make sense for two other jobs, planned later:

- **CI builds** (build, test, clippy, fmt in a clean Arch image).
- **Testing the full OS**: once the installer exists (Milestone 6), the right
  tool is a **virtual machine** (QEMU/virt-manager) booting the Lishkara ISO, not a
  container.
