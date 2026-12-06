#!/bin/sh
# Put the firmware exported from this laptop's Windows install where the
# Linux drivers look for it.
#
# Usage: tools/install-firmware.sh <firmware-dir> [root-dir]
#   <firmware-dir>  folder written by windows/Export-Firmware.ps1
#   [root-dir]      default "/"
set -eu
SRC=${1:?usage: tools/install-firmware.sh <firmware-dir> [root-dir]}
ROOT=${2:-/}
[ -d "$SRC" ] || { echo "not a directory: $SRC" >&2; exit 1; }
QC="$ROOT/usr/lib/firmware/qcom/x1p42100/LENOVO/83N3"
WL="$ROOT/usr/lib/firmware/ath11k/WCN6855/hw2.1"
missing=0

put() { # put <source name> <destination path>
	if [ -f "$SRC/$1" ]; then
		install -D -m 644 "$SRC/$1" "$2"
	else
		echo "MISSING $1" >&2
		missing=1
	fi
}

# Audio/battery DSP, compute DSP, GPU: same names as on Windows.
for f in qcadsp8380.mbn adsp_dtbs.elf adspr.jsn adspua.jsn battmgr.jsn \
	qccdsp8380.mbn cdsp_dtbs.elf cdspr.jsn qcdxkmsucpurwa.mbn; do
	put "$f" "$QC/$f"
done

# Wi-Fi (FastConnect 6900 / WCN6855 units only): ath11k expects other names.
# linux-firmware ships amss.bin, m3.bin and regdb.bin here (as links to
# hw2.0); remove those first so the files land here and not in hw2.0.
if [ -f "$SRC/wlanfw20.mbn" ]; then
	rm -f "$WL/amss.bin" "$WL/m3.bin" "$WL/regdb.bin" "$WL/board.bin"
	put wlanfw20.mbn "$WL/amss.bin"
	put m3.bin "$WL/m3.bin"
	put regdb.bin "$WL/regdb.bin"
	put bdwlan_wcn685x_2p1_nfa765a_LE_S390.elf "$WL/board.bin"
else
	echo "note: no wlanfw20.mbn in $SRC, Wi-Fi firmware not installed"
fi

[ "$missing" = 0 ] || { echo "some firmware files were missing (see above)" >&2; exit 1; }
echo "firmware installed under $ROOT"
