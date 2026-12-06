#!/bin/sh
# Download the files this project reuses from DebianOnDragon.
#
# That project publishes no licence, so its files are not copied into this
# repository. They are fetched from a pinned commit instead, into upstream/.
#
# Usage: tools/fetch-upstream.sh
set -eu
cd "$(dirname "$0")/.."
REPO=https://github.com/DevMokay/DebianOnDragon.git
COMMIT=dd37386
DEST=upstream/DebianOnDragon

if [ ! -d "$DEST/.git" ]; then
	mkdir -p upstream
	git clone --quiet "$REPO" "$DEST"
fi
git -C "$DEST" fetch --quiet origin 2>/dev/null || true
git -C "$DEST" checkout --quiet "$COMMIT"
echo "DebianOnDragon at $(git -C "$DEST" log -1 --format='%h (%ad)' --date=short)"

# Fail early if the layout changed and a file we need is gone.
missing=0
while IFS= read -r f; do
	[ -f "$DEST/support/root/$f" ] || { echo "missing upstream file: $f" >&2; missing=1; }
done < tools/upstream-files.txt
exit "$missing"
