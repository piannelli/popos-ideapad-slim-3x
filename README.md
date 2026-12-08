# Pop!_OS on the Lenovo IdeaPad Slim 3x (15Q8X10, 83N3)

Everything needed to run Pop!_OS 26.04 (ARM64, COSMIC) on the Snapdragon X
based **Lenovo IdeaPad Slim 3 15Q8X10**, machine type **83N3**: a device
tree, a handful of small services that work around this laptop's quirks,
and scripts that build an installer image and finish the install.

It was developed and tested on **one unit**:

| | |
|---|---|
| SoC / RAM | Snapdragon X X1-26-100 (Purwa, `x1p42100`), 16 GB |
| Wi-Fi / Bluetooth | FastConnect 6900 (WCN6855) |
| Panel | 15.3" 1920x1200, no touch (LEN9193) |
| Touchpad | Synaptics, I2C HID |
| Fingerprint | Elan 04f3:0c98 |
| Ports used | one USB-C (left side), HDMI, USB-A, headset jack |
| BIOS | RVCN35WW (developed on RVCN26WW) |
| OS | Pop!_OS 26.04 ARM64, kernel 7.2.15 |

Other units of the same model exist with a FastConnect 7800 (WCN7850) Wi-Fi
card or a touch panel. Those are **untested** here; see
[docs/INSTALL.md](docs/INSTALL.md#other-hardware-variants).

## What works

| Function | State | Notes |
|---|---|---|
| Display, GPU acceleration | works | Adreno X1-45, COSMIC on Wayland |
| Keyboard, touchpad | works | |
| Wi-Fi, Bluetooth | works | needs firmware from this laptop's Windows install |
| Speakers, headphones, headset mic | works | |
| Internal microphones | works | fixed in this device tree |
| Camera | works | |
| Battery, charging, percentage | works | charges over USB-C, 36-54 W seen |
| CPU frequency scaling | works | |
| Fan | works | `lenovo-fanctl` sets the fan speed from the chip temperature ([notes](docs/NOTES.md#fan)) |
| Charge limit | works | 75-80 %, off by default; switch in the COSMIC battery panel or with `battery-limit on/off` ([notes](docs/NOTES.md#charge-limit)) |
| Performance modes | works | battery saving / standard / performance follow the Pop!_OS power profile ([notes](docs/NOTES.md#performance-modes)) |
| NVMe, USB-A, USB-C data | works | |
| USB-C DisplayPort | works | both plug orientations; fixed in this device tree |
| USB-C charging through a monitor | works | |
| HDMI video | works | |
| Fingerprint reader | works | including COSMIC login; fixed in this device tree |
| Suspend / resume | works | drains about 0.19 W asleep (0.36 % per hour, about 11 days from full) ([notes](docs/NOTES.md#sleep)) |
| Restart | works | needs `efi=noruntime` |
| Memory speed | worked around | Linux leaves RAM latency at ~225 ns; a small module brings it to ~159 ns ([notes](docs/NOTES.md#memory-speed)) |
| Hardware clock | partly | read-only counter; offset kept in a file |
| Kernel updates | works | tested with one same-version kernel rebuild |
| HDMI / USB-C audio | untested | playback devices appear; never heard on a screen with speakers |
| **Power off** | **broken** | the laptop starts again about a second later |
| Disk encryption prompt | works | graphical unlock screen |
| Settings app, panel applet | works | fan mode, charge limit, temperature/fan/CPU/battery readings in the panel, sleep history, health checks ([notes](docs/NOTES.md#settings-app)) |
| BIOS updates | works without Windows | through a UEFI Shell, see [docs/BIOS-UPDATE.md](docs/BIOS-UPDATE.md); done once |

Known problems and their workarounds are in
[docs/TROUBLESHOOTING.md](docs/TROUBLESHOOTING.md). What was learned about
the hardware, and the evidence for each device tree change, is in
[docs/NOTES.md](docs/NOTES.md).

## What you need

- The laptop **with Windows still on it**. The firmware for Wi-Fi, sound,
  battery reporting and the GPU is signed for this model and has to be
  copied out of your own Windows install first. It is not in this
  repository and cannot be downloaded. See [docs/FIRMWARE.md](docs/FIRMWARE.md).
- A second computer running Linux (any architecture) with root access, to
  build the installer image.
- A USB stick of 8 GB or more, and the stock Pop!_OS 26.04 ARM64 ISO.

## Quick start

    # on Windows, on the laptop: export firmware to a USB stick
    powershell -ExecutionPolicy Bypass -File windows\Export-Firmware.ps1 -Destination E:\slim3x-firmware

    # on the Linux computer
    git clone https://github.com/piannelli/popos-ideapad-slim-3x.git
    cd popos-ideapad-slim-3x
    tools/fetch-upstream.sh
    sudo tools/build-iso.sh pop-os_26.04_arm64.iso /path/to/slim3x-firmware slim3x.iso
    sudo dd if=slim3x.iso of=/dev/sdX bs=4M status=progress oflag=sync

    # on the laptop: boot the stick, install, then before rebooting
    sudo /usr/local/share/lenovo-slim3x/finish-install.sh /dev/mapper/data-root

    # after the first boot from disk
    sudo /usr/local/share/lenovo-slim3x/post-install.sh

The full walk-through, with the BIOS settings and what to expect at each
step, is in [docs/INSTALL.md](docs/INSTALL.md).

## How well tested is this?

Be aware of what has and has not been run:

- The device tree in `prebuilt/` and every file under `rootfs/` are exactly
  what runs on the test laptop.
- `tools/stage-rootfs.sh` and `tools/install-firmware.sh` were checked to
  reproduce that laptop's files byte for byte.
- `tools/build-iso.sh` and `install/finish-install.sh` are cleaned-up
  versions of the commands that built the image and finished the install on
  the test laptop. In this form they have **not been run end to end**. Read
  them before you run them, and keep your firmware export and a Windows
  recovery stick until Linux boots.

Issues and pull requests are welcome, especially from other hardware
variants.

## Layout

| Path | Contents |
|---|---|
| `dts/` | Device tree sources |
| `prebuilt/slim3x.dtb` | The built device tree (FastConnect 6900 variant) |
| `rootfs/` | Scripts and systemd units installed on the laptop |
| `apps/slim3x-control/` | Settings app and panel applet (COSMIC) |
| `patches/` | Change applied to the DebianOnDragon audio profile |
| `windows/Export-Firmware.ps1` | Copies the firmware out of Windows |
| `tools/` | Build the device tree and the installer image, install firmware |
| `install/` | Finish the install; first-boot setup |
| `uefi/` | UEFI Shell scripts for the BIOS update |
| `docs/` | Install guide, firmware, BIOS update, hardware notes, troubleshooting |

## Credits

This builds on two community projects for the same laptop:

- [DebianOnDragon](https://github.com/DevMokay/DebianOnDragon): the base
  device tree (`dts/x1p42100-lenovo-ideapad-slim3-15q8x10.dtsi`), the fan
  helper and the audio profile. The fan helper and audio profile are
  downloaded from that project at install time, not copied here, because
  it publishes no licence.
- [Ideapad-Slim-3x-Linux-Enablement](https://github.com/alistkujo/Ideapad-Slim-3x-Linux-Enablement):
  hardware notes and firmware references.

And on the upstream Linux work for Snapdragon X laptops.

## Licence

BSD-3-Clause, see [LICENSE](LICENSE), except:
- the kernel modules in `rootfs/usr/src/slim3x-ddrvote-1.0/` and
  `rootfs/usr/src/slim3x-sleep-1.0/`, which are GPL-2.0 like the kernel
  (the LPASS codec drivers there are Linux 7.2 sources with upstream
  fixes applied);
- the patches in `rootfs/usr/local/share/lenovo-slim3x/system76-power/`,
  changes to system76-power, which are GPL-3.0-only like system76-power;
- the settings app and panel applet in `apps/slim3x-control/`,
  GPL-3.0-only (it uses libcosmic, MPL-2.0).
The built device tree includes Linux kernel device tree sources, which are
dual-licensed GPL-2.0 / BSD-3-Clause. No Qualcomm or Lenovo firmware is
distributed here.

Not affiliated with Lenovo, Qualcomm or System76.
