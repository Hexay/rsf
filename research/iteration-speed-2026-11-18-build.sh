#!/usr/bin/env bash
# Times the agent inner build loop in a scratch worktree: cold sim build, then a one-file rsf-server
# edit → build (replay) → test --no-run (fixgate's package set). Prints one line per step.
# usage: research/iteration-speed-2026-11-18-build.sh <scratch-worktree> <file-in-rsf-server> <outdir>
set -uo pipefail
wt=$1 file=$2 out=$3
mkdir -p "$out"
pk="-p rsf-server -p replay -p rsf-physics -p porttags -p rsf-ai -p rsf-npc -p rsf-nav -p rsf-vehicle -p rsf-plugins -p rsf-deploy -p rsf-farm"
cd "$wt" || exit 2
step() {
  local name=$1; shift
  local t0=$(date +%s.%N)
  nice -n 10 "$@" >"$out/$name.log" 2>&1; local rc=$?
  printf '%-22s rc=%d %7.1fs  rebuilt=%s\n' "$name" $rc "$(echo "$(date +%s.%N) - $t0" | bc)" \
    "$(grep -c '^\s*Compiling' "$out/$name.log")"
}
# sccache stats are server-wide (other sessions build too): diff, don't zero
sccache --show-stats >"$out/sccache-before.txt"
step cold-build cargo build -j 4 --profile sim -p replay --timings
sccache --show-stats >"$out/sccache-after.txt"
step cold-test-build cargo test -j 4 --profile sim $pk --no-run
for i in 1 2; do
  printf '\n// speedmeas %s\n' "$i" >>"$file"
  step edit$i-build cargo build -j 4 --profile sim -p replay --timings
  step edit$i-test-build cargo test -j 4 --profile sim $pk --no-run
done
step noop-build cargo build -j 4 --profile sim -p replay
cp target/cargo-timings/cargo-timing.html "$out/" 2>/dev/null
echo done
