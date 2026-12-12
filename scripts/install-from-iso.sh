#!/bin/bash
# SPDX-License-Identifier: GPL-3.0-or-later
#
# Install Arch Linux with COSMIC and all of Lishkara on a computer, from the
# Arch install ISO, in one go: a few questions, then nothing to do but wait.
#
# Boot the Arch ISO (archlinux.org/download), connect to the internet
# (wired works by itself; Wi-Fi: iwctl), then:
#
#   bash <(curl -sL https://raw.githubusercontent.com/abdulroufsidhu/Lishkara/master/scripts/install-from-iso.sh)
#
# It ERASES the disk you choose. You get:
#   - Arch Linux, COSMIC, and Lishkara's patched COSMIC parts
#     (lishkara-cosmic-applets, -osd, -settings-daemon, -comp, -settings:
#     brightness that starts dark, the Sound effects switch, the battery
#     charge limit, three-finger workspace swipes, each display's colours)
#   - Only the graphics drivers and firmware this computer needs; Bluetooth,
#     battery, power profiles and the keyring
#   - Lishkara: clipboard history, copy text from the screen, the AI service
#     and agents; Lishkara Viewer in place of COSMIC's viewer; the text model
#     server; Lishkara Sound Tuning (safe sound for each output device);
#     Firefox set up for battery and memory, with uBlock Origin
#   - On the first login, lishkara-setup takes its suggestions (keyboard
#     layout, panel buttons, shortcuts, AI features and their models, picture
#     viewer, speaker sound, battery protection)
#
# Docs: docs/install.md
set -euo pipefail

REPO_URL="https://github.com/abdulroufsidhu/Lishkara/releases/download/repo"
# COSMIC parts Lishkara replaces with patched or own versions.
REPLACED="cosmic-viewer cosmic-applets cosmic-osd cosmic-settings-daemon cosmic-comp cosmic-settings"

say() { printf '\n\033[1m%s\033[0m\n' "$*"; }
die() { printf '\n\033[1;31m%s\033[0m\n' "$*" >&2; exit 1; }

# ask "Question" default → $REPLY
ask() {
    printf '%s [%s] ' "$1" "$2"
    read -r REPLY < /dev/tty || REPLY=""
    [ -n "$REPLY" ] || REPLY="$2"
}

# ---------------------------------------------------------------- checks
[ "$(id -u)" = 0 ] || die "Run this as root, from the Arch install ISO."
[ -d /run/archiso ] || die "This runs from the Arch install ISO only (it erases a disk)."
curl -s --max-time 15 -o /dev/null https://archlinux.org || die "No internet. Wired works by itself; for Wi-Fi run iwctl first."

if [ -d /sys/firmware/efi ]; then BOOT=uefi; else BOOT=bios; fi

say "Lishkara: Arch Linux + COSMIC + Lishkara"
echo "A few questions, then it installs by itself (about 3 GB to download)."
echo "Press Enter to take the suggestion in [brackets]."

# ---------------------------------------------------------------- questions
say "Which disk? Everything on it will be ERASED."
lsblk -dpno NAME,SIZE,MODEL -e 7,11 | grep -v "^/dev/zram"
first=$(lsblk -dpno NAME -e 7,11 | grep -v "^/dev/zram" | head -1)
ask "Disk" "$first"
DISK=$REPLY
[ -b "$DISK" ] && [ "$(lsblk -dno TYPE "$DISK")" = disk ] || die "$DISK isn't a disk."

ask "Your name for logging in (lowercase)" "lishkara"
USERNAME=$REPLY
[[ "$USERNAME" =~ ^[a-z_][a-z0-9_-]{0,31}$ ]] || die "Use lowercase letters, digits, - and _."

while :; do
    printf 'Password for %s (also for sudo): ' "$USERNAME"
    stty -echo < /dev/tty; read -r PASS1 < /dev/tty; stty echo < /dev/tty; echo
    printf 'Once more: '
    stty -echo < /dev/tty; read -r PASS2 < /dev/tty; stty echo < /dev/tty; echo
    [ -n "$PASS1" ] && [ "$PASS1" = "$PASS2" ] && break
    echo "They don't match (or it's empty). Again."
done

ask "Computer name" "lishkara"
HOSTNAME_=$REPLY
[[ "$HOSTNAME_" =~ ^[a-zA-Z0-9-]{1,63}$ ]] || die "Use letters, digits and -."

