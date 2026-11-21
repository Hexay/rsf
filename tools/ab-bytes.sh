#!/usr/bin/env bash
# Byte-compare two replay binaries' regress run dirs per entry (docs/net/replay/REGRESS.md § Selective gate, perf-only changes).
# usage: tools/ab-bytes.sh <replay-A> <replay-B> <entry>…   (run inside a checkout; copy the binaries first)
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
bad=0
at_file() { sed -E 's/("at":"[^":]*):[0-9]+"/\1"/g' "$1"; }
for e in "$@"; do
  dirs=()
  for bin in "$a" "$b"; do
    "$bin" regress run --fresh -j 1 --keep 200 "$e" >"$log/run" 2>&1
    d=$(grep -o 'out/regress/[^ ]*last-[^ ]*' "$log/run" | tail -n 1)
    [ -n "$d" ] || { echo "== $e: no run dir from $bin"; tail -n 3 "$log/run"; bad=1; continue 2; }
    dirs+=("$d")
  done
  echo "== $e ${dirs[*]}"
  # report.txt/report.json carry run-dir paths and timings: statediff covers their content
  for f in $( (cd "${dirs[0]}" && ls) | grep -E '\.(jsonl|sav|json)$' | grep -vx 'report.json'); do
    if cmp -s "${dirs[0]}/$f" "${dirs[1]}/$f"; then echo "  same $f"
    # randlog "at" is the draw's caller file:line, which moves with any edit above it
    elif cmp -s <(at_file "${dirs[0]}/$f") <(at_file "${dirs[1]}/$f"); then echo "  same $f (except \"at\" line numbers)"
    else echo "  DIFF $f"; bad=1; fi
  done
  "$b" statediff --ab "${dirs[0]}" "${dirs[1]}" 2>&1 | tail -n 4
done
exit $bad
