#!/bin/sh
# Re-replays saved botfarm scenarios against the current rsf-server (no vanilla needed), JOBS at a time.
# usage: [JOBS=4] [OUT=rereplay] [CONSOLE=1] tools/botfarm-replay.sh <run> [s1 s2 …] — default: every s* of out/botfarm/<run>.
# CONSOLE=1 replays with --console (ConsoleMessage replies compared, reported apart).
# Output: out/botfarm/<run>/<s>/$OUT/ + one totals line per scenario. Set CARGO_TARGET_DIR per worktree,
# and OUT per worktree when several replay the same run at once. COLLIDERS=<bin> tries another bake.
# Each replay loads the world (~1-2 GB commit): more than ~4 at once fails to fork on this machine.
if [ "$1" = "--one" ]; then
  dir=$2; s=$3; n=${s#s}; bin=$4; map=$5; out=$6
  mods="$(for i in $(seq 76561190000000000 76561190000000031); do printf '+moderatorid %s ' $i; done)+rsf.maxconnectionsperip 64"
  $bin $dir/$s/tap.jsonl --fast --session all --from-mark start-$n --to-mark end-$n \
    --save $dir/$s/window.sav --server "$mods" ${map:+--map $map} ${COLLIDERS:+--colliders $COLLIDERS} \
    --out $dir/$s/$out ${CONSOLE:+--console} \
    >$dir/$s/$out.log 2>&1
  t=$(grep -A6 '"totals"' $dir/$s/$out/report.json 2>/dev/null | grep -oE '"(actions|differ|kicked)": [0-9]+' | tr -d '"' | tr '\n' ' ')
  c=$(grep -oE '^== console replies: [0-9]+ actions with replies, [0-9]+' $dir/$s/$out/report.txt 2>/dev/null | grep -oE '[0-9]+' | tr '\n' '/')
  printf '%-4s %s%s\n' "$s" "${t:-replay failed (see $dir/$s/$out.log)}" "${c:+ console replied/differ: ${c%/}}"
  exit 0
fi
run=$1; shift
dir=out/botfarm/$run
out=${OUT:-rereplay}
[ -d "$dir" ] || { echo "no $dir"; exit 1; }
cargo build -q --profile sim -p replay || exit 1
bin=${CARGO_TARGET_DIR:-target}/sim/replay.exe
map=$(ls $dir/vanilla-1/*.map 2>/dev/null | head -1)
list=${*:-$(ls -d $dir/s[0-9]* | xargs -n1 basename)}
for s in $list; do rm -f $dir/$s/$out/report.json; done
# Gotcha: each --one re-reads its script; a snapshot keeps a mid-run edit (a merge) out of the batch.
self=$(mktemp); cp "$0" "$self"
printf '%s\n' $list | xargs -P "${JOBS:-4}" -I{} sh "$self" --one "$dir" {} "$bin" "$map" "$out" | sort -V
rm -f "$self"