ask "Time zone (like Asia/Karachi, Europe/London)" "UTC"
TZONE=$REPLY
[ -f "/usr/share/zoneinfo/$TZONE" ] || die "Unknown time zone $TZONE (they're in /usr/share/zoneinfo)."

ask "Keyboard layout" "us"
KEYMAP=$REPLY

say "Ready: $DISK will be ERASED and Arch + COSMIC + Lishkara installed on it."
lsblk -pno NAME,SIZE,FSTYPE,LABEL "$DISK"
ask "Type ERASE to go on" "no"
[ "$REPLY" = ERASE ] || die "Stopped; nothing was changed."

# ---------------------------------------------------------------- disk
say "1/6  Partitioning $DISK ($BOOT)"
timedatectl set-ntp true || true
umount -R /mnt 2>/dev/null || true
swapoff -a || true
wipefs -af "$DISK"
case "$DISK" in *[0-9]) P="${DISK}p" ;; *) P="$DISK" ;; esac
if [ $BOOT = uefi ]; then
    # 1 GiB boot (EFI) partition, the rest for the system.
    printf 'label: gpt\n,1GiB,U\n,,L\n' | sfdisk -q "$DISK"
    partprobe "$DISK" 2>/dev/null || true; sleep 2
    mkfs.fat -F 32 -n BOOT "${P}1" >/dev/null
    mkfs.ext4 -q -F -L lishkara "${P}2"
    mount "${P}2" /mnt
    mount --mkdir -o umask=0077 "${P}1" /mnt/boot
else
    # A tiny BIOS boot partition for GRUB, the rest for the system.
    printf 'label: gpt\n,1MiB,21686148-6449-6E6F-744E-656564454649\n,,L\n' | sfdisk -q "$DISK"
    partprobe "$DISK" 2>/dev/null || true; sleep 2
    mkfs.ext4 -q -F -L lishkara "${P}2"
    mount "${P}2" /mnt
fi

# ---------------------------------------------------------------- packages
say "2/6  Adding Lishkara's package repository"
if ! grep -q '^\[lishkara\]' /etc/pacman.conf; then
    # Not signed yet: accepted from this repository only, over HTTPS.
    printf '\n[lishkara]\nSigLevel = Optional TrustAll\nServer = %s\n' "$REPO_URL" >> /etc/pacman.conf
fi
sed -i 's/^#ParallelDownloads.*/ParallelDownloads = 5/' /etc/pacman.conf
pacman -Sy --noconfirm archlinux-keyring >/dev/null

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

