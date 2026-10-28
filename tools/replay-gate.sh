#!/bin/sh
# Server gate: tests, clippy, the four lockstep corpus replays. Run in the background (minutes).
# usage: tools/replay-gate.sh [TAG] — from a checkout (worktrees: `out` junctioned to the main
# checkout's); reports go to out/replay/gate-TAG-*. Set CARGO_TARGET_DIR per worktree.
tag=${1:-main}
cargo test -q -j 1 -p rsf-server -p replay -p capdiff 2>&1 | grep -E '^test result|FAILED|panicked|^error'
cargo clippy -q -j 1 --no-deps --all-targets -p rsf-server -p replay -p capdiff -- -D warnings 2>&1 | grep -E '^(error|warning)' -A4 | head -30
echo "clippy done"
sum() { grep -E '^(actions:|ForcePosition (ours|vanilla))' | cut -c1-100; }
replay() { cargo run -q -j 1 -p replay -- "$@" --fast 2>&1 | sum; }
mod="+rsf.moderators 76561199362959075"
echo "== 10-24 #1"
replay out/corpus/2026-10-24-vanilla-build-realclient-1/tap.jsonl --out out/replay/gate-$tag-b1
echo "== 10-24 #2"
replay out/corpus/2026-10-24-vanilla-build-realclient-2/tap.jsonl --out out/replay/gate-$tag-b2 --server "$mod"
echo "== m5"
s=out/corpus/2026-10-27-vanilla-m5-realclient-1
replay $s/tap.jsonl --out out/replay/gate-$tag-m5 --server "$mod" --server-log $s/server.log
echo "== gather"
replay out/corpus/2026-10-19-vanilla-gather-realclient/tap.jsonl --out out/replay/gate-$tag-gather \
  --map out/m2/proceduralmap.1000.12345.289.map --save out/m2/proceduralmap.1000.12345.289.sav \
  --truth out/truth/25675327 --names out/truth/25675327/stringpool.json \
  --colliders out/physics/25675327/colliders.bin --server "+rsf.building out/building/25675327/placement.json" --life all
