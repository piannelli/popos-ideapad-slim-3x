#!/bin/sh
# Rebuild system76-power with the Slim 3x patches and install it
# as /usr/local/lib/slim3x/system76-power (used by the
# com.system76.PowerDaemon.service drop-in). Run on the laptop as root,
# with the .patch files next to this script.
#   charge-thresholds-upower.patch  charge limit switch through UPower
#   profiles-brightness.patch       battery profile dims to 30 % (not 10 %)
#                                   and the old brightness comes back after
# Run again after a system76-power package update.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
export DEBIAN_FRONTEND=noninteractive
apt-get install -y -q cargo rustc libdbus-1-dev libusb-1.0-0-dev pkg-config dpkg-dev patch >/dev/null
work=$(mktemp -d /var/tmp/s76p.XXXXXX)
cd "$work"
apt-get source -q system76-power >/dev/null 2>&1
cd system76-power-*/
patch -p0 src/charge_thresholds.rs < "$here/charge-thresholds-upower.patch"
patch -p0 src/daemon/profiles.rs < "$here/profiles-brightness.patch"
env CARGO_HOME="$PWD/target/cargo" make VENDOR=1
install -D -m 755 target/release/system76-power /usr/local/lib/slim3x/system76-power
cd / && rm -rf "$work"
systemctl daemon-reload
systemctl restart com.system76.PowerDaemon.service
echo "system76-power with the Slim 3x patches installed"