# Firmware: Arch's linux-firmware pulls in every vendor's, NVIDIA's included.
# Graphics firmware only for the graphics this computer has; the rest (Wi-Fi,
# Bluetooth, sound, USB devices) all, since adapters get plugged in later.
firmware() {
    local d fw="linux-firmware-intel linux-firmware-realtek linux-firmware-atheros \
linux-firmware-mediatek linux-firmware-broadcom linux-firmware-cirrus linux-firmware-ti \
linux-firmware-other"
    for d in /sys/bus/pci/devices/*; do
        case "$(cat "$d/class")" in 0x03*) ;; *) continue ;; esac
        case "$(cat "$d/vendor")" in
            0x1002) fw="$fw linux-firmware-amdgpu linux-firmware-radeon" ;;
            0x10de) fw="$fw linux-firmware-nvidia" ;;
        esac
    done
    grep -q AuthenticAMD /proc/cpuinfo && fw="$fw linux-firmware-amd"
    echo "$fw" | tr ' ' '\n' | sort -u | tr '\n' ' '
}

# Bluetooth: BlueZ (the Bluetooth service) where the computer has Bluetooth.
# COSMIC's Bluetooth menu shows nothing without it.
bluetooth() {
    ls /sys/class/bluetooth/hci* >/dev/null 2>&1 && echo "bluez bluez-utils"
    return 0
}
BLUETOOTH=$(bluetooth)

say "3/6  Installing Arch, COSMIC and Lishkara (the long part)"
cosmic=$(pacman -Sgq cosmic | grep -vxF -f <(tr ' ' '\n' <<< "$REPLACED"))
ucode=""
grep -q GenuineIntel /proc/cpuinfo && ucode=intel-ucode
grep -q AuthenticAMD /proc/cpuinfo && ucode=amd-ucode
bootpkgs=""
[ $BOOT = bios ] && bootpkgs=grub
# shellcheck disable=SC2086
pacstrap -K -P /mnt \
    base linux $(firmware) $ucode $bootpkgs sudo nano networkmanager zram-generator \
    pipewire pipewire-pulse wireplumber upower power-profiles-daemon $BLUETOOTH \
    dconf gnome-keyring \
    $cosmic mesa $(gpu_drivers) \
    lishkara lishkara-viewer lishkara-llama \
    lishkara-cosmic-applets lishkara-cosmic-osd lishkara-cosmic-settings-daemon lishkara-cosmic-comp lishkara-cosmic-settings \
    firefox firefox-ublock-origin \
    wl-clipboard libnotify xdg-utils

genfstab -U /mnt >> /mnt/etc/fstab

# ---------------------------------------------------------------- system
say "4/6  Setting up the system"
ln -sf "/usr/share/zoneinfo/$TZONE" /mnt/etc/localtime
sed -i 's/^#en_US.UTF-8 UTF-8/en_US.UTF-8 UTF-8/' /mnt/etc/locale.gen
echo "LANG=en_US.UTF-8" > /mnt/etc/locale.conf
echo "KEYMAP=$KEYMAP" > /mnt/etc/vconsole.conf
echo "$HOSTNAME_" > /mnt/etc/hostname
printf '127.0.0.1 localhost\n::1 localhost\n127.0.1.1 %s\n' "$HOSTNAME_" > /mnt/etc/hosts
printf '[zram0]\nzram-size = ram / 2\n' > /mnt/etc/systemd/zram-generator.conf
echo "%wheel ALL=(ALL:ALL) ALL" > /mnt/etc/sudoers.d/wheel
chmod 440 /mnt/etc/sudoers.d/wheel

arch-chroot /mnt /bin/bash -e <<EOF
hwclock --systohc
locale-gen >/dev/null
useradd -m -G wheel -s /bin/bash "$USERNAME"
systemctl enable NetworkManager.service cosmic-greeter.service power-profiles-daemon.service ${BLUETOOTH:+bluetooth.service} >/dev/null 2>&1
EOF
printf '%s:%s\n' "$USERNAME" "$PASS1" | arch-chroot /mnt chpasswd
unset PASS1 PASS2

# ---------------------------------------------------------------- boot
say "5/6  Installing the boot loader"
ROOT_UUID=$(blkid -s UUID -o value "${P}2")
if [ $BOOT = uefi ]; then
    arch-chroot /mnt bootctl install >/dev/null
    printf 'default lishkara.conf\ntimeout 3\n' > /mnt/boot/loader/loader.conf
    {
        echo "title   Lishkara (Arch Linux)"
        echo "linux   /vmlinuz-linux"
        [ -n "$ucode" ] && echo "initrd  /$ucode.img"
        echo "initrd  /initramfs-linux.img"
        echo "options root=UUID=$ROOT_UUID rw quiet"
    } > /mnt/boot/loader/entries/lishkara.conf
else
    arch-chroot /mnt grub-install --target=i386-pc "$DISK" >/dev/null
    arch-chroot /mnt grub-mkconfig -o /boot/grub/grub.cfg >/dev/null
fi

# ---------------------------------------------------------------- first login
say "6/6  Preparing the first login"
home="/mnt/home/$USERNAME"
mkdir -p "$home/.config/autostart"
cat > "$home/.config/autostart/lishkara-first-login.desktop" <<'EOF'
[Desktop Entry]
Type=Application
Name=Lishkara setup
Comment=Sets Lishkara up once, with its suggestions (lishkara-setup --first-login)
Exec=lishkara-setup --first-login
NoDisplay=true
X-GNOME-Autostart-Phase=Application
EOF
arch-chroot /mnt chown -R "$USERNAME:$USERNAME" "/home/$USERNAME/.config"

say "Done."
echo "Lishkara is installed on $DISK. Remove the install ISO, then reboot:"
echo "    umount -R /mnt && reboot"
echo "Log in as $USERNAME. The first login finishes setting up by itself (models"
echo "download in the background); its log: ~/.local/state/lishkara/first-login.log"
