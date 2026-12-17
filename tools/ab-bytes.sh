#!/usr/bin/env bash
# Byte-compare two replay binaries over regress entries: for a change that must move no byte, e.g. a perf change or a
# query reshape, whose in-frame reorders a regress PASS misses (docs/net/replay/REGRESS.md § Byte compare).
# usage: [AB_J=7] tools/ab-bytes.sh <replay-A> <replay-B> <entry>…   (in a checkout; binaries from tools/replay-at.sh <sha>)
#        tools/ab-bytes.sh --baseline <dir> <replay-B> <entry>…   A = a master baseline (tools/baseline.sh): only B runs
# Each side that runs replays once under the gate lock, timeouts once more at -j 2. Prints `same|DIFF|ERROR <entry>[: files]`;
# results in out/ab-runs/<stamp>/ (<side>.regress.txt), run dirs kept for DIFF entries only. Exit 0 when every entry is
# the same, 1 when not, 2 when nothing was compared.
# Not compared: report.json (paths, timings), coverage.json, probe.fns.json, and source positions: randlog "at",
# det-spawns "site" line numbers and "callers".
set -uo pipefail
bl=
[ "${1:-}" = --baseline ] && { bl=$(realpath -e "$2") && [ -d "$bl/sums" ] || { echo "ab-bytes: $2 is no baseline" >&2; exit 2; }; shift 2; }
nbin=$([ -n "$bl" ] && echo 1 || echo 2)
[ $# -gt "$nbin" ] || { sed -n '4,5p' "$0" >&2; exit 2; }
if [ -n "$bl" ]; then a=; b=$(realpath -e "$1") || exit 2
else a=$(realpath -e "$1") && b=$(realpath -e "$2") || exit 2; fi
shift "$nbin"
top=$(git rev-parse --show-toplevel) || exit 2
cd "$top" || exit 2
. tools/rundir-lib.sh
out=out/ab-runs/$(date +%Y%m%d-%H%M%S)-$$
mkdir -p "$out" || exit 2

# run <side> <binary> <entry>…: replay, then each entry's sums; the run dirs move out of regress's own pruning
run() {
  local s=$1 bin=$2 e d; shift 2
  mkdir -p "$out/$s"
  LOCK_ENTRIES=$# tools/locked.sh gate "$bin" regress run --fresh -j "${AB_J:-7}" "$@" >"$out/$s.regress.txt" 2>&1
  rerun_timeouts "$bin" "$out/$s.regress.txt" --fresh
  for e in "$@"; do
    d=$(last_run_dir "$e" "$out/$s.regress.txt")
    [ -n "$d" ] && [ -d "$d" ] || continue
    cp -r --reflink=auto "$d" "$out/$s/$e" && run_sums "$out/$s/$e" | sort >"$out/$s/$e.sums"
  done
}
if [ -n "$bl" ]; then
  asums=$bl/sums
  echo "a = baseline $bl ($(cat "$bl/commit"))" >"$out/a.regress.txt"
else
  run a "$a" "$@"
  asums=$out/a
fi
run b "$b" "$@"

bad=0 compared=0
for e in "$@"; do
  if [ ! -s "$asums/$e.sums" ] || [ ! -s "$out/b/$e.sums" ]; then
    miss=$([ -s "$asums/$e.sums" ] || echo "${bl:-$out/a.regress.txt}"; [ -s "$out/b/$e.sums" ] || echo "$out/b.regress.txt")
    echo "ERROR $e: no output ($(paste -sd' ' <<<"$miss"))"
    bad=1
    continue
  fi
  compared=$((compared + 1))
  files=$(diff "$asums/$e.sums" "$out/b/$e.sums" | awk '/^[<>]/ { print $2 }' | sort -u | paste -sd' ')
  if [ -z "$files" ]; then
    echo "same $e"
    tools/rm-out.sh "$out/b/$e" $([ -n "$bl" ] || echo "$out/a/$e")
  else
    echo "DIFF $e: $files"
    bad=1
  fi
done | tee "$out/summary.txt"
compared=$(grep -cE '^(same|DIFF) ' "$out/summary.txt")
[ "$compared" -gt 0 ] || { echo "ab-bytes: nothing compared ($out)" >&2; exit 2; }
echo "ab-bytes: $(grep -c '^DIFF ' "$out/summary.txt") DIFF, $(grep -c '^ERROR ' "$out/summary.txt") ERROR of $# ($out)"
! grep -qE '^(DIFF|ERROR) ' "$out/summary.txt"
