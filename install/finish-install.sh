#!/bin/sh
# Finish a Pop!_OS install on the Lenovo IdeaPad Slim 3 15Q8X10.
#
# The Pop!_OS installer copies the system to disk and then fails at the
# bootloader step, because this laptop gives Linux no UEFI variables. This
# script does that step by hand, from the live session, before rebooting:
# initramfs with all drivers, kernel and device tree on the boot partition,
# a GRUB menu, and the services this laptop needs.
#
# Usage (live session, after the installer has stopped):
#   sudo cryptsetup open /dev/nvme0n1p3 cryptdata      # only if you chose encryption
#   sudo vgchange -ay                                   # only if you chose encryption
#   lsblk -f                                            # find the root filesystem
#   sudo /usr/local/share/lenovo-slim3x/finish-install.sh /dev/mapper/data-root
#
# Second argument: the EFI system partition (default: the first one on the
# same disk as Windows was, /dev/nvme0n1).
set -eu
ROOTDEV=${1:?usage: finish-install.sh <root-device> [esp-device]}
[ "$(id -u)" = 0 ] || { echo "run as root (sudo)" >&2; exit 1; }
[ -b "$ROOTDEV" ] || { echo "not a block device: $ROOTDEV" >&2; exit 1; }
ESP_TYPE=c12a7328-f81b-11d2-ba4b-00a0c93ec93b
ESPDEV=${2:-$(lsblk -rno PATH,PARTTYPE /dev/nvme0n1 | awk -v t="$ESP_TYPE" '$2==t{print $1; exit}')}
[ -b "$ESPDEV" ] || { echo "EFI system partition not found; pass it as second argument" >&2; exit 1; }
command -v grub-mkstandalone >/dev/null || { echo "grub-mkstandalone missing: apt install grub-efi-arm64-bin grub-common" >&2; exit 1; }

R=/mnt/slim3x-root
SHARE=/usr/local/share/lenovo-slim3x
mkdir -p "$R"
mountpoint -q "$R" || mount "$ROOTDEV" "$R"
[ -d "$R/etc/kernelstub" ] || { echo "$ROOTDEV does not look like a Pop!_OS root filesystem" >&2; exit 1; }
[ -f "$R$SHARE/slim3x.dtb" ] || { echo "the installed system lacks $SHARE: was it installed from the image built by tools/build-iso.sh?" >&2; exit 1; }
mkdir -p "$R/boot/efi"
mountpoint -q "$R/boot/efi" || mount "$ESPDEV" "$R/boot/efi"
for d in dev dev/pts proc sys run; do mountpoint -q "$R/$d" || mount --bind "/$d" "$R/$d"; done
E=$R/boot/efi
KV=$(ls "$R/lib/modules" | sort -V | tail -1)
ROOT_UUID=$(blkid -s UUID -o value "$ROOTDEV")
ESP_UUID=$(blkid -s UUID -o value "$ESPDEV")
echo "root=$ROOTDEV ($ROOT_UUID) esp=$ESPDEV kernel=$KV"

# Encrypted install: the initramfs must know which LUKS volume to unlock.
LUKS_UUID=$(lsblk -srno FSTYPE,UUID "$ROOTDEV" | awk '$1=="crypto_LUKS"{print $2; exit}')
if [ -n "$LUKS_UUID" ] && [ ! -f "$R/etc/dracut.conf.d/luks.conf" ]; then
	cat > "$R/etc/dracut.conf.d/luks.conf" <<EOC
add_dracutmodules+=" crypt lvm mdraid plymouth "
install_items+=" /etc/crypttab "
kernel_cmdline+=" rd.luks.uuid=$LUKS_UUID "
EOC
fi

# Boot options. rd.driver.blacklist keeps the display and DSP drivers out of
# early boot (lenovo-late-drivers loads them once the disk is unlocked);
# efi=noruntime makes Restart work. With "splash" the graphical unlock
# screen runs on the firmware framebuffer until the real driver takes over.
# pcie_port_pm=force and the qcrypto blacklist let memory reach its low-power
# state in sleep (docs/NOTES.md#sleep); the fallback entries leave them out.
SLEEP_OPTS="pcie_port_pm=force modprobe.blacklist=qcrypto"
OPTS_LIST="quiet splash loglevel=0 systemd.show_status=false rd.driver.blacklist=msm,qcom_q6v5_pas efi=noruntime $SLEEP_OPTS"
OPTS_LIST="$OPTS_LIST" python3 - "$R/etc/kernelstub/configuration" <<'EOP'
import json, os, sys
p = sys.argv[1]
c = json.load(open(p))
u = c['user']
u['live_mode'] = False
u['manage_mode'] = True
u['setup_loader'] = True
drop = {'clk_ignore_unused', 'pd_ignore_unused', 'regulator_ignore_unused'}
opts = [o for o in u['kernel_options'] if o not in drop]
for o in os.environ['OPTS_LIST'].split():
    if o not in opts:
        opts.append(o)
u['kernel_options'] = opts
json.dump(c, open(p, 'w'), indent=2)
EOP

echo "== initramfs"
chroot "$R" dracut --force --no-hostonly --compress "zstd -6 -T0" "/boot/initrd.img-$KV" "$KV" 2>&1 | tail -3
echo "== systemd-boot and kernelstub (an efibootmgr error here is expected)"
chroot "$R" bootctl --esp-path=/boot/efi --no-variables install 2>&1 | tail -4
chroot "$R" kernelstub -v -m -l -e /boot/efi -r "$ROOTDEV" 2>&1 | grep -E 'INFO +(Copying|Making)' || true
chroot "$R" /usr/local/sbin/lenovo-dtb-sync

