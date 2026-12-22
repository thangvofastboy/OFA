default:
    @just --list

# macOS names a running app after its executable, so run the bundle to stay "Herdr".
run *args:
    #!/usr/bin/env bash
    set -euo pipefail
    if [ "$(uname -s)" != Darwin ]; then
        exec cargo run --locked --release -p ofa --features qa-menu -- {{args}}
    fi
    {{just_executable()}} bundle release qa-menu
    # Open the bundle instead of executing its binary: macOS asks for Local
    # Network access (Bonjour, SSH hosts on the LAN) only for an app it
    # launched, and denies a binary started from a shell without asking.
    # Output still reaches this terminal; Ctrl-C quits the app.
    app="$PWD/target/release/Herdr.app"
    out=/dev/null
    if [ -t 0 ]; then out=$(tty); fi
    env_args=()
    while IFS= read -r variable; do
        env_args+=(--env "$variable")
    done < <(env | grep -E '^(RUST_LOG|RUST_BACKTRACE|HERDR_[A-Z0-9_]*)=' || true)
    trap 'pkill -f "^$app/Contents/MacOS/Herdr" || true' INT TERM
    open -n -W --stdout "$out" --stderr "$out" ${env_args[@]+"${env_args[@]}"} "$app" --args {{args}}

run-debug *args:
    #!/usr/bin/env bash
    set -euo pipefail
    if [ "$(uname -s)" != Darwin ]; then
        exec cargo run --locked -p ofa -- {{args}}
    fi
    {{just_executable()}} bundle debug
    exec target/debug/Herdr.app/Contents/MacOS/Herdr {{args}}

format:
    cargo fmt --all

format-check:
    cargo fmt --all -- --check

# Every feature, then none: a build without an optional feature must not keep
# code only it uses.
lint:
    cargo clippy --locked --workspace --all-targets --all-features -- -D warnings
    cargo clippy --locked --workspace --all-targets --no-default-features -- -D warnings

test:
    cargo test --locked --workspace
    cargo test --locked --workspace --all-features

# Explicit opt-in: launches and cleans up its own isolated daemon only.
test-live binary:
    HERDR_TEST_BINARY="{{binary}}" cargo test --locked -p herdr-client --test live -- --ignored --nocapture

# Opens a real native window; requires an active desktop. Uses an isolated daemon.
test-gui binary:
    HERDR_TEST_BINARY="{{binary}}" cargo test --locked -p ofa --features integration-test --test live_gui -- --ignored --nocapture --test-threads=1

# Explicit opt-in: reads the real code signature and Homebrew records of an
# installed app. Never discovers an installation on its own.
test-update bundle:
    OFA_TEST_BUNDLE="{{bundle}}" cargo test --locked -p ofa updater::install::tests::signing::installed_bundle -- --ignored --nocapture
    OFA_TEST_BUNDLE="{{bundle}}" cargo test --locked -p ofa updater::brew::tests::the_real_cask -- --ignored --nocapture

# Really upgrades the installed app through Homebrew; restart it afterwards.
test-brew-upgrade bundle expected:
    OFA_TEST_BUNDLE="{{bundle}}" OFA_TEST_BREW_EXPECTED="{{expected}}" OFA_TEST_BREW_UPGRADE=1 cargo test --locked -p ofa updater::brew::tests::homebrew_really_installs -- --ignored --nocapture

# Repeat the Linux suite under CPU pressure in a container, where scheduling
# races reproduce that a fast machine hides. Needs Docker; nothing else.
stress-linux iterations="30" cpus="0.5" filter="":
    bash scripts/stress-linux.sh {{iterations}} {{cpus}} {{filter}}

# Native font/glyph regression across repeated frames and sizes; no daemon needed.
test-sidebar:
    cargo test --locked -p ofa --features integration-test --test live_gui native_sidebar -- --ignored --nocapture --test-threads=1

# Native hover/scroll CPU scene budget in milliseconds, calibrated for this machine.
test-perf budget="30":
    cargo build --locked --release -p ofa --features integration-test
    OFA_PERF_P95_MS="{{budget}}" target/release/ofa --performance-test

