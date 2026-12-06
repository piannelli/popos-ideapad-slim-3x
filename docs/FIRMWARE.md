# Firmware

Several parts of this laptop only work with firmware files that Lenovo
ships inside the Windows drivers. They are signed for this model, they are
not in linux-firmware, and this project does not distribute them. You copy
them from **your own** Windows install.

| File on Windows | Needed for | Installed on Linux as |
|---|---|---|
| `qcadsp8380.mbn`, `adsp_dtbs.elf`, `adspr.jsn`, `adspua.jsn`, `battmgr.jsn` | sound, battery and charger reporting, USB-C | `/usr/lib/firmware/qcom/x1p42100/LENOVO/83N3/` |
| `qccdsp8380.mbn`, `cdsp_dtbs.elf`, `cdspr.jsn` | compute DSP | same directory |
| `qcdxkmsucpurwa.mbn` | GPU | same directory |
| `wlanfw20.mbn` | Wi-Fi (FastConnect 6900) | `/usr/lib/firmware/ath11k/WCN6855/hw2.1/amss.bin` |
| `m3.bin`, `regdb.bin` (from the `qcwlan...` driver folder) | Wi-Fi | same names, same directory |
| `bdwlan_wcn685x_2p1_nfa765a_LE_S390.elf` | Wi-Fi board data | `.../hw2.1/board.bin` |

Without the first group there is no sound, no battery or charger
information and no USB-C display output. Without the GPU file there is no
graphics acceleration.

## Exporting from Windows

Copy `windows/Export-Firmware.ps1` to the laptop and run it from PowerShell:

    powershell -ExecutionPolicy Bypass -File .\Export-Firmware.ps1 -Destination E:\slim3x-firmware

It only reads from `C:\Windows\System32\DriverStore\FileRepository` and
copies the newest version of each file. Check that nothing is reported
`MISSING` (the four Wi-Fi files are expected to be missing on FastConnect
7800 units).

Run Windows Update first if you want the newest firmware: this export is
the only firmware update path once Windows is gone.

## Why the Wi-Fi board file matters

Upstream `board-2.bin` for ath11k has no entry for this laptop (Windows
calls the variant `LE_S390`). With upstream files the card comes up with
the wrong calibration or not at all. Installing the Windows board file as
`board.bin` fixes it, and the device tree deliberately sets no
`qcom,calibration-variant` so that `board.bin` is used.

`linux-firmware` owns `amss.bin`, `m3.bin` and `regdb.bin` in that
directory. The install scripts add `dpkg-divert` entries so that a
linux-firmware update does not put its own versions back.

## Installing on a running system

    sudo tools/install-firmware.sh /path/to/slim3x-firmware

## Audio topology

The audio DSP also needs a topology file. The one for the ThinkPad T14s in
linux-firmware works on this laptop; `tools/stage-rootfs.sh` links it under
the two names the sound card asks for.

## BIOS

The BIOS can only be updated from Windows. Linux cannot hand a firmware
capsule to this BIOS because no UEFI variables are writable. Update the
BIOS before you remove Windows.
