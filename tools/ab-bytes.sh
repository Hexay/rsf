#!/usr/bin/env bash
# Byte-compare two replay binaries over regress entries: for a change that must move no byte, e.g. a perf change or a
# query reshape, whose in-frame reorders a regress PASS misses (docs/net/replay/REGRESS.md § Byte compare).
# usage: [AB_J=7] tools/ab-bytes.sh <replay-A> <replay-B> <entry>…   (in a checkout; binaries from tools/replay-at.sh <sha>)
# Each side replays once under the gate lock. Prints `same|DIFF|ERROR <entry>[: files]`; results in out/ab-runs/<stamp>/,
# run dirs kept for DIFF entries only. Exit 0 when every entry is the same, 1 when not, 2 when nothing was compared.
# Not compared: report.json (paths, timings), coverage.json, probe.fns.json, and source positions: randlog "at",
# det-spawns "site" line numbers and "callers".
set -uo pipefail
[ $# -ge 3 ] || { sed -n '4p' "$0" >&2; exit 2; }
a=$(realpath -e "$1") && b=$(realpath -e "$2") || exit 2
shift 2
top=$(git rev-parse --show-toplevel) || exit 2
cd "$top" || exit 2
out=out/ab-runs/$(date +%Y%m%d-%H%M%S)-$$
mkdir -p "$out" || exit 2

# sums <run dir>: `<file> <sha256>` per compared output
sums() {
  local f
  for f in $(ls "$1" | grep -E '\.(jsonl|sav|json)$' | grep -vxE '(report|coverage|probe\.fns)\.json'); do
    case $f in
      randlog.jsonl) echo "$f $(sed -E 's/"at":"[^"]*",?//g' "$1/$f" | sha256sum | cut -c1-64)" ;;
      det-spawns.jsonl) echo "$f $(sed -E 's/("site":"[^":]*):[0-9]+"/\1"/g; s/"callers":"[^"]*",?//g' "$1/$f" | sha256sum | cut -c1-64)" ;;
      *) echo "$f $(sha256sum <"$1/$f" | cut -c1-64)" ;;
    esac
  done
}
# run <side> <binary> <entry>…: replay, then each entry's sums; the run dirs move out of regress's own pruning
run() {
  local s=$1 bin=$2 e d; shift 2
  mkdir -p "$out/$s"
  LOCK_ENTRIES=$# tools/locked.sh gate "$bin" regress run --fresh -j "${AB_J:-7}" "$@" >"$out/$s.regress.txt" 2>&1
  for e in "$@"; do
    d=$(awk -v e="$e" '$1 ~ /^(PASS|FAIL|WARN)$/ && $2 == e && $NF ~ /^out\/regress\// { print $NF }' "$out/$s.regress.txt" | tail -n 1)
    [ -n "$d" ] && [ -d "$d" ] || continue
    cp -r --reflink=auto "$d" "$out/$s/$e" && sums "$out/$s/$e" | sort >"$out/$s/$e.sums"
  done
}
run a "$a" "$@"
run b "$b" "$@"

bad=0 compared=0
for e in "$@"; do
  if [ ! -s "$out/a/$e.sums" ] || [ ! -s "$out/b/$e.sums" ]; then
    echo "ERROR $e: no output ($(for s in a b; do [ -s "$out/$s/$e.sums" ] || echo "$out/$s.regress.txt"; done | paste -sd' '))"
    bad=1
    continue
  fi
  compared=$((compared + 1))
  files=$(diff "$out/a/$e.sums" "$out/b/$e.sums" | awk '/^[<>]/ { print $2 }' | sort -u | paste -sd' ')
  if [ -z "$files" ]; then
    echo "same $e"
    tools/rm-out.sh "$out/a/$e" "$out/b/$e"
  else
    echo "DIFF $e: $files"
    bad=1
  fi
done | tee "$out/summary.txt"
compared=$(grep -cE '^(same|DIFF) ' "$out/summary.txt")
[ "$compared" -gt 0 ] || { echo "ab-bytes: nothing compared ($out)" >&2; exit 2; }
echo "ab-bytes: $(grep -c '^DIFF ' "$out/summary.txt") DIFF, $(grep -c '^ERROR ' "$out/summary.txt") ERROR of $# ($out)"
! grep -qE '^(DIFF|ERROR) ' "$out/summary.txt"
