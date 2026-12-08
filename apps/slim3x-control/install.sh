#!/bin/sh
# Build and install the Slim 3x settings app and panel applet. Run as root
# on the laptop. Needs network the first time (Rust crates, libcosmic);
# the build takes about 10 minutes the first time, under a minute after.
set -eu
cd "$(dirname "$0")"
export DEBIAN_FRONTEND=noninteractive
apt-get install -y -q cargo rustc pkg-config libxkbcommon-dev libwayland-dev \
	libinput-dev libudev-dev >/dev/null
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-/var/cache/slim3x-control}"
cargo build --release --locked
install -Dm0755 "$CARGO_TARGET_DIR/release/slim3x-settings" /usr/local/bin/slim3x-settings
install -Dm0755 "$CARGO_TARGET_DIR/release/slim3x-applet" /usr/local/bin/slim3x-applet
install -Dm0644 resources/io.github.piannelli.Slim3xSettings.desktop /usr/share/applications/io.github.piannelli.Slim3xSettings.desktop
install -Dm0644 resources/io.github.piannelli.Slim3xApplet.desktop /usr/share/applications/io.github.piannelli.Slim3xApplet.desktop
install -Dm0644 resources/fan-symbolic.svg /usr/share/icons/hicolor/scalable/apps/io.github.piannelli.Slim3x-symbolic.svg
gtk-update-icon-cache -q /usr/share/icons/hicolor 2>/dev/null || true
echo "Slim 3x settings installed. Add 'Slim 3x' to the panel in Settings > Desktop > Panel > Applets."
