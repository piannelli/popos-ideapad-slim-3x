#!/bin/sh
# First-boot setup on the installed system (needs network).
# Also safe to run again later, for example after copying a newer version of
# this project onto the laptop with tools/stage-rootfs.sh /.
#
# Usage: sudo /usr/local/share/lenovo-slim3x/post-install.sh
set -eu
[ "$(id -u)" = 0 ] || { echo "run as root (sudo)" >&2; exit 1; }
export DEBIAN_FRONTEND=noninteractive
apt-get update -qq
# upower: battery percentage in the desktop. fprintd: fingerprint reader.
# i2c-tools: fan helper. gpiod: debugging. 
apt-get install -y upower fprintd libpam-fprintd i2c-tools gpiod
pam-auth-update --enable fprintd
# Keep linux-firmware updates from replacing the Wi-Fi firmware taken from Windows.
if [ -f /usr/lib/firmware/ath11k/WCN6855/hw2.1/board.bin ]; then
	for f in amss.bin m3.bin regdb.bin; do
		p=/usr/lib/firmware/ath11k/WCN6855/hw2.1/$f
		dpkg-divert --list "$p" | grep -q . || dpkg-divert --local --no-rename --divert "$p.distrib" --add "$p"
	done
fi
# Memory-speed module (see docs/NOTES.md). DKMS rebuilds it on kernel updates.
if command -v dkms >/dev/null && [ -d "/lib/modules/$(uname -r)/build" ]; then
	dkms status slim3x-ddrvote/1.0 | grep -q installed || { dkms add slim3x-ddrvote/1.0 2>/dev/null || true; dkms install slim3x-ddrvote/1.0; }
	systemctl enable --now lenovo-ddrvote.service
else
	echo "note: dkms or kernel headers missing, memory-speed module not built (apt install dkms linux-headers-generic)"
fi
systemctl daemon-reload
systemctl enable --now lenovo-fp-check.service lenovo-rtc-save.timer debondragon-fan.service \
	lenovo-fanmode.service lenovo-battery-check.service lenovo-fanctl.service
systemctl enable lenovo-late-drivers.service lenovo-rtc-restore.service \
	lenovo-rtc-save.service lenovo-kernel-good.service
/usr/local/sbin/lenovo-dtb-sync
echo "Done. Enrol a finger with: fprintd-enroll"
