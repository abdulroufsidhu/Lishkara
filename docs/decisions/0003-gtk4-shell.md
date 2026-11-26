# 0003: Own GTK4 + layer-shell shell on an existing compositor

- **Status:** Accepted
- **Date:** 2026-11-22

## Context

The user likes GNOME's look, but GNOME (~0.9–1.3 GB idle) and KDE Plasma
(~0.6–0.9 GB) are too heavy for the targets. Writing a compositor would take
years.

## Decision

Build our own **shell** (bar, later launcher, notifications and OSDs) with
**GTK4 + libadwaita + gtk4-layer-shell**, running on an existing Wayland
compositor: Hyprland during development. GNOME's own apps (Files, Text Editor,
Loupe) run fine without GNOME Shell.

## Alternatives considered

- **LXQt / XFCE:** light and mature, but complete desktops of their own that are
  hard to extend with a custom shell, and they don't look like GNOME.
- **Qt Quick / Quickshell:** a good stack, but would add Qt to the base. The
  "one toolkit in the base" rule says GTK4.
- **COSMIC:** modern, but its own toolkit (iced).

## Consequences

- GNOME's look and GTK CSS theming, with GTK's `transition` and `@keyframes` for
  effects. This matches the "CSS files for effects and animations" goal.
- The final compositor for the Lishkara session is still open (Hyprland / niri /
  labwc), so the shell must not depend on Hyprland-only features beyond
  optional modules (e.g. the workspaces module uses Hyprland IPC).
