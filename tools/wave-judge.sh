#!/usr/bin/env bash
# Judges a wave's failing regress entries by the wire-exact bar (docs/net/replay/WIRE-JUDGE.md), in the merged checkout.
# usage: tools/wave-judge.sh [--dry] [--bin <merged replay>] [-j N] <out dir> <base sha> [<branch>=<ref>…]
# Reads <dir>/regress.txt, regress-retry.txt and accept.txt (a later one wins). Per failing entry, in this order:
#   QUARANTINED   its tracked item (data/tracked/<e>.toml) is an open quarantine: not a failure
#   INTERNAL      every WORSE reason is internal (state≠, probes≠): --accept'd with --bin into <dir>/accept.txt, tracked
#   UNATTRIBUTED  a FAIL whose toml no branch touches and that the base binary fails too: quarantined, tracked
#   FAIL          what is left (wire-visible, or base passes): the caller's attribution takes over
# Writes the FAIL entries to <dir>/judge-fails.txt; exit 0 when there are none. Last line: `wave-judge: …`.
# --dry: nothing replayed or written (tracked items printed); base verdicts from <dir>/attribution.md's ### base only.
set -uo pipefail
dry= bin= jobs=7
while [ $# -gt 0 ]; do
  case $1 in
    --dry) dry=1; shift ;;
    --bin) bin=$2; shift 2 ;;
    -j) jobs=$2; shift 2 ;;
    *) break ;;
  esac
done
[ $# -ge 2 ] || { sed -n '3p' "$0" >&2; exit 2; }
dir=$1 base=$2
shift 2
here=$(dirname "$0")
wj() { python3 -I "$here/wire-judge.py" "$@"; }
logs() { for f in regress regress-retry accept; do [ -f "$dir/$f.txt" ] && echo "$dir/$f.txt"; done; }
# the gated (merged) commit: build.txt's `gate <sha>` (fixgate), else HEAD
head=$(sed -n 's/^gate \([0-9a-f]*\).*/\1/p' "$dir/build.txt" 2>/dev/null | head -n 1)
head=${head:-$(git rev-parse --short=9 HEAD)}
branches=$(for br in "$@"; do printf '%s,' "${br%%=*}"; done)
track() { # track <entry> <kind> <reasons> <cause>
  wj track "$1" "$2" "$3" --wave "${dir##*/}" --commit "$head" --branches "${branches%,}" --cause "$4" ${dry:+--dry}
}
mapfile -t quar < <(wj quarantined data/tracked 2>/dev/null)
declare -A verdict=() why=() cls=()
while IFS=$'\t' read -r e st c w; do verdict[$e]=$st cls[$e]=$c why[$e]=$w; done < <(wj verdicts $(logs))

left=() internal=() untouched=() again=()
for e in "${!verdict[@]}"; do
  if printf '%s\n' "${quar[@]}" | grep -qxF "$e"; then echo "QUARANTINED $e: ${why[$e]}"; continue; fi
  case ${cls[$e]} in
    internal) internal+=("$e") ;;
    wire)
      t=1
      for br in "$@"; do git diff --quiet "$base...${br#*=}" -- "data/regress/$e.toml" || { t=; break; }; done
      if [ -n "$t" ]; then untouched+=("$e"); else left+=("$e"); fi ;;
    *) left+=("$e") ;;
  esac
done

if [ ${#internal[@]} -gt 0 ]; then
  if [ -z "$dry" ]; then
    [ -n "$bin" ] || { echo "wave-judge: internal moves need --bin to accept them" >&2; exit 2; }
    tools/locked.sh gate "$bin" regress run --accept "internal-only move, wire-exact bar: data/tracked/<entry>.toml" -j "$jobs" "${internal[@]}" >>"$dir/accept.txt" 2>&1
    # the accept run replays again: a wire move there (a flaky entry) is judged like any other
    mapfile -t again < <(wj verdicts "$dir/accept.txt" | awk -F'\t' '$3 != "internal" { print $1 "\t" $4 }')
  fi
  for e in "${internal[@]}"; do
    w=$(printf '%s\n' "${again[@]}" | awk -F'\t' -v e="$e" '$1 == e { print $2 }')
    [ -z "$w" ] || { left+=("$e") why[$e]="accept run: $w"; continue; }
    echo "INTERNAL $e: ${why[$e]}"
    track "$e" internal "${why[$e]}" unknown | sed 's/^/  /'
  done
fi

if [ ${#untouched[@]} -gt 0 ]; then
  base_log=$dir/base-rerun.txt
  if [ -n "$dry" ]; then
    base_log=$(mktemp) && awk '/^### / { on = ($2 == "base"); next } on' "$dir/attribution.md" 2>/dev/null | sed 's/^ *//' >"$base_log"
  else
    bb=$(tools/replay-at.sh "$base" 2>"$dir/base-replay-at.txt") &&
      tools/locked.sh gate "$bb" regress run -j "$jobs" "${untouched[@]}" >"$base_log" 2>&1
  fi
  for e in "${untouched[@]}"; do
    if awk -v e="$e" '$1 == "FAIL" && $2 == e { f = 1 } END { exit !f }' "$base_log"; then
      echo "UNATTRIBUTED $e: ${why[$e]}; base ${base:0:9} fails it too: quarantined"
      track "$e" quarantine "${why[$e]}" "base ${base:0:9} fails it too (no branch touches its toml)" | sed 's/^/  /'
    else
      left+=("$e")
    fi
  done
  [ -z "$dry" ] || rm -f "$base_log"
fi
for e in "${left[@]}"; do echo "FAIL $e: ${why[$e]}"; done
[ -n "$dry" ] || printf '%s\n' "${left[@]}" | grep . | sort -u >"$dir/judge-fails.txt"
echo "wave-judge: ${#left[@]} fail(s) left; ${#internal[@]} internal, ${#untouched[@]} untouched, ${#quar[@]} quarantined entries"
[ ${#left[@]} = 0 ]
