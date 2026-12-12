#!/usr/bin/env sh
# Replays a vector file through its port (default: the tracked ones). usage: check.sh <rsf-flexbox|rsf-ugui> [vectors.jsonl] [src]
root=$(cd "$(dirname "$0")/../.." && pwd -W 2>/dev/null || pwd)
crate=${1:-rsf-flexbox}
[ -n "$2" ] && export RSF_UI_VECTORS="$2"
[ -n "$3" ] && export RSF_VECTORS="$3"
CARGO_BUILD_RUSTC_WRAPPER=sccache cargo test --manifest-path "$root/Cargo.toml" -q -p "$crate" --test vectors -- --nocapture 2>&1 | grep -E "^error|^  |vectors|SKIPPED|test result|panicked" | cut -c1-240
