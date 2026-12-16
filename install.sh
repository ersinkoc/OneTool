#!/bin/sh
# Install a versioned Linux or macOS release on the current user PATH without sudo.
set -eu
version=0.0.11
base="https://github.com/ersinkoc/OneTool/releases/download/v$version"

die() { printf 'OneTool: %s\n' "$*" >&2; exit 1; }
case ${1-} in
    -h|--help)
        cat <<'HELP'
Usage: sh install.sh [install-directory [release-directory]]

Install OneTool for Linux or macOS (x64 or ARM64) and add it to your PATH. No sudo.
  install-directory  Destination (default: $HOME/.onetool/bin).
  release-directory  Use a local binary and SHA256SUMS instead of GitHub.
  -h, --help         Print help without downloading or installing anything.

Downloads also require gh attestation verify. Local directories must be trusted.
The SHA-256 and version are checked before replacement. Re-run to reinstall.
Next: open a new terminal and run onetool login
HELP
        exit 0 ;;
    -*) die 'Unknown option. Run sh install.sh --help for usage.' ;;
esac
[ "$#" -le 2 ] || die 'Run sh install.sh --help for usage.'
case "$(uname -s)-$(uname -m)" in
    Linux-x86_64) asset=onetool-linux-x86_64 ;;
    Linux-aarch64|Linux-arm64) asset=onetool-linux-aarch64 ;;
    Darwin-x86_64) asset=onetool-macos-x86_64 ;;
    Darwin-arm64) asset=onetool-macos-aarch64 ;;
    *) die 'Unsupported platform. See the README for source builds.' ;;
esac

umask 077
dir=${1:-"${HOME:?Set HOME or specify an install directory}/.onetool/bin"}
case $dir in /*) ;; *) dir=$PWD/$dir ;; esac
case $dir in *:*|*'
'*|*"$(printf '\r')"*) die 'Invalid install directory for PATH.' ;; esac
mkdir -p "$dir"
target=$dir/onetool
[ ! -L "$target" ] && { [ ! -e "$target" ] || [ -f "$target" ]; } || die "Not a regular file: $target"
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
if [ "$#" -ne 2 ]; then
    command -v gh >/dev/null || die 'GitHub CLI (gh) is required to verify downloads.'
    gh attestation verify "$file" --repo ersinkoc/OneTool \
        --signer-workflow ersinkoc/OneTool/.github/workflows/release.yml \
        --source-ref "refs/tags/v$version" --deny-self-hosted-runners ||
        die "Release attestation verification failed; existing installation unchanged. If v$version predates attestations, use its tag-pinned installer from the README."
fi
chmod 755 "$file"
result=$("$file" --version) || die 'Binary failed to start. Check the platform requirements in the README.'
[ "$result" = "onetool $version" ] || die 'Unexpected binary version.'
mv -f "$file" "$target"
# Configure future shells even when this invocation inherited a temporary PATH.
# Move the target to the front, preserving the order of all other entries.
case ${SHELL-} in
    */fish|fish)
        fish_dir=${XDG_CONFIG_HOME:-$HOME/.config}/fish
        mkdir -p "$fish_dir"
        quoted=$(printf '%s' "$dir" | sed -e 's/\\/\\\\/g' -e "s/'/\\\\'/g")
        marker="fish_add_path --path --move --prepend '$quoted' # OneTool"
        block=$marker ;;
    *)
        quoted=$(printf '%s' "$dir" | sed "s/'/'\\\\''/g")
        marker="_onetool_bin='$quoted' # OneTool"
        block=$(printf '%s\n' "$marker"; cat <<'PROFILE'
_onetool_rest=${PATH:+$PATH:}
_onetool_path=$_onetool_bin
while [ -n "$_onetool_rest" ]; do
    _onetool_entry=${_onetool_rest%%:*}
    _onetool_rest=${_onetool_rest#*:}
    if [ "${_onetool_entry%/}" != "${_onetool_bin%/}" ]; then
        _onetool_path=$_onetool_path:$_onetool_entry
    fi
done
export PATH="$_onetool_path"
unset _onetool_bin _onetool_entry _onetool_rest _onetool_path
PROFILE
        ) ;;
esac
add_path() {
    profile=$1
    if [ -e "$profile" ] || [ -L "$profile" ]; then
        [ -f "$profile" ] && [ -r "$profile" ] || die "Cannot read profile: $profile"
        # Only the last installer block wins when switching install directories.
        last=$(awk '/ # OneTool$/ { line = $0 } END { print line }' "$profile")
        if [ "$last" = "$marker" ]; then return; fi
    fi
    printf '\n%s\n' "$block" >> "$profile" || die "Cannot update profile: $profile"
}
case ${SHELL-} in
    */fish|fish) add_path "$fish_dir/config.fish" ;;
    */zsh|zsh) add_path "${ZDOTDIR:-$HOME}/.zshrc" ;;
    */bash|bash)
        add_path "$HOME/.bashrc"
        # Bash login shells read only the first of these files that exists.
        for name in .bash_profile .bash_login .profile; do
            if [ -f "$HOME/$name" ] || [ "$name" = .profile ]; then
                add_path "$HOME/$name"
                break
            fi
        done ;;
    *) add_path "$HOME/.profile" ;;
esac
printf 'Installed %s at %s\n' "$result" "$target"
printf 'Open a new terminal, then run: onetool login\n'
