#!/usr/bin/env bash
# Build dist/OFA-<version>-<target>.AppImage with an automatic version.
#
# The version is YYYYMMDD.N, the calendar form the release pipeline uses, where
# N counts this machine's AppImage builds that day. It is embedded in the
# executable (About and the status bar show it) through OFA_RELEASE_VERSION.
# Needs desktop-file-utils; fetches appimagetool on first use.
set -euo pipefail
cd "$(dirname "$0")/.."

target=${1:-x86_64-unknown-linux-gnu}
state=target/appimage-version # "YYYYMMDD N", written once a build succeeds
today=$(date +%Y%m%d)
last_date="" last_n=0
if [ -f "$state" ]; then read -r last_date last_n <"$state" || true; fi
if [ "$last_date" = "$today" ]; then n=$((last_n + 1)); else n=1; fi
version=$today.$n

export OFA_RELEASE_VERSION=$version
echo "Building OFA $version ($target)"
cargo build --locked --release -p ofa

mkdir -p dist
tools=target/appimage-tools
test -x "$tools/appimagetool" || bash scripts/release/install-appimagetool.sh "$tools"
# The generator refuses an existing report, so last build's copy goes first.
rm -f target/release/THIRD-PARTY-NOTICES.txt
python3 scripts/release/generate-notices.py target/release/THIRD-PARTY-NOTICES.txt
bash scripts/release/package-linux.sh "$version" "$target" target/release/ofa dist target/release/THIRD-PARTY-NOTICES.txt
python3 scripts/release/package-appimage.py "$version" "$target" "dist/Herdr-$version-$target.tar.gz" dist --tools "$tools"

echo "$today $n" >"$state"
echo "dist/OFA-$version-$target.AppImage"
