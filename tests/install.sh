#!/bin/sh
# Run with one native release asset. No network or account required.
set -eu
installer=$(dirname "$0")/../install.sh
root=$(mktemp -d)
trap 'rm -rf "$root"' EXIT
export HOME="$root/home Ω" SHELL=/bin/bash
unset ZDOTDIR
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
    [ "$(onetool --version)" = 'onetool 0.0.3' ]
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
    [ "$(onetool --version)" = 'onetool 0.0.3' ]
)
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
