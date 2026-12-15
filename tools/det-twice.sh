#!/usr/bin/env bash
# Runs one replay binary twice over regress entries and byte-compares every output (docs/net/replay/REGRESS.md § Determinism).
# usage: tools/det-twice.sh [--keep-runs] <replay> <out-dir> [-j N] [entry…]   (no entries = all; run inside a checkout)
# Prints `DIFF <entry> <file>` per differing output, `JUDGE-ONLY <entry>` when only report.* differ, and a summary; exit 1 if any differ.
# <out-dir>/{a,b}/<entry> keeps only differing entries' run dirs (tools/README.md § A/B run dirs); --keep-runs keeps all.
set -u
[ "${1:-}" = --keep-runs ] && { export DET_KEEP_RUNS=1; shift; }
[ $# -ge 2 ] || { sed -n '3p' "$0" >&2; exit 2; }
bin=$(realpath "$1") out=$2 self=$(realpath "$0"); shift 2
jobs=4
[ "${1:-}" = -j ] && { jobs=$2; shift 2; }
top=$(git rev-parse --show-toplevel) || exit 2
cd "$top" || exit 2
[ -z "${DET_HELD:-}" ] && DET_HELD=1 exec tools/locked.sh gate nice -n 10 "$self" "$bin" "$out" -j "$jobs" "$@"
[ "$jobs" -gt "${LOCK_GATE_JMAX:-$jobs}" ] && jobs=$LOCK_GATE_JMAX
mkdir -p "$out"
# other runs' prunes keep this side's dirs until they are moved (tools/replay/src/regress/lease.rs)
export RSF_REGRESS_LEASE=$$
for side in a b; do
  "$bin" regress run --fresh -j "$jobs" --keep 200 "$@" >"$out/$side.log" 2>&1
  mkdir -p "$out/$side"
  grep -o 'out/regress/[^/ ]*/last-[^ ]*' "$out/$side.log" | while read -r d; do
    e=${d#out/regress/}; e=${e%%/*}
    mv "$d" "$out/$side/$e" && mv "$d.log" "$out/$side/$e.log" 2>/dev/null
  done
done
# report.*, server.log name their own run dir (last-<worktree>-<pid>)
same() { cmp -s "$1" "$2" || cmp -s <(sed -E 's#last-[A-Za-z0-9_.-]+-[0-9]+#last-RUN#g' "$1") <(sed -E 's#last-[A-Za-z0-9_.-]+-[0-9]+#last-RUN#g' "$2"); }
n=0 bad=0 judge=0
for da in "$out"/a/*/; do
  e=$(basename "$da") db=$out/b/$(basename "$da")
  n=$((n + 1))
  [ -d "$db" ] || { echo "MISSING $e b"; bad=$((bad + 1)); continue; }
  hit=0 srv=0
  for f in $( (ls "$da"; ls "$db") | sort -u); do
    same "$da/$f" "$db/$f" || { echo "DIFF $e $f"; hit=1; case $f in report.*) ;; *) srv=1 ;; esac; }
  done
  bad=$((bad + hit))
  # report.* alone: the server's output is identical and the replay's judging of it differs
  [ $hit = 1 ] && [ $srv = 0 ] && { echo "JUDGE-ONLY $e"; judge=$((judge + 1)); }
  [ $hit = 0 ] && [ -z "${DET_KEEP_RUNS:-}" ] && tools/rm-out.sh "${da:?}" "${db:?}" "$out/a/$e.log" "$out/b/$e.log"
done
echo "det-twice: $bad of $n entries differ, $judge in report.* only ($out)"
[ "$bad" -eq 0 ]
