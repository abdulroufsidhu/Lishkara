# Memory and swap

**Status:** design; implemented in the installer and Settings milestones.

Lishkara has two separate swap controls, because they solve different problems.

| Control | Range | What it is | Use it for |
|---|---|---|---|
| **zram** | 0–300% of RAM (warning above 200%) | Compressed swap **in RAM**, used first | Making RAM go further, about 1.5–2× effective |
| **Swap file** | 0 GB up to free disk space | Swap on the SSD, used after zram | Huge workloads (e.g. an 80 GB swap for Unity builds), hibernation |

## Why zram is capped at 300%, not 1000%

zram stores swapped pages **compressed in RAM**. Typical compression is 2–4×,
so a 1000% device on 16 GB (160 GB) would run out of real RAM at roughly 40–50 GB
of swapped data. The system would freeze long before the device is full.
For "more than RAM can hold", the swap file is the right tool.

## Setting it at install time

The installer shows both controls as sliders, prefilled from the hardware
tier (zram: 100% on ≤ 2 GB, 75% on `lite`, 50% on `full`). The swap file defaults
to 0, or to RAM size if the user enables hibernation.

## Changing it after install (live, no reboot)

The Settings app asks for the user's password through **polkit**, then a small
privileged helper:

**zram:**
1. Writes `/etc/systemd/zram-generator.conf` (`zram-size = ram * <percent/100>`).
2. If the data currently in zram fits in free RAM: `swapoff /dev/zram0`, then
   `systemctl restart systemd-zram-setup@zram0.service`. It applies immediately.
3. Otherwise it applies at the next reboot, and Settings says so. Forcing
   `swapoff` without enough free RAM would freeze the machine.

**Swap file** (btrfs needs a no-copy-on-write file):
1. Creates the new file:
   `btrfs filesystem mkswapfile --size <N>g /swap/swapfile.new`.
2. `swapon` the new file, then `swapoff` the old one, then rename them.
3. Updates `/etc/fstab`. Shrinking works the same way, in reverse order.

## Low-memory mode (RAM ≤ 2 GB)

Turned on automatically:
- zram at 100% of RAM with zstd compression.
- **systemd-oomd** enabled, so a runaway process is killed before the system
  freezes.
- No animations or blur.
- Firefox unloads background tabs when memory runs low (always on).
