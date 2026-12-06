# Updating the BIOS without Windows

Lenovo ships the BIOS for this laptop as a Windows package. The Windows
program in it (`QCFirmwareUpdate.exe`) only does two things: it copies the
firmware capsule to `EFI\UpdateCapsule\` on the EFI system partition and
sets the UEFI variable `OsIndications` to "capsule on disk". The BIOS
flashes itself on the next restart. Both steps can be done without
Windows: the copy from Linux, the variable from a UEFI Shell (Linux cannot
write UEFI variables on this laptop).

**Done once, on one unit: RVCN26WW to RVCN35WW (EC 1.21 to 1.23), on
2026-12-06.** A failed BIOS flash can leave the laptop unable to start and
there is no known recovery outside a service centre. This is at your own
risk.

## What you need

- The BIOS package. Lenovo's support site does not list one for this model,
  but the file is on Lenovo's download server:
  `https://download.lenovo.com/consumer/mobiles/rvcn35ww.zip`
  (sha256 `3627c924871afa3412b44d57f7605042d82402375c84b541af020d88fb0e7ce2`).
  It contains `ReleaseNote.txt` (full change history) and
  `SWDL/capsule.cap`.
- Charger connected and battery above 30 %. The BIOS refuses otherwise.

## Check the capsule

`ReleaseNote.txt` lists a checksum for `SWDL\capsule.cap`
(`0x7DC41B81` for RVCN35WW). It is the 32-bit sum of all bytes:

    python3 -c "import sys;print(hex(sum(open(sys.argv[1],'rb').read())&0xffffffff))" capsule.cap

The capsule must be for this laptop's firmware. Its target ID is in
`/sys/firmware/efi/esrt/entries/*/fw_class`; the entry with `fw_type` 1
reads `5b8f9244-4436-4c3e-af59-b28d87e5aa70` on the 83N3.

## Steps

On the laptop, in Linux:

    sudo apt install efi-shell-aa64
    sudo mkdir -p /boot/efi/EFI/slim3x /boot/efi/EFI/UpdateCapsule
    sudo cp /usr/share/efi-shell-aa64/shellaa64.efi /boot/efi/EFI/slim3x/
    sudo cp uefi/flash.nsh uefi/cancel.nsh /boot/efi/EFI/slim3x/
    sudo cp capsule.cap /boot/efi/EFI/UpdateCapsule/capsule.cap

Add a boot menu entry to `/boot/efi/grub/grub.cfg`:

    menuentry "UEFI Shell" {
    	chainloader /EFI/slim3x/shellaa64.efi
    }

Restart and choose **UEFI Shell**. In the shell the EFI system partition
was `fs3:` on the test unit (`fs0:` to `fs2:` are the BIOS's own read-only
volumes; `ls fs3:\EFI` should show `slim3x`). Then:

    fs3:
    cd \EFI\slim3x
    flash.nsh

The script sets the flag, shows it, and waits. It must read
`04 00 00 00 00 00 00 00`. Press a key: the laptop restarts and shows the
BIOS update progress. Do not touch it until it is back at the boot menu.

Afterwards `cat /sys/class/dmi/id/bios_version` shows the new version, and
the BIOS has removed the capsule from `EFI\UpdateCapsule`. On the test unit
the BIOS settings (Secure Boot off) survived the update. If yours are
reset, turn Secure Boot off again in the BIOS setup (F2).

## Background

- `OsIndicationsSupported` reads `0x7F` on this laptop, which includes
  "file capsule delivery supported" (bit 2).
- The BIOS component that picks the capsule up is Qualcomm's
  `CapsuleRuntimeDxe`. It also keeps `Persisted_Capsules.bin` in the root
  of the EFI system partition.
- The package's `SMT/` folder holds raw flash images and the embedded
  controller firmware. They are for factory programmers. Do not try to
  write them.
- From the same shell you can copy the BIOS's own components out for
  study (`cp fs0:\* ...`, `cp fs1:\* ...`). That is a record of the old
  version, not a backup that can be flashed back.
