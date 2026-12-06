#!/bin/sh
# Turn the stock Pop!_OS ARM64 image into one that boots and installs on the
# Lenovo IdeaPad Slim 3 15Q8X10: adds the device tree and boot menu entries,
# and merges this project's files and your firmware into the live system
# (the installer copies the live system to disk, so they end up installed).
#
# Usage: sudo tools/build-iso.sh <stock.iso> <firmware-dir> <out.iso>
# Needs root (file ownership inside the image), xorriso, squashfs-tools,
# python3, and about 12 GB free in the directory of <out.iso>.
# Run tools/fetch-upstream.sh first (as your normal user).
set -eu
ISO=${1:?usage: tools/build-iso.sh <stock.iso> <firmware-dir> <out.iso>}
FW=${2:?missing firmware-dir}
OUT=${3:?missing out.iso}
[ "$(id -u)" = 0 ] || { echo "run as root (sudo)" >&2; exit 1; }
for c in xorriso unsquashfs mksquashfs python3; do
	command -v "$c" >/dev/null || { echo "missing tool: $c" >&2; exit 1; }
done
HERE=$(cd "$(dirname "$0")/.." && pwd)
ISO=$(realpath "$ISO"); FW=$(realpath "$FW"); OUT=$(realpath -m "$OUT")
W=$(mktemp -d "$(dirname "$OUT")/slim3x-iso.XXXXXX")
trap 'rm -rf "$W"' EXIT
DTBN=slim3x.dtb

# The live system lives in a "casper_..." directory whose name changes per
# build; the stock boot menu names it.
xorriso -osirrox on -indev "$ISO" \
	-extract /boot/grub/grub.cfg "$W/grub.cfg" \
	-extract /boot/grub/efi.img "$W/efi.img" 2>/dev/null
C=$(sed -n 's/.*rd\.live\.dir=\([^ ]*\).*/\1/p' "$W/grub.cfg" | head -1)
[ -n "$C" ] || { echo "no rd.live.dir in the boot menu of $ISO: is this a Pop!_OS image?" >&2; exit 1; }
echo "live system directory: $C"
xorriso -osirrox on -indev "$ISO" -extract "$C/filesystem.squashfs" "$W/fs.squashfs" 2>/dev/null
[ -s "$W/fs.squashfs" ] || { echo "could not extract $C/filesystem.squashfs" >&2; exit 1; }
chmod u+w "$W"/*

echo "unpacking live system (a few minutes)"
unsquashfs -q -n -d "$W/fs" "$W/fs.squashfs"
rm "$W/fs.squashfs"
"$HERE/tools/stage-rootfs.sh" "$W/fs" "$FW"
# Scripts used after the installer finishes, reachable from the live session.
install -D -m 755 "$HERE/install/finish-install.sh" "$W/fs/usr/local/share/lenovo-slim3x/finish-install.sh"
install -D -m 755 "$HERE/install/post-install.sh" "$W/fs/usr/local/share/lenovo-slim3x/post-install.sh"
echo "repacking live system (several minutes)"
mksquashfs "$W/fs" "$W/out.squashfs" -comp xz -b 1M -noappend -quiet -no-progress
du -sx --block-size=1 "$W/fs" | cut -f1 > "$W/filesystem.size"
rm -rf "$W/fs"

# Boot menu: copy the stock "Try or Install" entry three times with the
# device tree. The live session keeps the *_ignore_unused options.
python3 - "$W/grub.cfg" "$W/grub.new.cfg" "$C" "$DTBN" <<'PY'
import re, sys
src, dst, casper, dtb = sys.argv[1:5]
s = open(src).read()
m = re.search(r'menuentry "Try or Install Pop_OS".*?\n}\n', s, re.S)
if not m:
    sys.exit('stock boot menu has no "Try or Install Pop_OS" entry')
orig = m.group(0)
line = re.search(r'\tlinux (.*)\n', orig).group(1)
initrd = re.search(r'\tinitrd (.*)\n', orig).group(1)
keep = 'clk_ignore_unused pd_ignore_unused regulator_ignore_unused'
tail = ' $extra_kernel_parameters'
if tail not in line:
    line += tail
def entry(title, l):
    return ('menuentry "%s" --class pop-os {\n\tset gfxpayload=keep\n\tdevicetree /dtb/%s\n'
            '\tlinux %s\n\tinitrd %s\n}\n\n' % (title, dtb, l, initrd))
base = line.replace(tail, ' ' + keep + tail)
verbose = base.replace(' quiet splash', '').replace(tail, ' ignore_loglevel' + tail)
bl = 'msm,panel_edp,pwm_bl,leds_qcom_lpg'
safe = base.replace(' quiet splash', '').replace(
    tail, ' modprobe.blacklist=%s rd.driver.blacklist=%s%s' % (bl, bl, tail))
new = (entry('Try or Install Pop_OS (IdeaPad Slim 3 15Q8X10)', base)
       + entry('Pop_OS - IdeaPad Slim 3, show boot messages', verbose)
       + entry('Pop_OS - IdeaPad Slim 3, safe graphics', safe))
stock = orig.replace('"Try or Install Pop_OS"', '"Try or Install Pop_OS (stock entry, no device tree)"')
open(dst, 'w').write(s.replace(orig, new + stock))
PY

rm -f "$OUT"
xorriso -indev "$ISO" -outdev "$OUT" \
	-map "$W/out.squashfs" "$C/filesystem.squashfs" \
	-map "$W/filesystem.size" "$C/filesystem.size" \
	-map "$W/grub.new.cfg" /boot/grub/grub.cfg \
	-map "$HERE/prebuilt/slim3x.dtb" "/dtb/$DTBN" \
	-boot_image any discard -append_partition 2 0xef "$W/efi.img" \
	-boot_image any appended_part_as=gpt -boot_image any partition_offset=16 \
	-boot_image any efi_path='--interval:appended_partition_2:all::' \
	-boot_image any emul_type=no_emulation -commit 2>&1 | grep -vE '^xorriso : UPDATE|^$' | tail -5

# xorriso pads the image past the backup partition table; trim that so
# partitioning tools do not complain about the stick.
alt=$(python3 -c "import struct,sys; f=open(sys.argv[1],'rb'); f.seek(512); print(struct.unpack_from('<Q',f.read(92),32)[0])" "$OUT")
if [ "$(dd if="$OUT" bs=512 skip=$((alt + 1)) 2>/dev/null | tr -d '\0' | wc -c)" = 0 ]; then
	truncate -s $(((alt + 1) * 512)) "$OUT"
fi
[ -n "${SUDO_UID:-}" ] && chown "$SUDO_UID:${SUDO_GID:-$SUDO_UID}" "$OUT"
ls -l "$OUT"
echo "write it to a USB stick, e.g.: sudo dd if=$OUT of=/dev/sdX bs=4M status=progress oflag=sync"
