#!/bin/sh
# Build the device tree for the Lenovo IdeaPad Slim 3 15Q8X10 (83N3).
#
# Usage: tools/build-dtb.sh [wcn6855|wcn7850]
#   wcn6855  FastConnect 6900 units (default; the tested one)
#   wcn7850  FastConnect 7800 units (base community tree, untested here)
# Needs: cpp, dtc (apt install device-tree-compiler), and the kernel sources
# from tools/fetch-kernel-dts.sh. Set DTC=/path/to/dtc to use another dtc.
set -eu
cd "$(dirname "$0")/.."
V=${1:-wcn6855}
case "$V" in
wcn6855) B=x1p42100-lenovo-ideapad-slim3-15q8x10-wcn6855 ;;
wcn7850) B=x1p42100-lenovo-ideapad-slim3-15q8x10 ;;
*) echo "usage: tools/build-dtb.sh [wcn6855|wcn7850]" >&2; exit 2 ;;
esac
K=build/linux
[ -d "$K/arch/arm64/boot/dts/qcom" ] || { echo "run tools/fetch-kernel-dts.sh first" >&2; exit 1; }
DTC=${DTC:-dtc}
command -v "$DTC" >/dev/null || { echo "dtc not found: apt install device-tree-compiler" >&2; exit 1; }
O=build/out
mkdir -p "$O"
cpp -nostdinc -undef -D__DTS__ -x assembler-with-cpp \
	-I "$K/include" -I "$K/arch/arm64/boot/dts/qcom" -I "$K/arch/arm64/boot/dts" \
	-I dts "dts/$B.dts" > "$O/$B.pp.dts"
# -@ keeps symbols; dtc warnings about the upstream CRD tree are not errors.
"$DTC" -@ -I dts -O dtb -o "$O/$B.dtb" "$O/$B.pp.dts" 2>"$O/$B.dtc.log" || { cat "$O/$B.dtc.log" >&2; exit 1; }
sha256sum "$O/$B.dtb"
echo "to use it: cp $O/$B.dtb prebuilt/slim3x.dtb"
