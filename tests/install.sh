#!/bin/sh
# Run with one native release asset. No network or account required.
set -eu
installer=$(dirname "$0")/../install.sh
root=$(mktemp -d)
trap 'rm -rf "$root"' EXIT
export HOME="$root/home Ω" SHELL=/bin/bash
unset ZDOTDIR
export XDG_CONFIG_HOME="$root/config Ω" XDG_DATA_HOME="$root/data" XDG_CACHE_HOME="$root/cache"
failed=0
fail() { printf 'FAIL: %s\n' "$1" >&2; failed=1; }
mkdir "$HOME"
dir="$root/test path Ω's bin"
asset=$(basename "$1")
cp "$1" "$root/$asset"
(cd "$root" && shasum -a 256 "$asset" > SHA256SUMS)
sh "$installer" --help > "$root/help"
grep -q 'PATH' "$root/help"
[ ! -e "$HOME/.onetool" ] && [ ! -e "$HOME/.bashrc" ] || exit 1
printf '%s' '# existing profile' > "$HOME/.bashrc"
sh "$installer" '' "$root" > "$root/result"
grep -q 'onetool login' "$root/result"
grep -Fxq '# existing profile' "$HOME/.bashrc"
[ -f "$HOME/.profile" ]
cmp "$1" "$HOME/.onetool/bin/onetool"
cp "$HOME/.bashrc" "$root/before"
sh "$installer" '' "$root"
cmp "$root/before" "$HOME/.bashrc"
(
    original=$PATH
    . "$HOME/.bashrc"
    . "$HOME/.profile"
    . "$HOME/.bashrc"
    [ "$PATH" = "$HOME/.onetool/bin:$original" ]
    [ "$(command -v onetool)" = "$HOME/.onetool/bin/onetool" ]
    [ "$(onetool --version)" = 'onetool 0.7.5' ]
)
export SHELL=/bin/zsh
sh "$installer" "$dir" "$root"
cp "$HOME/.zshrc" "$root/zsh-before"
ln -s "$dir" "$root/alias"
PATH="$PATH:$root/alias" sh "$installer" "$dir" "$root"
cmp "$root/zsh-before" "$HOME/.zshrc"
(
    . "$HOME/.zshrc"
    [ "$(command -v onetool)" = "$dir/onetool" ]
    [ "$(onetool --version)" = 'onetool 0.7.5' ]
)
# A temporary PATH does not prove a future shell will find this installation.
mkdir "$root/old" "$root/fresh"
printf '#!/bin/sh\nexit 42\n' > "$root/old/onetool"
chmod +x "$root/old/onetool"
HOME="$root/fresh" SHELL=/bin/sh PATH="$dir:$PATH" sh "$installer" "$dir" "$root"
if [ ! -f "$root/fresh/.profile" ]; then
    fail 'temporary PATH prevented persistent setup'
else
    PATH="$root/old:$PATH" sh -ec '. "$1"; test "$(command -v onetool)" = "$2/onetool"' sh "$root/fresh/.profile" "$dir"
fi
export EXPECTED_BIN="$dir"
for shell in sh bash zsh; do
    if command -v "$shell" >/dev/null; then
        PATH="$root/old:$dir:$PATH:$dir" "$shell" -ec '
            . "$HOME/.zshrc"; . "$HOME/.zshrc"
            test "$PATH" = "$EXPECTED_BIN:$1"
            test "$(command -v onetool)" = "$EXPECTED_BIN/onetool"
            test "$(onetool --version)" = "onetool 0.7.5"
        ' test "$root/old:$PATH" || fail "$shell: earlier copy wins or duplicate entry"
    fi
done

fish_config="$XDG_CONFIG_HOME/fish/config.fish"
SHELL=/bin/fish sh "$installer" "$dir" "$root"
if [ ! -s "$fish_config" ]; then
    fail 'missing Fish configuration'
