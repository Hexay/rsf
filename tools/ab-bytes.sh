#!/usr/bin/env bash
# Byte-compare two replay binaries' regress run dirs per entry (docs/net/replay/REGRESS.md § Selective gate, perf-only changes).
# usage: [AB_J=6] tools/ab-bytes.sh <replay-A> <replay-B> <entry>…   (run inside a checkout; copy the binaries first)
# Prints `same|DIFF <file>` per output and statediff --ab; exit 1 if any output differs.
set -u
[ $# -ge 3 ] || { sed -n '3p' "$0" >&2; exit 2; }
a=$(realpath "$1") b=$(realpath "$2") self=$(realpath "$0"); shift 2
top=$(git rev-parse --show-toplevel) || exit 2
cd "$top" || exit 2
# one gate hold for the whole compare, at merge priority up to AB_PRIO_MAX entries: see docs/net/replay/REGRESS.md § Perf-only changes
if [ -z "${AB_HELD:-}" ]; then
  [ $# -le "${AB_PRIO_MAX:-12}" ] && export LOCK_PRIO=1
  AB_HELD=1 exec tools/locked.sh gate nice -n 10 "$self" "$a" "$b" "$@"
fi
log=$(mktemp -d)
trap 'rm -rf "$log"' EXIT
# each entry replays in its own child process, so -j can't change its bytes (tools/replay/src/regress/run.rs)
declare -A dir_a dir_b
for side in a b; do
  bin=$a; [ $side = b ] && bin=$b
  # --keep: a concurrent run's prune must not drop these dirs before the compare
  "$bin" regress run --fresh -j "${AB_J:-6}" --keep 200 "$@" >"$log/$side" 2>&1
  echo "$side: $(tail -n 1 "$log/$side")"
  while read -r d; do
    e=${d#out/regress/}; e=${e%%/*}
    if [ $side = a ]; then dir_a[$e]=$d; else dir_b[$e]=$d; fi
  done < <(grep -o 'out/regress/[^/ ]*/last-[^ ]*' "$log/$side")
done
bad=0
at_file() { sed -E 's/("at":"[^":]*):[0-9]+"/\1"/g' "$1"; }
for e in "$@"; do
  da=${dir_a[$e]:-} db=${dir_b[$e]:-}
  if [ -z "$da" ] || [ -z "$db" ]; then
    echo "== $e: no run dir from $([ -z "$da" ] && echo "$a" || echo "$b")"
    grep -h -F " $e " "$log/a" "$log/b" | grep -vE '^PASS' | tail -n 3
    bad=1
    continue
  fi
  echo "== $e $da $db"
  # report.txt/report.json carry run-dir paths and timings: statediff covers their content
  for f in $( (cd "$da" && ls) | grep -E '\.(jsonl|sav|json)$' | grep -vx 'report.json'); do
    if cmp -s "$da/$f" "$db/$f"; then echo "  same $f"
    # randlog "at" is the draw's caller file:line, which moves with any edit above it
    elif cmp -s <(at_file "$da/$f") <(at_file "$db/$f"); then echo "  same $f (except \"at\" line numbers)"
    else echo "  DIFF $f"; bad=1; fi
  done
  "$b" statediff --ab "$da" "$db" 2>&1 | tail -n 4
done
exit $bad
