#!/bin/sh
# Server gate: the four lockstep corpus replays (in parallel), tests, clippy. ~1.5 min warm.
# usage: tools/replay-gate.sh [TAG] — from a checkout (worktrees: `out` junctioned to the main
# checkout's); reports go to out/replay/gate-TAG-*. Set CARGO_TARGET_DIR per worktree.
# REPLAYS_ONLY=1 skips tests and clippy. DETERMINISM=1 adds tools/determinism-check.sh after.
tag=${1:-main}
cargo build -q --profile sim -p replay || exit 1
bin=${CARGO_TARGET_DIR:-target}/sim/replay
[ -x "$bin" ] || bin=$bin.exe
log=out/replay/gate-$tag
mkdir -p out/replay
mod="+moderatorid 76561199362959075"
s=out/corpus/2026-10-27-vanilla-m5-realclient-1
# COLLIDERS=<bin> tries another 26139947 bake.
c=${COLLIDERS:+--colliders $COLLIDERS}
$bin out/corpus/2026-10-24-vanilla-build-realclient-1/tap.jsonl --out $log-b1 $c --fast >$log-b1.txt 2>&1 &
$bin out/corpus/2026-10-24-vanilla-build-realclient-2/tap.jsonl --out $log-b2 --server "$mod" $c --fast >$log-b2.txt 2>&1 &
$bin $s/tap.jsonl --out $log-m5 --server "$mod" --server-log $s/server.log $c --fast >$log-m5.txt 2>&1 &
$bin out/corpus/2026-10-19-vanilla-gather-realclient/tap.jsonl --out $log-gather \
  --map out/m2/proceduralmap.1000.12345.289.map --save out/m2/proceduralmap.1000.12345.289.sav \
  --truth out/truth/25675327 --names out/truth/25675327/stringpool.json \
  --colliders out/physics/25675327/colliders.bin --server "+rsf.building out/building/25675327/placement.json" \
  --life all --fast >$log-gather.txt 2>&1 &
if [ -z "$REPLAYS_ONLY" ]; then
  cargo test -q --profile sim -p rsf-server -p replay -p capdiff 2>&1 | grep -E '^test result|FAILED|panicked|^error'
  cargo clippy -q --no-deps --all-targets -p rsf-server -p replay -p capdiff -- -D warnings 2>&1 | grep -E '^(error|warning)' -A4 | head -30
  echo "clippy done"
fi
wait
for r in b1 b2 m5 gather; do
  echo "== $r"
  grep -E '^(actions:|ForcePosition (ours|vanilla))|panicked|^Error' $log-$r.txt | cut -c1-100
done
[ -z "$DETERMINISM" ] || sh tools/determinism-check.sh "$tag"
