#!/usr/bin/env bash
# Emit every fn the server vector suites name into out/emit/rsf-server-vectors (untracked; the previous run is
# replaced), bound by crates/rsf-server/src/emit (research/emit/CORE.md). Then, locally (it includes out/emit):
#   cargo test --profile sim -p rsf-server --features emit --test emit_vectors -- --nocapture
# usage: tools/emit-vectors.sh [<suite dir under data/vectors/server>…]   (none = every suite; the test reads
# the same list from RSF_EMIT_DIRS, space-separated)
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
cd "$root"
if [ $# -gt 0 ]; then dirs=("$@"); else mapfile -t dirs < <(ls data/vectors/server | while read -r d; do [ -d "data/vectors/server/$d" ] && echo "$d"; done); fi
# vectors name a fn without its overload: the one their recorded args fit
declare -A hint=(
  [BasePlayer.HasPlayerFlag]='BasePlayer.HasPlayerFlag(PlayerFlags)'
  [BasePlayer.WaterFactor]='BasePlayer.WaterFactor()'
  [BasePlayer.LifeStoryUpdate]='BasePlayer.LifeStoryUpdate(ref ReadOnly,float)'
  [WaterLevel.Test]='WaterLevel.Test(Vector3,bool,bool,BaseEntity)'
  [SaveRestore.Save]='SaveRestore.Save(string,bool)'
  [RidableHorse.UpdateClients]='RidableHorse.UpdateClients(bool)'
  [BaseCorpse.ResetRemovalTime]='BaseCorpse.ResetRemovalTime(float)'
  [NPCTalking.Server_BeginTalking]='NPCTalking.Server_BeginTalking(BasePlayer)'
  [HarborCraneContainerPickup.ReplenishContainers]='HarborCraneContainerPickup.ReplenishContainers(int)'
  [Ballistics.GetAimToTarget]='Ballistics.GetAimToTarget(Vector3,Vector3,float,float,float,float,ref float)'
  [AutoTurret.IsAuthed]='AutoTurret.IsAuthed(ulong)'
)
fns=()
for f in $(for d in "${dirs[@]}"; do ls "data/vectors/server/$d"; done | grep '\.jsonl$' | sed 's/\.jsonl$//' | sort -u); do
  fns+=("${hint[$f]:-$f}")
done
out=out/emit/rsf-server-vectors
tools/rm-out.sh "$out" out/emit/rsf-server-core
task rsre -- emit 26139947 "${fns[@]}" --bind crates/rsf-server/src/emit --bind-type "crate::emit::bind::EcsCx<'_>" --to "$out" > out/emit/vectors-run.log 2>&1 || { tail -n 20 out/emit/vectors-run.log; exit 1; }
grep -E '^emit:|FAILED|ambiguous|no such' out/emit/vectors-run.log | head -n "${TAIL:-20}"
