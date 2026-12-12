#!/usr/bin/env bash
# Regenerate crates/rsf-server/src/emit/generated/ (committed, never hand-edited; research/emit/DESIGN.md § Committed):
# every fn the data/vectors/server suites name, plus every `/// port:` tag in src/emit/live/ (the emitted fns ported
# code calls), bound by crates/rsf-server/src/emit/bind. Report: out/emit/gen-report.json; log: out/emit/gen-run.log.
# Then: cargo check -p rsf-server; vectors: cargo test --profile sim -p rsf-server --features emit --test emit_vectors
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
cd "$root"
gen=crates/rsf-server/src/emit/generated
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
# EMIT_EXTRA: more vector dirs (space-separated, e.g. out/autoprobe/vec-er) whose fns join the
# tracked extra list, so a regen without those (untracked) dirs keeps them
extra_list=data/emit/extra-fns.txt
mkdir -p "$(dirname "$extra_list")"
touch "$extra_list"
for d in ${EMIT_EXTRA:-}; do ls "$d"/*.jsonl | xargs -n1 basename | sed 's/\.jsonl$//'; done | cat - "$extra_list" | sort -u > "$extra_list.tmp"
mv "$extra_list.tmp" "$extra_list"
for f in $( (ls data/vectors/server/*/*.jsonl | xargs -n1 basename | sed 's/\.jsonl$//'; cat "$extra_list") | sort -u); do
  fns+=("${hint[$f]:-$f}")
done
mapfile -t live < <(grep -rhoP '^\s*/// port: \K[A-Za-z0-9_.`<>]+(\([^)]*\))?' crates/rsf-server/src/emit/live | sort -u)
fns+=("${live[@]}")
tmp=out/emit/gen-tmp
tools/rm-out.sh "$tmp"
task rsre -- emit 26139947 "${fns[@]}" --bind crates/rsf-server/src/emit/bind --bind-type "crate::emit::bind::EcsCx<'_>" --to "$tmp" > out/emit/gen-run.log 2>&1 || { tail -n 20 out/emit/gen-run.log; exit 1; }
grep -E '^emit:|FAILED|ambiguous|no such' out/emit/gen-run.log | awk -v n="${TAIL:-20}" 'NR <= n'
mkdir -p "$gen"
for f in traits emitted defaults field_bind hand_fields proto_bind table; do cp "$tmp/$f.rs" "$gen/$f.rs"; done
cp "$tmp/report.json" out/emit/gen-report.json
tools/rm-out.sh "$tmp"
echo "live: ${#live[@]} fns; $(git status --short -- "$gen" | wc -l) generated files changed"