# Compare UI variants written as GPUI code in `file` (the built-in demo when
# empty) in a native window. "Send to agent" types the notes into the calling
# Herdr pane through the running OFA, else writes `feedback`; `capture` gets
# a PNG of the window once it has drawn. Debug build, no daemon. The process
# left running is the app itself, so its PID is the one to stop.
# See .claude/skills/gpui-mockup.
[positional-arguments]
mockup file="" feedback="" capture="":
    #!/usr/bin/env bash
    set -euo pipefail
    absolute() { case "$1" in ""|/*) printf '%s' "$1" ;; *) printf '%s/%s' {{quote(invocation_directory())}} "$1" ;; esac; }
    file="$(absolute "$1")"
    feedback="$(absolute "$2")"
    capture="$(absolute "$3")"
    OFA_MOCKUP_FILE="$file" cargo build --locked -p ofa --features mockup
    args=(--mockup)
    if [ -n "$feedback" ]; then args+=(--feedback "$feedback"); fi
    if [ -n "$capture" ]; then args+=(--capture "$capture"); fi
    exec target/debug/ofa "${args[@]}"

build-release:
    cargo build --locked --release -p ofa

# Compile and install the release executable into Cargo's bin directory.
[unix]
install:
    cargo install --locked --force --path crates/ofa --bin OFA

# Only installation bypasses the POSIX shell used by the other recipes.
[windows]
[extension(".cmd")]
install:
    #!cmd.exe /c
    cargo install --locked --force --path crates/ofa --bin OFA

# Regenerate circular Linux artwork on any platform (Python standard library).
icons-linux:
    python3 scripts/generate-linux-icons.py

# Regenerate the PNG, .icns and .ico exports on any platform (requires Pillow).
icons-raster:
    python3 scripts/generate-raster-icons.py

# Regenerate all checked-in artwork on macOS (requires brew install librsvg).
icons: icons-linux
    swift scripts/generate-icons.swift

# Local, unsigned GUI-only bundle. Never installs or packages a daemon.
bundle profile="release" features="":
    #!/usr/bin/env bash
    set -euo pipefail
    test "$(uname -s)" = Darwin
    case "{{profile}}" in
        release) flags=--release ;;
        debug) flags= ;;
        *) echo "Unknown profile: {{profile}} (release or debug)" >&2; exit 2 ;;
    esac
    app=target/{{profile}}/Herdr.app
    cargo build --locked $flags --target-dir target -p ofa --features "{{features}}"
    mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
    cp target/{{profile}}/ofa "$app/Contents/MacOS/Herdr"
    cp assets/macos/Info.plist "$app/Contents/Info.plist"
    # LaunchServices and the Dock cache icons by bundle ID, so every worktree
    # build sharing the release ID competed with the installed app's icon.
    plutil -replace CFBundleIdentifier -string io.github.thangvofastboy.ofa.dev "$app/Contents/Info.plist"
    icons=$(python3 scripts/release/build-icon.py macos "$app/Contents/MacOS/Herdr")
    cp "${icons%$'\n'*}" "$app/Contents/Resources/Herdr.icns"
    cp "${icons##*$'\n'}" "$app/Contents/Resources/Assets.car"
    plutil -lint "$app/Contents/Info.plist"
    # The linker's ad-hoc signature names the bare executable and binds no
    # Info.plist, so services that trust the bundle ID refuse the app:
    # notification authorization fails without a prompt. Ad-hoc sign the
    # assembled bundle so its identity is io.github.thangvofastboy.ofa.dev.
    codesign --force --sign - "$app"

# Build the phone app's embedded Tailscale node (android/tailnet) into
# android/app/libs/tailnet.aar with gomobile, ARM64 only. Needs Go on PATH and
# the Android NDK (r28 or later, for 16 KB pages) under ANDROID_HOME or
# android/local.properties' sdk.dir. gomobile is installed into
# target/gomobile at the version android/tailnet/go.mod pins.
android-tailnet:
    #!/usr/bin/env bash
    set -euo pipefail
    command -v go >/dev/null || { echo "Go is not on PATH" >&2; exit 1; }
    sdk="${ANDROID_HOME:-$(sed -n 's/^sdk.dir=//p' android/local.properties 2>/dev/null)}"
    [ -n "$sdk" ] || { echo "Set ANDROID_HOME or sdk.dir in android/local.properties" >&2; exit 1; }
    ndk="${ANDROID_NDK_HOME:-$(ls -d "$sdk"/ndk/* 2>/dev/null | sort -V | tail -1)}"
    [ "${ndk##*/}" \> "28" ] || { echo "Needs Android NDK r28 or later under $sdk/ndk (found: ${ndk:-none})" >&2; exit 1; }
    bin="$PWD/target/gomobile"
    cd android/tailnet
    version=$(go list -m golang.org/x/mobile | cut -d' ' -f2)
    if [ ! -x "$bin/gomobile" ] || [ "$(cat "$bin/version" 2>/dev/null)" != "$version" ]; then
        GOBIN="$bin" go install golang.org/x/mobile/cmd/gomobile golang.org/x/mobile/cmd/gobind
        echo "$version" > "$bin/version"
    fi
    mkdir -p ../app/libs
    PATH="$bin:$PATH" ANDROID_HOME="$sdk" ANDROID_NDK_HOME="$ndk" gomobile bind \
        -target android/arm64 -androidapi 26 -javapkg io.github.thangvofastboy.ofa.gomobile \
        -trimpath -ldflags="-s -w" -o ../app/libs/tailnet.aar .
    echo android/app/libs/tailnet.aar

