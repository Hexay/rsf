#!/usr/bin/env bash
# Emit every fn of the core vector sets (research/emit/CORE.md) into out/emit/rsf-server-core (untracked;
# the previous run is replaced), bound by crates/rsf-server/src/emit. Then:
#   cargo test -p rsf-server --features emit --test emit_vectors -- --nocapture
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
cd "$root"
dirs=(core-entity core-entity2 core-entity3 core-bag core-player core-player2 core-player3)
# vectors name a fn without its overload: the one their args fit
declare -A hint=([BasePlayer.HasPlayerFlag]='BasePlayer.HasPlayerFlag(PlayerFlags)' [BasePlayer.WaterFactor]='BasePlayer.WaterFactor()')
fns=()
for f in $(for d in "${dirs[@]}"; do ls "data/vectors/server/$d"; done | grep '\.jsonl$' | sed 's/\.jsonl$//' | sort -u); do
  fns+=("${hint[$f]:-$f}")
done
rm -rf out/emit/rsf-server-core
task rsre -- emit 26139947 "${fns[@]}" --bind crates/rsf-server/src/emit --bind-type "crate::emit::bind::EcsCx<'_>" --to out/emit/rsf-server-core > out/emit/core-run.log 2>&1 || { tail -n 20 out/emit/core-run.log; exit 1; }
grep -E '^emit:|FAILED|bound T_Base|ambiguous|no such' out/emit/core-run.log | head -n "${TAIL:-20}"
