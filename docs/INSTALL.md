# Installing

Read [FIRMWARE.md](FIRMWARE.md) first: once Windows is gone, the firmware
this laptop needs is gone with it.

## 1. On Windows, before anything else

1. Export the firmware (see [FIRMWARE.md](FIRMWARE.md)) to a USB stick and
   keep a second copy somewhere safe.
2. Optional but wise: create a Windows recovery drive, so you can go back.
3. If you want to keep Windows, shrink its partition in Disk Management and
   turn off BitLocker / device encryption. Dual boot was **not tested** by
   this project; the tested install used the whole disk.

## 2. BIOS setup

Enter the BIOS setup at power-on (F2, or Fn+F2) and disable **Secure
Boot**. The boot menu used here is an unsigned GRUB build.

## 3. Build the installer image

On another Linux computer (x86 is fine):

    sudo apt install xorriso squashfs-tools python3 git patch
    git clone https://github.com/mega-labs/popos-ideapad-slim-3x.git
    cd popos-ideapad-slim-3x
    tools/fetch-upstream.sh
    sudo tools/build-iso.sh /path/to/pop-os_26.04_arm64.iso /path/to/slim3x-firmware slim3x.iso

Use the stock **ARM64** Pop!_OS 26.04 ISO from System76. The script

- adds the device tree and three boot entries to the image's boot menu,
- merges the files from `rootfs/`, the DebianOnDragon fan helper and audio
  profile, and your firmware into the live system.

It needs root because it unpacks and repacks the live filesystem, and about
12 GB of free space. Then write the image to a USB stick (this erases the
stick; double-check the device name):

    sudo dd if=slim3x.iso of=/dev/sdX bs=4M status=progress oflag=sync

## 4. Boot the stick and install

1. Plug the stick in, power on and open the boot menu (F12, or Fn+F12).
2. Choose **Try or Install Pop_OS (IdeaPad Slim 3 15Q8X10)**.
   If the screen stays black, restart and choose the **safe graphics**
   entry.
3. Connect to Wi-Fi and run the installer normally. Full-disk encryption
   works and was used on the test laptop.
4. Near the end the installer **reports a failure at the bootloader step**.
   This is expected: the laptop gives Linux no UEFI variables, so the
   installer cannot register a boot entry. The system itself is on the disk
   by then. Do not reboot yet.

## 5. Finish the install

Still in the live session, open a terminal.

If you chose encryption, unlock the disk first (it asks for the passphrase
you just set):

    sudo cryptsetup open /dev/nvme0n1p3 cryptdata
    sudo vgchange -ay

Find the root filesystem. It is the large `ext4` one, for example
`/dev/mapper/data-root` (encrypted) or `/dev/nvme0n1p3` (not encrypted):

    lsblk -f

Then run:

    sudo /usr/local/share/lenovo-slim3x/finish-install.sh /dev/mapper/data-root

It rebuilds the initramfs with all drivers, puts kernel and device tree on
the boot partition, installs a GRUB menu and enables the services. An
`efibootmgr` error in the middle is expected. When it prints `Done`, reboot
and remove the stick.

## 6. First boot

- The disk passphrase prompt is plain text on a black screen. Type the
  passphrase and press Enter.
- Log in, connect to Wi-Fi, then run:

      sudo /usr/local/share/lenovo-slim3x/post-install.sh

  It installs `upower` (battery percentage), `fprintd` (fingerprint),
  `i2c-tools` (fan helper) and enables fingerprint login.
- Enrol a finger with `fprintd-enroll`. COSMIC's login screen then accepts
  it.

## The boot menu

| Entry | Use it when |
|---|---|
| Pop!_OS | normally |
| show boot messages | something hangs and you want to see where |
| show boot messages, safe graphics | the screen stays black: boots without the GPU driver |
| keep unused clocks and regulators on, fallback | hardware misbehaves after an update; costs battery in sleep |
| last known good kernel | a kernel update does not boot |
| systemd-boot | not useful on this laptop (it reboots after a few seconds) |

## Updating an existing install

To apply a newer version of this project to a laptop that already runs it:

    git pull
    tools/fetch-upstream.sh
    sudo tools/stage-rootfs.sh /
    sudo /usr/local/share/lenovo-slim3x/post-install.sh

`stage-rootfs.sh /` also refreshes the device tree copy on the root
filesystem; `post-install.sh` puts it on the boot partition. The previous
device tree is overwritten, so keep a copy of `/boot/efi/dtb/slim3x.dtb` if
you are experimenting.

System updates, including kernel updates, go through the normal Pop!_OS
updater. See [NOTES.md](NOTES.md#kernel-updates) for how that works here.

## Other hardware variants

- **FastConnect 7800 (WCN7850) Wi-Fi.** Build the other device tree with
  `tools/fetch-kernel-dts.sh && tools/build-dtb.sh wcn7850`, copy the result
  to `prebuilt/slim3x.dtb`, then build the image. That tree is the
  DebianOnDragon base and has **none** of the fixes from this project
  (microphones, fingerprint reader, USB-C display, clock): those live in the
  `-wcn6855.dts` file and would need to be moved into a shared include.
  Wi-Fi firmware for that card comes from linux-firmware, not from Windows.
  To find out which card you have, look at Device Manager in Windows.
- **Touch panel.** The base device tree describes a touchscreen; the test
  unit has none, so it is untested.