# Build the phone app's release APK into dist/. Raises the version in
# android/version.properties first (patch and versionCode, by one), so every
# APK installs over the last; pass `bump=false` to rebuild the same version.
apk bump="true": android-tailnet
    #!/usr/bin/env bash
    set -euo pipefail
    if [ "{{bump}}" = "true" ]; then python3 scripts/release/bump-android-version.py; fi
    name=$(sed -n 's/^versionName=//p' android/version.properties)
    (cd android && ./gradlew assembleRelease -q)
    mkdir -p dist
    cp android/app/build/outputs/apk/release/app-release.apk "dist/OFA-Remote-$name-android.apk"
    echo "dist/OFA-Remote-$name-android.apk"

# Build an AppImage from the release executable (Linux; needs desktop-file-utils).
appimage version target="x86_64-unknown-linux-gnu": build-release
    #!/usr/bin/env bash
    set -euo pipefail
    mkdir -p dist
    tools=target/appimage-tools
    test -x "$tools/appimagetool" || bash scripts/release/install-appimagetool.sh "$tools"
    # The generator refuses an existing report, so last build's copy goes first.
    rm -f target/release/THIRD-PARTY-NOTICES.txt
    python3 scripts/release/generate-notices.py target/release/THIRD-PARTY-NOTICES.txt
    bash scripts/release/package-linux.sh "{{version}}" "{{target}}" target/release/ofa dist target/release/THIRD-PARTY-NOTICES.txt
    python3 scripts/release/package-appimage.py "{{version}}" "{{target}}" "dist/Herdr-{{version}}-{{target}}.tar.gz" dist --tools "$tools"

# Build the Windows installer from a release executable (needs NSIS on PATH).
windows-installer version target="x86_64-pc-windows-msvc" binary="target/release/ofa.exe" notices="target/release/THIRD-PARTY-NOTICES.txt":
    python3 scripts/release/package-windows-installer.py "{{version}}" "{{target}}" "{{binary}}" dist "{{notices}}"

# Link the actual optimized application and exercise its CLI without a desktop.
test-build: build-release
    cargo test --locked --release -p ofa --test cli

# Fail on source files over 1,000 lines.
check-file-size:
    bash scripts/check-file-size.sh

# Fail when a `keep-sorted start`/`end` region is out of order.
check-sorted:
    python3 scripts/test_check_sorted.py
    python3 scripts/check-sorted.py

