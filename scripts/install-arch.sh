#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-or-later
#
# Install Lishkara on Arch Linux: the COSMIC desktop if it's missing,
# Lishkara's package repository, Lishkara and Lishkara Viewer, then a few
# questions (lishkara-setup). Prebuilt packages: nothing is compiled here.
#
# Read it first, then run it as yourself (it asks for your password with
# sudo when it changes the system):
#   curl -O https://raw.githubusercontent.com/abdulroufsidhu/Lishkara/master/scripts/install-arch.sh
#   less install-arch.sh
#   sh install-arch.sh
#
# Docs: docs/install.md
set -eu

REPO_NAME=lishkara
REPO_URL="https://github.com/abdulroufsidhu/Lishkara/releases/download/repo"

ask() {
    hint="[Y/n]"; [ "$2" = n ] && hint="[y/N]"
    printf '%s %s ' "$1" "$hint"
    answer=""
    if [ -r /dev/tty ]; then read -r answer < /dev/tty || answer=""; fi
    [ -n "$answer" ] || answer="$2"
    case "$answer" in [Yy]*) return 0 ;; *) return 1 ;; esac
}

[ -f /etc/arch-release ] || { echo "This script is for Arch Linux." >&2; exit 1; }
[ "$(id -u)" != 0 ] || { echo "Run it as yourself, not as root: it uses sudo when needed." >&2; exit 1; }
[ "$(uname -m)" = x86_64 ] || { echo "Lishkara's packages are for x86_64 computers." >&2; exit 1; }

echo "Lishkara for Arch Linux. Press Enter to take the suggestion in capitals."
echo

# 1. The COSMIC desktop.
if ! pacman -Q cosmic-session >/dev/null 2>&1; then
    echo "Lishkara is made for the COSMIC desktop, which isn't installed."
    if ask "Install COSMIC? (about 250 MB to download, more on a bare system)" y; then
        # COSMIC, with Lishkara's patched parts and viewer in place of the stock ones
        # (they come from Lishkara's repository, added below).
        NEW_COSMIC=1
        if ! systemctl is-enabled display-manager.service >/dev/null 2>&1; then
            if ask "Start COSMIC's login screen when the computer starts?" y; then
                ENABLE_GREETER=1
            fi
        fi
        echo "After this, log out and choose COSMIC on the login screen."
    fi
    echo
fi

# 2. Lishkara's package repository.
if ! grep -q "^\[$REPO_NAME\]" /etc/pacman.conf; then
    echo "Adding Lishkara's package repository to /etc/pacman.conf."
    # Packages come over HTTPS from Lishkara's GitHub releases. They aren't
    # signed yet, so pacman is told to accept them from this repository only.
    printf '\n[%s]\nSigLevel = Optional TrustAll\nServer = %s\n' "$REPO_NAME" "$REPO_URL" \
        | sudo tee -a /etc/pacman.conf >/dev/null
fi

# The graphics driver for each display adapter in this computer. COSMIC needs
# a Vulkan driver; left to itself pacman would pick the first one it finds
# (NVIDIA's), so the right one is named here.
gpu_drivers() {
    local d drivers=""
    for d in /sys/bus/pci/devices/*; do
        case "$(cat "$d/class")" in 0x03*) ;; *) continue ;; esac
        case "$(cat "$d/vendor")" in
            0x8086) drivers="$drivers vulkan-intel intel-media-driver" ;;
            0x1002) drivers="$drivers vulkan-radeon" ;;
            0x10de) drivers="$drivers vulkan-nouveau" ;;
        esac
    done
    # Virtual machines and anything else: Mesa's software driver.
    [ -n "$drivers" ] || drivers=vulkan-swrast
    echo "$drivers" | tr ' ' '\n' | sort -u | tr '\n' ' '
}

# 3. Lishkara and Lishkara Viewer (and COSMIC, if it's new).
if [ "${NEW_COSMIC:-0}" = 1 ]; then
    sudo pacman -Sy
    cosmic=$(pacman -Sgq cosmic | grep -vxE 'cosmic-(viewer|applets|osd|settings-daemon)')
    # shellcheck disable=SC2086
    sudo pacman -S --needed $cosmic mesa $(gpu_drivers) lishkara-cosmic-applets lishkara-cosmic-osd lishkara-cosmic-settings-daemon \
        lishkara lishkara-viewer dconf
else
    if pacman -Q cosmic-viewer >/dev/null 2>&1; then
        echo "Lishkara Viewer takes the place of COSMIC's viewer: answer y when pacman asks to remove cosmic-viewer."
    fi
    sudo pacman -Sy --needed lishkara lishkara-viewer
fi
if [ "${ENABLE_GREETER:-0}" = 1 ]; then
    sudo systemctl enable cosmic-greeter.service
fi

# Bluetooth: COSMIC's Bluetooth menu needs BlueZ, the Bluetooth service.
if ls /sys/class/bluetooth/hci* >/dev/null 2>&1 && ! pacman -Q bluez >/dev/null 2>&1; then
    sudo pacman -S --needed bluez bluez-utils
    sudo systemctl enable --now bluetooth.service
fi

# Sound: lishkara-setup turns on Lishkara Sound Tuning, which needs EasyEffects.
if ! pacman -Q easyeffects lsp-plugins-lv2 calf >/dev/null 2>&1; then
    echo
    if ask "Better, safe sound for the speakers and headphones? (EasyEffects, about 15 MB)" y; then
        sudo pacman -S --needed easyeffects lsp-plugins-lv2 calf
    fi
fi

# A web browser: Firefox, set up by the lishkara package for battery and
# memory (/etc/firefox/policies/policies.json), with uBlock Origin, since
# ads and trackers are most of the work a web page makes the computer do.
if ! pacman -Q firefox >/dev/null 2>&1; then
    echo
    if ask "Install Firefox, set up for battery life and low memory, with uBlock Origin?" y; then
        sudo pacman -S --needed firefox firefox-ublock-origin
    fi
fi

# 4. The questions: features, models, panel buttons, default viewer, sound.
echo
lishkara-setup

# Explain needs the text model server.
conf="${XDG_CONFIG_HOME:-$HOME/.config}/lishkara/lishkara.toml"
if grep -q '^explain *= *true' "$conf" 2>/dev/null && ! pacman -Q lishkara-llama >/dev/null 2>&1; then
    echo
    echo "Explain, summarize and translate need the text model server (lishkara-llama)."
    sudo pacman -S --needed lishkara-llama
fi

echo
echo "Lishkara is installed. Updates come with the rest of the system (sudo pacman -Syu)."
