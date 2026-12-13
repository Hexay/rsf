#!/usr/bin/env sh
# Prefab vectors in one go: rsf-uiload exports a sample of the install's UI prefabs as scenarios, the install's
# DLLs run them (uioracle), the loader replays them. usage: prefab.sh [count] [stem]   (count 0 = every prefab that fits)
# → out/uiload/<stem>-s.jsonl (scenarios), <stem>-v.jsonl (vectors), <stem>-run.log (what the oracle dropped, and why).
set -e
dir=$(dirname "$0")
root=$(cd "$dir/../.." && pwd -W 2>/dev/null || pwd)
out=$root/out/uiload
stem=${2:-prefab}
mkdir -p "$out"
export CARGO_BUILD_RUSTC_WRAPPER=${CARGO_BUILD_RUSTC_WRAPPER:-sccache}
cargo run --manifest-path "$root/Cargo.toml" -q --profile iter -p rsf-uiload --bin uiprefab -- export "$out/$stem-s.jsonl" --count "${1:-60}"
sh "$dir/run.sh" run "$out/$stem-s.jsonl" --out "$out/$stem-v.jsonl" > "$out/$stem-run.log" 2>&1 || { tail -n 5 "$out/$stem-run.log"; exit 1; }
echo "dropped by the oracle: $(grep -c '(dropped)' "$out/$stem-run.log") (see $out/$stem-run.log)"
tail -n 1 "$out/$stem-run.log"
RSF_UI_PREFAB_VECTORS="$out/$stem-v.jsonl" cargo test --manifest-path "$root/Cargo.toml" -q --profile iter -p rsf-uiload --test vectors -- --nocapture 2>&1 |
  grep -E "^error|^  |vectors|SKIPPED|test result|panicked" | cut -c1-400