# Sort every `keep-sorted start`/`end` region in place.
sort:
    python3 scripts/check-sorted.py --fix

# Fail when a label wrapped in tr()/trf()/trk() has no Vietnamese translation.
check-i18n:
    python3 scripts/check-i18n.py

test-mockup-wait:
    python3 .claude/skills/gpui-mockup/scripts/test_wait.py

ci: format-check check-file-size check-sorted check-i18n lint test test-mockup-wait

# Tools are listed in scripts/setup-ci.sh; Docker for lint-linux is only checked.
# Install the tools local CI-equivalent runs need, on macOS or Ubuntu.
setup-ci:
    bash scripts/setup-ci.sh

# Cross type-check the Windows target without a Windows machine. This uses the
# GNU target because a Mac or Linux host cannot supply the MSVC C toolchain
# some dependencies build against.
# Needs `rustup target add x86_64-pc-windows-gnu` and mingw-w64
# (`brew install mingw-w64`, or `apt install gcc-mingw-w64-x86-64`).
lint-windows:
    CC_x86_64_pc_windows_gnu=x86_64-w64-mingw32-gcc \
    AR_x86_64_pc_windows_gnu=x86_64-w64-mingw32-ar \
    cargo clippy --locked --workspace --all-targets --all-features \
        --target x86_64-pc-windows-gnu -- -D warnings
    CC_x86_64_pc_windows_gnu=x86_64-w64-mingw32-gcc \
    AR_x86_64_pc_windows_gnu=x86_64-w64-mingw32-ar \
    cargo clippy --locked --workspace --all-targets --no-default-features \
        --target x86_64-pc-windows-gnu -- -D warnings

# Clippy for Linux in Ubuntu 24.04, from any host with Docker.
# A cfg gate that is wrong only on Linux is invisible from macOS, and
# lint-windows only covers Windows. The container runs the host architecture;
# pass a platform, for example linux/amd64 on Apple Silicon, for the other one.
lint-linux platform="":
    bash scripts/lint-linux.sh {{platform}}

# License, advisory, and source checks over the dependency graph.
audit-deps:
    cargo deny check

# Sign published release artifacts with the local GPG key (YubiKey). Not a CI step.
sign-release *args:
    ./scripts/gpg-sign-release.sh {{args}}

# Verify published checksums, Sigstore and provenance; optional local GPG approval.
verify-release *args:
    ./scripts/verify-release.sh {{args}}

# Check commit subjects; the changelog is generated from them.
check-commits base="origin/main":
    python3 scripts/release/check-commit-messages.py range "{{base}}..HEAD"

# Install the hooks, and the merge settings that cut repeated conflict work,
# for this checkout and every worktree of it.
hooks:
    git config core.hooksPath .githooks
    git config rerere.enabled true
    git config rerere.autoupdate true
    git config merge.cargo-lock.name "Cargo.lock: keep one side, then rebuild with Cargo"
    git config merge.cargo-lock.driver "bash scripts/git/merge-cargo-lock.sh %O %A %B"
    @echo "Hooks, rerere, and the Cargo.lock merge driver are configured."

# What changed since the last release tag, straight from git history.
changelog-unreleased:
    git-cliff --config cliff.toml --unreleased

# The whole generated changelog; it is never tracked in git.
changelog:
    git-cliff --config cliff.toml

# Exactly what a release would publish: CHANGELOG.md and RELEASE_NOTES.md.
changelog-release version output:
    bash scripts/release/generate-changelog.sh "{{version}}" "{{output}}"

# Local universal signed/notarized DMG; does not publish anything.
dmg $VERSION:
    bash scripts/release/build-macos.sh "$VERSION"

# Static checks and mocked release tests; does not publish anything.
release-check:
    for script in scripts/*.sh scripts/release/*.sh; do bash -n "$script" || exit; done
    PYTHONDONTWRITEBYTECODE=1 python3 -m unittest discover -s scripts/release/tests -v
    PYTHONDONTWRITEBYTECODE=1 python3 scripts/release/test-release-security.py
    git diff --check
