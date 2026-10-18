#!/usr/bin/env bash
# Install the pinned appimagetool and AppImage runtime into DESTINATION after
# checking their SHA-256 digests. The tool is itself an AppImage, so it is run
# with --appimage-extract-and-run, which needs no FUSE (CI runners have none).
# Bump the version and the digests together.
set -euo pipefail
source "$(dirname -- "$0")/common.sh"
[[ $# == 1 ]] || fail 'Usage: bash install-appimagetool.sh DESTINATION_DIR'
version=1.9.0
case "$(uname -m)" in
    x86_64)
        arch=x86_64
        tool_sha=46fdd785094c7f6e545b61afcfb0f3d98d8eab243f644b4b17698c01d06083d1
        runtime_sha=156f4bdbde9c52d01814600013e0a273f0118dc2de98975f3c8c63427ec79074 ;;
    aarch64)
        arch=aarch64
        tool_sha=04f45ea45b5aa07bb2b071aed9dbf7a5185d3953b11b47358c1311f11ea94a96
        runtime_sha=b4ff0030242d0c3bb12ce40541828303cf167493f4793456f0436edd6255c39d ;;
    *) fail "No pinned appimagetool for $(uname -m)" ;;
esac
[[ $(uname -s) == Linux ]] || fail 'appimagetool runs on Linux only'
mkdir -p -- "$1"
tmp=$(mktemp -d)
trap 'rm -rf -- "$tmp"' EXIT
fetch() {
    curl -fsSL --proto '=https' --tlsv1.2 -o "$tmp/$1" "$2"
    local actual
    actual=$(python3 -c 'import hashlib, sys; print(hashlib.sha256(open(sys.argv[1], "rb").read()).hexdigest())' "$tmp/$1")
    [[ $actual == "$3" ]] || fail "$1 digest mismatch: $actual"
}
fetch appimagetool "https://github.com/AppImage/appimagetool/releases/download/$version/appimagetool-$arch.AppImage" "$tool_sha"
fetch runtime "https://github.com/AppImage/type2-runtime/releases/download/continuous/runtime-$arch" "$runtime_sha"
install -m 0755 "$tmp/appimagetool" "$1/appimagetool"
install -m 0644 "$tmp/runtime" "$1/runtime-$arch"
printf '%s\n' "$1/appimagetool"
