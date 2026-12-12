#!/usr/bin/env sh
# Replay a tmporacle vector file through crates/rsf-tmp. usage: tmp_test.sh [vectors.jsonl] [NAME=value ...]
root=$(dirname "$0")/../..
[ -n "$1" ] && export RSF_TMP_VECTORS="$1" && shift
for kv in "$@"; do export "$kv"; done
CARGO_BUILD_RUSTC_WRAPPER=sccache CARGO_TARGET_DIR="$root/target-tmp" cargo test -q --manifest-path "$root/Cargo.toml" -p rsf-tmp --test vectors -- --nocapture 2>&1 \
  | grep -v -E "^$|^running|^test |^failures|^note:|^error: test failed|^thread|panicked at" | cut -c1-330 | head -n 40
