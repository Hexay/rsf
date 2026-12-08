#!/usr/bin/env bash
# A full tools/ab-bytes.sh A/B split across the local main gate slot and the remote gate (research/speed/remote-gate.md
# § Shards); ab-bytes.sh runs it for a full A/B. AB_SHARD=0 opts out.
# usage: tools/ab-shard.sh <replay-A> <replay-B> <entry>…   (AB_OUT: the merged --out dir)
# RGATE_SHARE % of the entries (30: buildbox replays ~2.4x slower; picked by a stable hash of the name, so their pins
# stay synced there) queue remote-only, the rest local-only, as two full-class holds that start whenever their slot
# frees. Whichever half ends first also runs the other if that one hasn't started. Both outputs merge into AB_OUT as
# one run's; exit as ab-bytes.sh's worst half (2 > 1 > 0). Logged as `ab-shard` in out/.locks.log.
set -uo pipefail
[ $# -ge 3 ] || { sed -n '4p' "$0" >&2; exit 2; }
a=$1 b=$2
shift 2
top=$(git rev-parse --show-toplevel) || exit 2
cd "$top" || exit 2
out=${AB_OUT:-$top/out/ab-runs/$(date +%Y%m%d-%H%M%S)-$$}
mkdir -p "$out" || exit 2
# buildbox out of reach or benched: one local run (busy, crowded or loaded: its half waits for it)
why=$(tools/remote-gate.sh --probe 2>&1) || case $why in *unreachable* | *bench*) exec env AB_SHARD=0 AB_OUT="$out" tools/ab-bytes.sh "$a" "$b" "$@" ;; esac
loc=() rem=()
for e in "$@"; do
  if [ $(($(cksum <<<"$e" | cut -d' ' -f1) % 100)) -lt "${RGATE_SHARE:-30}" ]; then rem+=("$e"); else loc+=("$e"); fi
done
lane() { [ "$1" = rem ] && echo "RBUILD_PREFER=remote-only" || echo "GATE_REMOTE=0"; }
declare -A pid=() lanes=() t1=()
# half <name> <lane> <entries…>: its own ab-bytes.sh run into $out/<name>, in its own session (killed as a group)
half() {
  local n=$1 l=$2
  shift 2
  lanes[$n]=$l
  env AB_SHARD=0 AB_FULL_REC= AB_OUT="$out/$n" LOCK_CLASS=full $(lane "$l") setsid tools/ab-bytes.sh "$a" "$b" "$@" >"$out/$n.out" 2>&1 &
  pid[$n]=$!
}
started() { [ -e "$out/$1/.held" ]; }
t0=$(date +%s)
half loc loc "${loc[@]}"
half rem rem "${rem[@]}"
declare -A rc=()
stolen=-
while [ ${#rc[@]} -lt 2 ]; do
  wait -n -p done "${pid[@]}"
  r=$?
  for n in loc rem; do [ "${pid[$n]:-}" = "$done" ] && break; done
  rc[$n]=$r t1[$n]=$(date +%s)
  unset "pid[$n]"
  o=$([ "$n" = loc ] && echo rem || echo loc)
  # the other half still queued: this lane just freed, so it runs there instead
  if [ -n "${pid[$o]:-}" ] && ! started "$o"; then
    kill -TERM -- -"${pid[$o]}" 2>/dev/null
    wait "${pid[$o]}" 2>/dev/null
    if ! started "$o"; then
      stolen=$o
      mv "$out/$o.out" "$out/$o.queued.out"
      if [ "$o" = loc ]; then half loc "${lanes[$n]}" "${loc[@]}"; else half rem "${lanes[$n]}" "${rem[@]}"; fi
    fi
  fi
done
for n in loc rem; do
  d=$out/$n
  # renamed once merged: tools/gate-stats.sh counts every summary.txt
  cat "$d/summary.txt" >>"$out/summary.txt" 2>/dev/null && mv "$d/summary.txt" "$d/summary.merged.txt"
  for s in a b; do
    cat "$d/$s.regress.txt" >>"$out/$s.regress.txt" 2>/dev/null
    [ -d "$d/$s" ] && mkdir -p "$out/$s" && mv "$d/$s"/* "$out/$s/" 2>/dev/null
  done
  mv "$d"/*.diff "$out/" 2>/dev/null
  { echo "== shard $n ($([ "$n" = rem ] && echo ${#rem[@]} || echo ${#loc[@]}) entries, rc ${rc[$n]})"; cat "$d/report.txt" 2>/dev/null; } >>"$out/report.txt"
done
w() { echo $((${t1[$1]} - t0)); }
echo "ab-shard $(date +%s) $(basename "$top") loc=${#loc[@]}:$(w loc)s:rc${rc[loc]} rem=${#rem[@]}:$(w rem)s:rc${rc[rem]} ran-elsewhere=$stolen wall=$(($(date +%s) - t0))s" >>out/.locks.log
{
  echo "ab-shard: local ${#loc[@]} entries in $(w loc) s, remote ${#rem[@]} in $(w rem) s$([ "$stolen" != - ] && echo "; the $stolen half ran on the other lane")"
  echo "ab-bytes: $(grep -c '^DIFF' "$out/summary.txt") DIFF, $(grep -c '^ERROR' "$out/summary.txt") ERROR of $# entries; kept in $out"
  echo "ab-bytes: trailer (tools/wave-declared.sh): AB-Entries: $# selected, $(grep -c '^DIFF' "$out/summary.txt") changed: $(awk '$1 == "DIFF" { print $2 }' "$out/summary.txt" | paste -sd,)"
} | tee -a "$out/report.txt"
worst=0
for r in "${rc[@]}"; do [ "$r" -gt "$worst" ] && worst=$r; done
[ "$worst" -le 1 ] && [ -n "${AB_FULL_REC:-}" ] && mkdir -p out/ab-full && echo "$(date +%s) $out" >"$AB_FULL_REC"
exit "$worst"