P=$(ls -d "$E"/EFI/Pop_OS-* | head -1)
[ -f "$P/vmlinuz.efi" ] && [ -f "$P/initrd.img" ] || { echo "kernelstub did not copy the kernel to $P" >&2; exit 1; }
# First "last known good" copy; lenovo-kernel-good refreshes it after each good boot.
cp "$P/vmlinuz.efi" "$P/vmlinuz-good.efi"
cp "$P/initrd.img" "$P/initrd-good.img"
P=${P#"$E"}

echo "== GRUB"
OPTS="root=UUID=$ROOT_UUID ro $OPTS_LIST"
VOPTS="root=UUID=$ROOT_UUID ro rd.driver.blacklist=msm,qcom_q6v5_pas efi=noruntime"
BL=msm,panel_edp,pwm_bl,leds_qcom_lpg
mkdir -p "$E/grub" "$E/EFI/grub"
EMBED=$(mktemp)
cat > "$EMBED" <<EOC
search --no-floppy --fs-uuid --set=root $ESP_UUID
set prefix=(\$root)/grub
configfile (\$root)/grub/grub.cfg
EOC
grub-mkstandalone -O arm64-efi -o "$E/EFI/grub/grubaa64.efi" \
	--modules="part_gpt fat search search_fs_uuid configfile normal linux fdt chain echo efi_gop all_video" \
	"boot/grub/grub.cfg=$EMBED"
rm -f "$EMBED"
cat > "$E/grub/grub.cfg" <<EOC
set timeout=5
set default=0
menuentry "Pop!_OS" {
	devicetree /dtb/slim3x.dtb
	linux $P/vmlinuz.efi $OPTS
	initrd $P/initrd.img
}
menuentry "Pop!_OS (show boot messages)" {
	devicetree /dtb/slim3x.dtb
	linux $P/vmlinuz.efi $VOPTS $SLEEP_OPTS ignore_loglevel
	initrd $P/initrd.img
}
menuentry "Pop!_OS (show boot messages, safe graphics)" {
	devicetree /dtb/slim3x.dtb
	linux $P/vmlinuz.efi root=UUID=$ROOT_UUID ro efi=noruntime ignore_loglevel modprobe.blacklist=$BL rd.driver.blacklist=$BL
	initrd $P/initrd.img
}
menuentry "Pop!_OS (keep unused clocks and regulators on, fallback)" {
	devicetree /dtb/slim3x.dtb
	linux $P/vmlinuz.efi $VOPTS clk_ignore_unused pd_ignore_unused regulator_ignore_unused
	initrd $P/initrd.img
}
menuentry "Pop!_OS (last known good kernel)" {
	devicetree /dtb/slim3x.dtb
	linux $P/vmlinuz-good.efi $VOPTS
	initrd $P/initrd-good.img
}
menuentry "systemd-boot (original boot menu)" {
	chainloader /EFI/systemd/systemd-bootaa64.efi
}
EOC
# GRUB becomes the loader the firmware starts (it can load a device tree
# reliably here); systemd-boot stays reachable from the GRUB menu.
[ -f "$E/EFI/BOOT/BOOTAA64.EFI.systemd-boot" ] || cp "$E/EFI/BOOT/BOOTAA64.EFI" "$E/EFI/BOOT/BOOTAA64.EFI.systemd-boot"
cp "$E/EFI/grub/grubaa64.efi" "$E/EFI/BOOT/BOOTAA64.EFI"

echo "== services"
chroot "$R" systemctl enable lenovo-late-drivers.service lenovo-fp-check.service \
	lenovo-rtc-restore.service lenovo-rtc-save.service lenovo-rtc-save.timer \
	lenovo-kernel-good.service debondragon-fan.service \
	lenovo-fanmode.service lenovo-battery-check.service lenovo-fanctl.service \
	lenovo-sleep-prep.service 2>&1 | grep -v '^Created symlink' || true
# Keep linux-firmware updates from replacing the Wi-Fi firmware taken from Windows.
if [ -f "$R/usr/lib/firmware/ath11k/WCN6855/hw2.1/board.bin" ]; then
	for f in amss.bin m3.bin regdb.bin; do
		p=/usr/lib/firmware/ath11k/WCN6855/hw2.1/$f
		chroot "$R" dpkg-divert --list "$p" | grep -q . ||
			chroot "$R" dpkg-divert --local --no-rename --divert "$p.distrib" --add "$p" >/dev/null
	done
fi
# The fan helper needs i2c-tools. Install it now if the live session is online.
if ! chroot "$R" sh -c 'command -v i2ctransfer' >/dev/null; then
	cp /etc/resolv.conf "$R/etc/resolv.conf" 2>/dev/null || true
	chroot "$R" sh -c 'apt-get update -qq && DEBIAN_FRONTEND=noninteractive apt-get install -y -qq i2c-tools' >/dev/null 2>&1 ||
		echo "WARNING: could not install i2c-tools (no network?). The fan will not run until you run post-install.sh after first boot."
fi

sync
for d in run sys proc dev/pts dev boot/efi; do umount "$R/$d" 2>/dev/null || true; done
umount "$R" 2>/dev/null || true
echo "Done. Reboot, remove the USB stick, then run: sudo $SHARE/post-install.sh"
