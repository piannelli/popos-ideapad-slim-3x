#!/bin/sh
# Copy everything this laptop needs on top of a Pop!_OS root filesystem:
# this project's scripts and services, the DebianOnDragon fan helper and
# audio profile (run tools/fetch-upstream.sh first), the device tree, and,
# if given, the firmware exported from Windows.
#
# Usage: tools/stage-rootfs.sh <root-dir> [firmware-dir]
#   <root-dir>      "/" on the running laptop, a mounted install, or an empty
#                   directory that becomes the live-image layer
#   [firmware-dir]  folder written by windows/Export-Firmware.ps1
set -eu
ROOT=${1:?usage: tools/stage-rootfs.sh <root-dir> [firmware-dir]}
FW=${2:-}
cd "$(dirname "$0")/.."
UP=upstream/DebianOnDragon/support/root
[ -d "$UP" ] || { echo "run tools/fetch-upstream.sh first" >&2; exit 1; }
[ -f prebuilt/slim3x.dtb ] || { echo "prebuilt/slim3x.dtb is missing" >&2; exit 1; }
mkdir -p "$ROOT"

# 1. Upstream files (fan helper, EC driver blacklist, audio profile).
while IFS= read -r f; do
	install -D -m "$(stat -c %a "$UP/$f")" "$UP/$f" "$ROOT/$f"
done < tools/upstream-files.txt

# 2. Display-audio outputs added to the audio profile. The unpatched file
#    was just copied, so the patch always applies to a clean base.
patch --quiet -d "$ROOT/usr/share/alsa/ucm2/Qualcomm/x1e80100" -p1 < patches/ucm-display-audio.patch

# 3. This project's files.
(cd rootfs && find . -type f) | while IFS= read -r f; do
	install -D -m "$(stat -c %a "rootfs/$f")" "rootfs/$f" "$ROOT/$f"
done

# 3b. Source of the Slim 3x settings app and panel applet, built on the
#     laptop by install/post-install.sh.
(cd apps && find slim3x-control -type f ! -path '*/target/*') | while IFS= read -r f; do
	install -D -m "$(stat -c %a "apps/$f")" "apps/$f" "$ROOT/usr/local/share/lenovo-slim3x/$f"
done

# 4. Device tree, kept on the root filesystem so lenovo-dtb-sync can put it
#    back on the boot partition after kernel updates.
install -D -m 644 prebuilt/slim3x.dtb "$ROOT/usr/local/share/lenovo-slim3x/slim3x.dtb"

# 5. Audio DSP topology: the ThinkPad T14s one from linux-firmware works.
#    Pop!_OS ships it either plain or zstd-compressed.
T="$ROOT/usr/lib/firmware/qcom/x1e80100"
mkdir -p "$T"
for card in X1E80100-LENOVO-IdeaPad-Slim3-15Q8X10 X1E80100-LENOVO-IdeaPad-Slim3-15Q8X10-SPK; do
	if [ -e "$T/X1E80100-LENOVO-Thinkpad-T14s-tplg.bin.zst" ]; then
		ln -sf X1E80100-LENOVO-Thinkpad-T14s-tplg.bin.zst "$T/$card-tplg.bin.zst"
	else
		ln -sf X1E80100-LENOVO-Thinkpad-T14s-tplg.bin "$T/$card-tplg.bin"
	fi
done

# 6. Firmware from Windows.
if [ -n "$FW" ]; then
	tools/install-firmware.sh "$FW" "$ROOT"
else
	echo "note: no firmware folder given; Wi-Fi, sound, battery and GPU need it (docs/FIRMWARE.md)"
fi
echo "staged into $ROOT"
