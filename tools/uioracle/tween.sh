#!/usr/bin/env sh
# The LeanTween suites against a vector file each (default: the tracked ones).
# usage: tween.sh [ease.jsonl|-] [tween.jsonl|-] [writes-tween.jsonl|-] [src]
# CARGO_TARGET_DIR is the caller's.
root=$(cd "$(dirname "$0")/../.." && pwd -W 2>/dev/null || pwd)
[ -n "$1" ] && [ "$1" != - ] && export RSF_UI_VECTORS="$1"
[ -n "$2" ] && [ "$2" != - ] && export RSF_UI_TWEEN_VECTORS="$2"
[ -n "$3" ] && [ "$3" != - ] && export RSF_UI_WRITES_TWEEN_VECTORS="$3"
[ -n "$4" ] && export RSF_VECTORS="$4"
keep='^error|^warning: unus|^  |vectors:|panicked|-->'
CARGO_BUILD_RUSTC_WRAPPER=sccache cargo test --manifest-path "$root/Cargo.toml" --profile iter -q -p rsf-leantween --test vectors -- --nocapture 2>&1 | grep -E "$keep" | cut -c1-260
CARGO_BUILD_RUSTC_WRAPPER=sccache cargo test --manifest-path "$root/Cargo.toml" --profile iter -q -p rsf-ugui --test vectors -- --nocapture tween_vectors 2>&1 | grep -E "$keep" | cut -c1-260
