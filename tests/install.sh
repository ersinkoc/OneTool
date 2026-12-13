#!/bin/sh
# Run with one native release asset. No network or account required.
set -eu
installer=$(dirname "$0")/../install.sh
root=$(mktemp -d)
trap 'rm -rf "$root"' EXIT
dir="$root/test path Ω"
asset=$(basename "$1")
cp "$1" "$root/$asset"
(cd "$root" && shasum -a 256 "$asset" > SHA256SUMS)
HOME="$root" sh "$installer" --help > "$root/help"
grep -q 'PATH' "$root/help"
[ ! -e "$root/.onetool" ]
HOME="$root" sh "$installer" '' "$root" > "$root/result"
grep -q 'login' "$root/result"
cmp "$1" "$root/.onetool/bin/onetool"
mkdir -p "$dir"
ln -s "$dir" "$root/alias"
if PATH="$PATH:$root/alias" sh "$installer" "$dir" "$root" 2>"$root/error"; then
    echo 'PATH directory accepted' >&2
    exit 1
fi
grep -q 'PATH' "$root/error"
[ ! -e "$dir/onetool" ]
sh "$installer" "$dir" "$root"
sh "$installer" "$dir" "$root"
[ "$("$dir/onetool" --version)" = 'onetool 0.0.3' ]
printf 'damaged' > "$root/$asset"
if sh "$installer" "$dir" "$root" 2>"$root/error"; then
    echo 'Corrupt asset accepted' >&2
    exit 1
fi
grep -q 'SHA-256 mismatch' "$root/error"
cmp "$1" "$dir/onetool"
[ "$(ls -A "$dir")" = onetool ]
echo 'Unix installer checks passed.'
