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
	# Sleep helper and fixed audio drivers (docs/NOTES.md#sleep); 7.2 kernels only.
	dkms status slim3x-sleep/1.0 | grep -q installed || { dkms add slim3x-sleep/1.0 2>/dev/null || true; dkms install slim3x-sleep/1.0 || echo "note: slim3x-sleep not built for this kernel"; }
else
	echo "note: dkms or kernel headers missing, memory-speed and sleep modules not built (apt install dkms linux-headers-generic)"
fi
# Sleep boot options on the two main GRUB entries and in kernelstub, for
# installs made before they were added (finish-install.sh sets them now).
python3 - /boot/efi/grub/grub.cfg /etc/kernelstub/configuration <<'EOP'
import json, re, shutil, sys
SLEEP = ["pcie_port_pm=force", "modprobe.blacklist=qcrypto"]
cfg, ks = sys.argv[1], sys.argv[2]
try:
    text = open(cfg).read()
except OSError:
    text = None
if text is not None:
    out, entry = [], None
    for line in text.splitlines(keepends=True):
        m = re.match(r'menuentry "([^"]*)"', line)
        if m:
            entry = m.group(1)
        if (entry in ("Pop!_OS", "Pop!_OS (show boot messages)")
                and line.lstrip().startswith("linux ") and "efi=noruntime" in line):
            missing = [o for o in SLEEP if o not in line.split()]
            if missing:
                line = line.replace("efi=noruntime", " ".join(["efi=noruntime"] + missing), 1)
        out.append(line)
    new = "".join(out)
    if new != text:
        shutil.copy(cfg, cfg + ".bak-sleep")
        open(cfg, "w").write(new)
        print("GRUB: sleep boot options added (backup: grub.cfg.bak-sleep)")
try:
    c = json.load(open(ks))
    opts = c["user"]["kernel_options"]
    if any(o not in opts for o in SLEEP):
        c["user"]["kernel_options"] = opts + [o for o in SLEEP if o not in opts]
        json.dump(c, open(ks, "w"), indent=2)
except (OSError, KeyError, ValueError):
    pass
EOP
# COSMIC battery panel charge-limit switch: system76-power rebuilt with a
# small patch (docs/NOTES.md#charge-limit). Needs network, about a minute.
/usr/local/share/lenovo-slim3x/system76-power/build.sh ||
	echo "note: system76-power rebuild failed; battery-limit and the panel switch need it"
# Slim 3x settings app and panel applet (docs/NOTES.md#settings-app).
# Needs network; about 10 minutes the first time.
/usr/local/share/lenovo-slim3x/slim3x-control/install.sh ||
	echo "note: Slim 3x settings app build failed; everything else works without it"
systemctl daemon-reload
systemctl enable --now lenovo-fp-check.service lenovo-rtc-save.timer debondragon-fan.service \
	lenovo-fanmode.service lenovo-battery-check.service lenovo-fanctl.service
systemctl enable lenovo-late-drivers.service lenovo-rtc-restore.service \
	lenovo-rtc-save.service lenovo-kernel-good.service lenovo-sleep-prep.service
/usr/local/sbin/lenovo-dtb-sync
echo "Done. Enrol a finger with: fprintd-enroll"
