#!/bin/sh
# Install a versioned Linux or macOS release without sudo or profile edits.
set -eu
version=0.0.1
base="https://github.com/ersinkoc/OneTool/releases/download/v$version"

die() { printf 'OneTool: %s\n' "$*" >&2; exit 1; }
case ${1-} in
    -h|--help) echo 'Usage: sh install.sh [install-directory [release-directory]]'; exit 0 ;;
esac
[ "$#" -le 2 ] || die 'Run sh install.sh --help for usage.'
case "$(uname -s)-$(uname -m)" in
    Linux-x86_64) asset=onetool-linux-x86_64 ;;
    Linux-aarch64|Linux-arm64) asset=onetool-linux-aarch64 ;;
    Darwin-x86_64) asset=onetool-macos-x86_64 ;;
    Darwin-arm64) asset=onetool-macos-aarch64 ;;
    *) die 'Unsupported platform. See the README for source builds.' ;;
esac

dir=${1:-"$HOME/.local/bin"}
case $dir in /*) ;; *) dir=$PWD/$dir ;; esac
target=$dir/onetool
[ ! -L "$target" ] && { [ ! -e "$target" ] || [ -f "$target" ]; } || die "Not a regular file: $target"
mkdir -p "$dir"
# Stage on the destination filesystem so the final rename is atomic.
stage=$(mktemp -d "$dir/.onetool.XXXXXXXX")
trap 'rm -f "$stage/onetool" "$stage/SHA256SUMS"; rmdir "$stage"' EXIT
trap 'exit 1' HUP INT TERM
file=$stage/onetool
if [ "$#" -eq 2 ]; then
    [ -d "$2" ] || die 'Release directory not found.'
    cat < "$2/SHA256SUMS" > "$stage/SHA256SUMS"
    cat < "$2/$asset" > "$file"
else
    command -v curl >/dev/null || die 'curl is required for downloads.'
    fetch() {
        curl -q --proto '=https' --proto-redir '=https' -fsSL --connect-timeout 10 --max-time 120 --retry 2 -o "$2" "$base/$1"
    }
    fetch SHA256SUMS "$stage/SHA256SUMS"
    fetch "$asset" "$file"
fi
expected=$(awk -v name="$asset" '$2 == name {print $1}' "$stage/SHA256SUMS")
if command -v sha256sum >/dev/null; then
    actual=$(sha256sum < "$file")
else
    actual=$(shasum -a 256 < "$file")
fi
[ "${actual%% *}" = "$expected" ] || die 'SHA-256 mismatch; existing installation unchanged.'
chmod 755 "$file"
result=$("$file" --version) || die 'Binary failed to start. Check the platform requirements in the README.'
[ "$result" = "onetool $version" ] || die 'Unexpected binary version.'
mv -f "$file" "$target"
printf 'Installed %s at %s\n' "$result" "$target"
case :${PATH-}: in
    *:"$dir":*) echo 'Next: onetool login' ;;
    *) printf 'Use the full path above or add %s to PATH.\n' "$dir" ;;
esac
