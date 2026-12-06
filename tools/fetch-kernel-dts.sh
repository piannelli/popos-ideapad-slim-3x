#!/bin/sh
# Sparse-clone the parts of the Linux tree needed to build the device tree.
# Usage: tools/fetch-kernel-dts.sh [ref]      (default: v7.2)
set -eu
cd "$(dirname "$0")/.."
REF=${1:-v7.2}
DEST=build/linux
if [ ! -d "$DEST/.git" ]; then
	mkdir -p build
	git clone --quiet --depth 1 --branch "$REF" --filter=blob:none --sparse \
		https://github.com/torvalds/linux.git "$DEST"
fi
git -C "$DEST" sparse-checkout set arch/arm64/boot/dts/qcom include/dt-bindings \
	include/uapi/linux scripts/dtc/include-prefixes
git -C "$DEST" log -1 --format='kernel tree at %h %s'
