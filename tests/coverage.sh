#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
exec cargo llvm-cov --locked --workspace --all-targets --all-features -j 1 \
    --show-missing-lines --fail-uncovered-lines 0 -- --test-threads=1
