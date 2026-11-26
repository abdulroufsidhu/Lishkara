-- SPDX-License-Identifier: GPL-3.0-or-later
-- Hyprland config for the nested Lishkara test session (scripts/dev-session.sh).
-- It runs inside a window on your normal desktop. ALT is the modifier key,
-- because the outer desktop already uses SUPER.

local mod = "ALT"

hl.monitor({ output = "", mode = "preferred", position = "auto", scale = "1" })

hl.config({
    general = {
        gaps_in = 4,
        gaps_out = 8,
        border_size = 2,
        col = {
            active_border = "rgba(3584e4ff)",
            inactive_border = "rgba(5e5c6455)",
        },
        layout = "dwindle",
    },
    decoration = {
        rounding = 10,
        shadow = { enabled = false },
        blur = { enabled = false },
    },
    misc = {
        force_default_wallpaper = 0,
        disable_hyprland_logo = true,
        background_color = 0x24242a,
    },
    input = {
        kb_layout = "us",
        follow_mouse = 1,
    },
    -- Nested sessions can't use the host's hardware cursor plane: without
    -- this the pointer is invisible inside the window.
    cursor = {
        no_hardware_cursors = true,
    },
})

-- Lishkara
hl.bind(mod .. " + SHIFT + T", hl.dsp.exec_cmd("lishkaractl ocr"))
hl.bind(mod .. " + SHIFT + X", hl.dsp.exec_cmd("lishkara-assist --region"))
hl.bind(mod .. " + SHIFT + A", hl.dsp.exec_cmd("lishkara-assist --selection"))
hl.bind(mod .. " + SHIFT + B", hl.dsp.exec_cmd("pkill -x lishkara-shell; lishkara-shell"))

-- Apps and windows
hl.bind(mod .. " + SPACE", hl.dsp.exec_cmd("lishkara-launcher"))
-- Hyprland has no minimize: Lishkara parks windows on a hidden special workspace.
hl.bind(mod .. " + M", hl.dsp.window.move({ workspace = "special:minimized", follow = false }))
hl.bind(mod .. " + SHIFT + M", hl.dsp.workspace.toggle_special("minimized"))

-- Basics
hl.bind(mod .. " + Return", hl.dsp.exec_cmd("foot"))
hl.bind(mod .. " + Q", hl.dsp.window.close())
hl.bind(mod .. " + SHIFT + E", hl.dsp.exec_cmd("hyprctl dispatch 'hl.dsp.exit()'"))
for i = 1, 5 do
    hl.bind(mod .. " + " .. i, hl.dsp.focus({ workspace = i }))
    hl.bind(mod .. " + SHIFT + " .. i, hl.dsp.window.move({ workspace = i }))
end
hl.bind(mod .. " + mouse:272", hl.dsp.window.drag(), { mouse = true })

hl.on("hyprland.start", function()
    hl.exec_cmd("lishkara-shell")
    hl.exec_cmd("foot --title 'Welcome to Lishkara' sh -c 'cat \"$LISHKARA_DEV_WELCOME\"; exec \"${SHELL:-sh}\"'")
end)
