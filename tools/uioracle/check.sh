#!/usr/bin/env sh
# Replays a vector file through crates/rsf-flexbox (default: the tracked one). usage: check.sh [vectors.jsonl] [src]
root=$(cd "$(dirname "$0")/../.." && pwd -W 2>/dev/null || pwd)
[ -n "$1" ] && export RSF_UI_VECTORS="$1"
[ -n "$2" ] && export RSF_VECTORS="$2"
cargo test --manifest-path "$root/Cargo.toml" -q -p rsf-flexbox --test vectors -- --nocapture 2>&1 | grep -E "^error|^  |flexbox vectors|SKIPPED|test result|panicked" | cut -c1-240
