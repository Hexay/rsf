#!/bin/sh
# Re-replays saved botfarm scenarios against the current rsf-server (no vanilla needed), JOBS at a time,
# with the flags botfarm's own replay used (replay.rs `command`): probes, end save, colliders, moderators.
# usage: [JOBS=2] [OUT=rereplay] [CONSOLE=1] [PROBES=data/probes.auto.toml|none] [BIN=<replay>] tools/botfarm-replay.sh <run> [s1 s2 …]
# Default: every s* of out/botfarm/<run> that still has its tap.jsonl. Output: out/botfarm/<run>/<s>/$OUT/
# + one totals line per scenario; then `botfarm triage <run> --replay-dir $OUT`. Builds under the build
# lock, replays under the gate lock (tools/locked.sh, re-entrant). COLLIDERS=<bin> tries another bake.
# REPLAY_TIMEOUT=<s> (default 900, botfarm's --replay-timeout) kills a hung replay.
if [ "$1" = "--one" ]; then
  dir=$2; s=$3; n=${s#s}; bin=$4; map=$5; out=$6
  ids=$(python3 -I -c 'import json,sys; print(" ".join(sorted({str(c["userid"]) for c in json.load(open(sys.argv[1]))["connections"]})))' \
    $dir/$s/replay/report.json 2>/dev/null)
  [ -n "$ids" ] || ids=$(seq 76561190000000000 76561190000000031)
  mods="$(for i in $ids; do printf '+moderatorid %s ' $i; done)+rsf.maxconnectionsperip 64"
  probes=${PROBES:-data/probes.auto.toml}
  [ "$probes" = none ] || [ ! -f $dir/$s/probe.jsonl ] && probes=
  end=; [ -f $dir/$s/window.end.sav ] && end=$dir/$s/window.end.sav
  timeout -k 10 "${REPLAY_TIMEOUT:-900}" $bin $dir/$s/tap.jsonl --fast --session all --from-mark start-$n --to-mark end-$n \
    --save $dir/$s/window.sav ${end:+--save-end $end} --server "$mods" ${map:+--map $map} \
    --colliders ${COLLIDERS:-out/physics/26139947/colliders5.bin} ${probes:+--probes $probes} \
    --out $dir/$s/$out ${CONSOLE:+--console} \
    >$dir/$s/$out.log 2>&1
  t=$(python3 -I -c 'import json,sys; t=json.load(open(sys.argv[1]))["totals"]; print(" ".join(f"{k}: {t[k]}" for k in ("actions","differ","kicked")))' \
    $dir/$s/$out/report.json 2>/dev/null)
  c=$(grep -oE '^== console replies: [0-9]+ actions with replies, [0-9]+' $dir/$s/$out/report.txt 2>/dev/null | grep -oE '[0-9]+' | tr '\n' '/')
  printf '%-4s %s%s\n' "$s" "${t:-replay failed (see $dir/$s/$out.log)}" "${c:+ console replied/differ: ${c%/}}"
  exit 0
fi
run=$1; shift
dir=out/botfarm/$run
out=${OUT:-rereplay}
[ -d "$dir" ] || { echo "no $dir"; exit 1; }
target=${CARGO_TARGET_DIR:-target}
if [ -z "$BIN" ]; then
  "$(dirname "$0")/locked.sh" build cargo build -q -j 4 --profile sim -p replay || exit 1
  BIN=$target/sim/replay
fi
map=$(ls $dir/vanilla-1/*.map 2>/dev/null | head -1)
list=${*:-$(for d in $dir/s[0-9]*; do [ -f $d/tap.jsonl ] && basename $d; done)}
for s in $list; do rm -f $dir/$s/$out/report.json; done
printf '%s\n' $list | LOCK_ENTRIES=$(echo $list | wc -w) "$(dirname "$0")/locked.sh" gate xargs -P "${JOBS:-2}" -I{} sh "$0" --one "$dir" {} "$BIN" "$map" "$out" | sort -V
