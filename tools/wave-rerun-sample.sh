#!/usr/bin/env bash
# Sample of a wave's undeclared movers for its nondeterminism rerun (docs/net/replay/MERGING.md § Declared entries):
# the WAVE_RERUN_FLAKY (20) entries whose past waves' reruns flipped most, then WAVE_RERUN_RANDOM (10) of the rest.
# Ties and the random pick order by sha256(<wave id>/<entry>), so a wave's sample is reproducible.
# usage: tools/wave-rerun-sample.sh <wave log dir> <entry>…   (one sampled entry per line)
set -uo pipefail
log=$1; shift
[ $# -gt 0 ] || exit 0
declare -A flips=()
for d in out/merge-wave/*/declared-hashes; do
  w=${d%/declared-hashes}
  [ -d "$d" ] && ! [ "$w" -ef "$log" ] || continue
  for s in "$d"/*.sums; do
    e=${s##*/}; e=${e%.sums}
    [ -f "$s" ] && [ -f "$w/hashes/$e.sums" ] && ! cmp -s "$s" "$w/hashes/$e.sums" && flips[$e]=$((${flips[$e]:-0} + 1))
  done
done
ranked=$(for e; do printf '%s %s %s\n' "${flips[$e]:-0}" "$(printf '%s/%s' "${log##*/}" "$e" | sha256sum | cut -c1-16)" "$e"; done | sort -k1,1nr -k2,2)
f=${WAVE_RERUN_FLAKY:-20}
head -n "$f" <<<"$ranked" | awk '{ print $3 }'
tail -n +$((f + 1)) <<<"$ranked" | sort -k2,2 | head -n "${WAVE_RERUN_RANDOM:-10}" | awk '{ print $3 }'