else
    cp "$fish_config" "$root/fish-before"
    SHELL=/bin/fish sh "$installer" "$dir" "$root"
    cmp "$fish_config" "$root/fish-before"
    if command -v fish >/dev/null; then
        # Fish decodes the Unicode HOME and XDG paths using its startup locale.
        case $(uname -s) in Darwin) utf8=en_US.UTF-8 ;; *) utf8=C.UTF-8 ;; esac
        LC_ALL=$utf8 PATH="$root/old:$dir:$PATH" fish -c '
            test (command -s onetool) = "$EXPECTED_BIN/onetool"; or exit 1
            test (onetool --version) = "onetool 0.7.5"; or exit 1
            test (count (string match -- "$EXPECTED_BIN" $PATH)) -eq 1
        ' || fail 'Fish did not prefer the installed binary'
    fi
fi

# Switching back to a previously used directory must restore its precedence.
sh "$installer" "$root/second" "$root" >/dev/null
sh "$installer" "$dir" "$root" >/dev/null
sh -ec '. "$HOME/.zshrc"; test "$(command -v onetool)" = "$EXPECTED_BIN/onetool"' || fail 'reinstall did not restore precedence'

mkdir "$root/blocked" "$root/blocked/.profile"
if HOME="$root/blocked" SHELL=sh sh "$installer" "$dir" "$root" > "$root/log" 2>&1; then
    fail 'profile failure was ignored'
fi
if grep -q '^Installed ' "$root/log"; then fail 'reported success before profile update'; fi

# Run the documented bootstrap against a partial transfer, never the network.
bootstrap=$(grep '^sh -c .*releases/latest/download/install.sh' "$(dirname "$installer")/README.md" | tr -d '\r')
[ -n "$bootstrap" ]
printf '%s\n' '#!/bin/sh' 'echo "echo partial-script-ran"' 'exit 18' > "$root/old/curl"
chmod +x "$root/old/curl"
if PATH="$root/old:$PATH" sh -c "$bootstrap" > "$root/log"; then fail 'download error hidden'; fi
if grep -q partial-script-ran "$root/log"; then fail 'partial download executed'; fi
# Exercise the same one-liner with the local script and native release asset.
export FIXTURE="$root" INSTALLER="$installer" ASSET="$asset"
cat > "$root/old/curl" <<'CURL'
#!/bin/sh
set -eu
while [ "$#" -gt 0 ]; do
    case $1 in
        -o) output=$2; shift ;;
        https://github.com/ersinkoc/OneTool/releases/latest/download/install.sh) exec cat "$INSTALLER" ;;
        https://github.com/*/SHA256SUMS) exec cp "$FIXTURE/SHA256SUMS" "$output" ;;
        https://github.com/*/"$ASSET") exec cp "$FIXTURE/$ASSET" "$output" ;;
    esac
    shift
done
exit 1
CURL
cat > "$root/old/gh" <<'GH'
#!/bin/sh
set -eu
[ "$1 $2" = 'attestation verify' ] && cmp "$3" "$FIXTURE/$ASSET" || exit 2
shift 3
[ "$*" = '--repo ersinkoc/OneTool --signer-workflow ersinkoc/OneTool/.github/workflows/release.yml --source-ref refs/tags/v0.7.5 --deny-self-hosted-runners' ] || exit 3
exit "${VERIFY_STATUS:-0}"
GH
chmod +x "$root/old/gh"
if VERIFY_STATUS=1 HOME="$root/quick" PATH="$root/old:$PATH" sh -c "$bootstrap"; then fail 'unsigned release accepted'; fi
[ ! -e "$root/quick/.onetool/bin/onetool" ] || exit 1
HOME="$root/quick" SHELL=/bin/sh PATH="$root/old:$PATH" sh -c "$bootstrap"
HOME="$root/quick" PATH="$root/old:$PATH" sh -ec '. "$HOME/.profile"; test "$(onetool --version)" = "onetool 0.7.5"'
[ "$failed" = 0 ] || exit 1

printf 'damaged' > "$root/$asset"
if SHELL=/bin/sh sh "$installer" "$dir" "$root" 2>"$root/error"; then
    echo 'Corrupt asset accepted' >&2
    exit 1
fi
grep -q 'SHA-256 mismatch' "$root/error"
if grep -Fq 'test path' "$HOME/.profile"; then exit 1; fi
cmp "$1" "$dir/onetool"
[ "$(ls -A "$dir")" = onetool ]
echo 'Unix installer checks passed.'
