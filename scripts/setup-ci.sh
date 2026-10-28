#!/usr/bin/env bash
# Install what `just ci release-check check-commits test-build audit-deps
# lint-windows` needs on a developer machine. There is no CI: these local runs
# are the checks. macOS uses Homebrew; Linux uses apt (Ubuntu 24.04) and
# falls back to Cargo or a pinned, checksum-verified download where apt has no
# package. Safe to rerun: installed tools are kept, missing ones are added.
#
# Docker, for `just lint-linux`, is only checked: installing a container
# runtime is the developer's choice.
set -euo pipefail

fail() { printf '%s\n' "$*" >&2; exit 1; }
have() { command -v "$1" >/dev/null 2>&1; }

root=$(git rev-parse --show-toplevel)
tools=${OFA_CI_TOOLS:-${XDG_DATA_HOME:-$HOME/.local/share}/ofa/ci-tools}
git_cliff_version=2.12.0 # The changelog generator release notes are made with.
# Tools pinned into $tools count as installed even before the developer adds
# the directory to PATH, so reruns never download them again.
user_path=$PATH
export PATH="$tools/bin:$PATH"

have rustup || fail 'rustup is required: https://rustup.rs'
# The pinned toolchain from rust-toolchain.toml, plus the
# GNU target that `just lint-windows` cross-checks. Cargo installs below need it.
(cd "$root" && rustup toolchain install && rustup target add x86_64-pc-windows-gnu)

case "$(uname -s)" in
    Darwin)
        have brew || fail 'Homebrew is required: https://brew.sh'
        packages=()
        have cargo-deny || packages+=(cargo-deny)
        have git-cliff || packages+=(git-cliff)
        have jq || packages+=(jq)
        have x86_64-w64-mingw32-gcc || packages+=(mingw-w64)
        # Apple's /usr/bin/python3 is 3.9; the release script tests need 3.11+.
        python3 -c 'import sys; sys.exit(sys.version_info < (3, 11))' 2>/dev/null || packages+=(python)
        if ((${#packages[@]})); then
            brew install "${packages[@]}"
            # Forget the python3 resolved by the version check above.
            hash -r
        fi
        ;;
    Linux)
        bash "$root/scripts/install-linux-deps.sh"
        if [[ $EUID -eq 0 ]]; then sudo=(); else sudo=(sudo); fi
        "${sudo[@]}" apt-get install --no-install-recommends -y gcc-mingw-w64-x86-64 rsync curl
        have cargo-deny || cargo install --locked cargo-deny
        have git-cliff || cargo install --locked git-cliff --version "$git_cliff_version"
        ;;
    *)
        # Format, lint and tests on Windows need nothing beyond the pinned
        # toolchain.
        fail "Unsupported host $(uname -s); on Windows, rustup show is all the checks need"
        ;;
esac

# Lets the release script tests build real Linux packages. The
# installer owns the pin, so read the version from it rather than repeat it.
nfpm=$tools/bin/nfpm
nfpm_version=$(sed -n 's/^version=//p' "$root/scripts/release/install-nfpm.sh")
if ! { [[ -x $nfpm ]] && "$nfpm" --version 2>/dev/null | grep -F "$nfpm_version" >/dev/null; }; then
    nfpm=$(bash "$root/scripts/release/install-nfpm.sh" "$tools/bin")
fi

missing=()
for tool in cargo cargo-deny git-cliff jq x86_64-w64-mingw32-gcc; do
    have "$tool" || missing+=("$tool")
done
python3 -c 'import sys; sys.exit(sys.version_info < (3, 11))' || missing+=('python3 >= 3.11 first on PATH')
have docker || printf 'note: docker not found; `just lint-linux` needs it\n' >&2

# %q keeps the printed commands correct for paths with spaces or quotes.
if [[ $(uname -s) == Linux && ":$user_path:" != *":$tools/bin:"* ]]; then
    printf 'Add the pinned tools to PATH:\n  export PATH=%q:"$PATH"\n' "$tools/bin"
fi
printf 'To build real .deb/.rpm/Arch packages in `just release-check`:\n  export OFA_TEST_NFPM=%q\n' "$nfpm"
((${#missing[@]} == 0)) || fail "Still missing: ${missing[*]}"
echo 'Check tools ready.'
