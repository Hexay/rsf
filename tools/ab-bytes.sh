#!/usr/bin/env bash
# Byte-compare two replay binaries' regress run dirs per entry (docs/net/replay/REGRESS.md § Selective gate, perf-only changes).
# usage: [AB_J=6] tools/ab-bytes.sh <replay-A> <replay-B> <entry>…   (run inside a checkout; copy the binaries first)
# Prints `same|DIFF <file>` per output and statediff --ab; exit 1 if any output differs.
set -u
[ $# -ge 3 ] || { sed -n '3p' "$0" >&2; exit 2; }
for x in "$1" "$2"; do [ -x "$x" ] || { echo "ab-bytes: no replay binary at $x" >&2; exit 2; }; done
a=$(realpath "$1") b=$(realpath "$2") self=$(realpath "$0"); shift 2
top=$(git rev-parse --show-toplevel) || exit 2
cd "$top" || exit 2
# one gate hold for the whole compare, at merge priority up to AB_PRIO_MAX entries: see docs/net/replay/REGRESS.md § Perf-only changes
if [ -z "${AB_HELD:-}" ]; then
  [ $# -le "${AB_PRIO_MAX:-12}" ] && export LOCK_PRIO=1
  AB_HELD=1 exec tools/locked.sh gate nice -n 10 "$self" "$a" "$b" "$@"
fi
log=$(mktemp -d)
# other runs' prunes keep our dirs until the compare ends (tools/replay/src/regress/lease.rs)
export RSF_REGRESS_LEASE=$$
release() { local d; for d in "${dir_a[@]}" "${dir_b[@]}"; do rm -f "$d/.lease"; done; }
trap 'release; rm -rf "$log"' EXIT
# each entry replays in its own child process, so -j can't change its bytes (tools/replay/src/regress/run.rs)
declare -A dir_a dir_b
for side in a b; do
  bin=$a; [ $side = b ] && bin=$b
  "$bin" regress run --fresh -j "${AB_J:-6}" --keep 200 "$@" >"$log/$side" 2>&1
  echo "$side: $(tail -n 1 "$log/$side")"
  # an ERROR line names its run's log, not a dir
  while read -r d; do
    e=${d#out/regress/}; e=${e%%/*}
    if [ $side = a ]; then dir_a[$e]=$d; else dir_b[$e]=$d; fi
  done < <(grep -v '^ERROR' "$log/$side" | grep -o 'out/regress/[^/ ]*/last-[^ ]*')
done
# cause <ERROR line>: the reason, from the per-entry log it names (regress/run.rs, child.rs)
cause() {
  local text l p
  text=$(sed -E 's/^ERROR +[^ ]+ +//' <<<"$1")
  l=$(grep -o '(see [^)]*)' <<<"$1" | tail -n 1); l=${l#(see }; l=${l%)}
  if [ -z "$l" ] || [ ! -f "$l" ]; then echo "$text"
  elif grep -q '^regress: timeout' "$l"; then echo "timeout: $text"
  elif p=$(grep -m 1 -A 1 'panicked at' "$l"); then echo "panic: $(tr '\n' ' ' <<<"$p" | cut -c1-300) ($l)"
  else echo "$text: $(grep -v '^[[:space:]]*$' "$l" | tail -n 1 | cut -c1-300)"; fi
}
bad=0
at_file() { sed -E 's/("at":"[^":]*):[0-9]+"/\1"/g' "$1"; }
for e in "$@"; do
  da=${dir_a[$e]:-} db=${dir_b[$e]:-}
  if [ -z "$da" ] || [ -z "$db" ]; then
    echo "== $e: no run dir from $([ -z "$da" ] && echo "$a" || echo "$b")"
    for side in a b; do
      v=$(awk -v e="$e" '$2 == e' "$log/$side" | tail -n 1)
      case $v in
        ERROR*) echo "  $side ERROR: $(cause "$v")" ;;
        PASS*) ;;
        '') echo "  $side: no verdict line" ;;
        *) echo "  $side: ${v:0:300}" ;;
      esac
    done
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
