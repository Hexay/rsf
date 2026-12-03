#!/bin/sh
# Server gate: the four lockstep corpus replays (in parallel), tests, clippy, then the pinned
# regression set (`replay regress run`). ~1.5 min warm.
# usage: tools/replay-gate.sh [TAG] — from a checkout (worktrees: `out` junctioned to the main
# checkout's); reports go to out/replay/gate-TAG-*. Set CARGO_TARGET_DIR per worktree.
# REPLAYS_ONLY=1 skips tests and clippy. NO_REGRESS=1 skips the regression set.
# DETERMINISM=1 adds tools/determinism-check.sh after.
# A replay whose data is absent (out/corpus, 25675327's: docs/corpus/CORPUS.md § Data for the full gate) is skipped.
tag=${1:-main}
cargo build -q --profile sim -p replay || exit 1
bin=${CARGO_TARGET_DIR:-target}/sim/replay
[ -x "$bin" ] || bin=$bin.exe
log=out/replay/gate-$tag
mkdir -p out/replay
mod="+moderatorid 76561199362959075"
s=out/corpus/2026-10-27-vanilla-m5-realclient-1
g=out/corpus/2026-10-19-vanilla-gather-realclient
ran=""
# have NAME FILE…: true when every file exists, else a skip line.
have() {
  n=$1; shift
  for f in "$@"; do
    [ -e "$f" ] || { echo "== $n skipped: no $f"; return 1; }
  done
  ran="$ran $n"
}
# COLLIDERS=<bin> tries another 26139947 bake.
c=${COLLIDERS:+--colliders $COLLIDERS}
b1=out/corpus/2026-10-24-vanilla-build-realclient-1/tap.jsonl
b2=out/corpus/2026-10-24-vanilla-build-realclient-2/tap.jsonl
have b1 $b1 && { $bin $b1 --out $log-b1 $c --fast >$log-b1.txt 2>&1 & }
have b2 $b2 && { $bin $b2 --out $log-b2 --server "$mod" $c --fast >$log-b2.txt 2>&1 & }
have m5 $s/tap.jsonl $s/server.log && { $bin $s/tap.jsonl --out $log-m5 --server "$mod" --server-log $s/server.log $c --fast >$log-m5.txt 2>&1 & }
have gather $g/tap.jsonl out/m2/proceduralmap.1000.12345.289.map out/m2/proceduralmap.1000.12345.289.sav \
  out/truth/25675327/stringpool.json out/physics/25675327/colliders.bin out/building/25675327/placement.json &&
  { $bin $g/tap.jsonl --out $log-gather \
  --map out/m2/proceduralmap.1000.12345.289.map --save out/m2/proceduralmap.1000.12345.289.sav \
  --truth out/truth/25675327 --names out/truth/25675327/stringpool.json \
  --colliders out/physics/25675327/colliders.bin --server "+rsf.building out/building/25675327/placement.json" \
  --life all --fast >$log-gather.txt 2>&1 & }
if [ -z "$REPLAYS_ONLY" ]; then
  cargo test -q --profile sim --no-default-features -p rsf-server -p replay -p capdiff 2>&1 | grep -E '^test result|FAILED|panicked|^error'
  cargo clippy -q --no-deps --all-targets -p rsf-server -p replay -p capdiff -- -D warnings 2>&1 | grep -E '^(error|warning)' -A4 | head -30
  echo "clippy done"
fi
wait
for r in $ran; do
  echo "== $r"
  grep -E '^(actions:|ForcePosition (ours|vanilla))|panicked|^Error' $log-$r.txt | cut -c1-100
done
# After the corpus replays, not beside them: its -j 4 windows on top would crowd the memory cap.
[ -n "$NO_REGRESS" ] || { echo "== regress"; $bin regress run; }
[ -z "$DETERMINISM" ] || sh tools/determinism-check.sh "$tag"
