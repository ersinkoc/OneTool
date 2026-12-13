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
sh "$installer" "$dir" "$root"
sh "$installer" "$dir" "$root"
[ "$("$dir/onetool" --version)" = 'onetool 0.0.1' ]
printf 'damaged' > "$root/$asset"
if sh "$installer" "$dir" "$root" 2>"$root/error"; then
    echo 'Corrupt asset accepted' >&2
    exit 1
fi
grep -q 'SHA-256 mismatch' "$root/error"
cmp "$1" "$dir/onetool"
[ "$(ls -A "$dir")" = onetool ]
echo 'Unix installer checks passed.'
