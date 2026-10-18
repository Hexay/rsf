#!/usr/bin/env bash
# A/B rule experiments over oracle traces (acacia tools/physics/hyp.sh):
#   tools/antihack/hyp.sh "<traces or empty for the committed set>" "HYP_X=1" ["AH_CONVAR_noclip_margin=0.2" ...]
# Prints each trace's mismatch total for the base run and per env setting. A candidate must lower
# a trace without raising any; see docs/antihack/ANTIHACK.md.
set -euo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd)
cargo build -q -j 2 -p rsf-antihack --bin ah-replay --manifest-path "$root/Cargo.toml"
bin="$root/target/debug/ah-replay.exe"
[ -x "$bin" ] || bin="$root/target/debug/ah-replay"
traces=${1:-}
shift || true
[ -z "$traces" ] && traces=$(ls "$root"/crates/rsf-antihack/tests/traces/*.jsonl.gz)
total() { sed -n '1s/.* agree ([0-9.]*%), \([0-9]*\) mismatches total.*/\1/p'; }
for t in $traces; do
  line="$(basename "$t"): base=$("$bin" "$t" | total)"
  for e in "$@"; do
    # shellcheck disable=SC2086
    line="$line $e=$(env $e "$bin" "$t" | total)"
  done
  echo "$line"
done
