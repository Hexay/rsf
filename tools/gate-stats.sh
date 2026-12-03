#!/usr/bin/env bash
# Gate throughput per UTC day of the request: wait p50/p90 (out/.locks.log), full A/Bs (out/ab-full), A-cache hits
# (ab-bytes summary.txt `cached` lines). A request at or after <cut epoch> counts as "after" (a rule change).
# usage: tools/gate-stats.sh [cut epoch] [out dir]   (research/speed/gate-throughput.md)
cut=${1:-9999999999} out=${2:-$(git rev-parse --show-toplevel)/out}
day() { if [ "$1" -ge "$cut" ]; then echo after; else date -u -d "@$1" +%m-%d; fi; }
pct() { sort -n | awk '{a[NR]=$1} END {if (NR == 0) {print "- -"; exit} i=int(NR*0.9); if (i < 1) i=1; printf "%d %d", a[int((NR+1)/2)], a[i]}'; }
echo "# gate holds: wait p50 p90 (s), by request day"
awk '$1 == "gate" && $5 ~ /^rc=/ { print $2, $3 - $2 }' "$out/.locks.log" |
  while read -r t w; do echo "$(day "$t") $w"; done | sort -k1,1 |
  awk '{print $1}' | uniq | while read -r d; do
    ws=$(awk '$1 == "gate" && $5 ~ /^rc=/ { print $2, $3 - $2 }' "$out/.locks.log" | while read -r t w; do [ "$(day "$t")" = "$d" ] && echo "$w"; done)
    echo "$d n=$(grep -c . <<<"$ws") wait=$(pct <<<"$ws")"
  done
echo "# full A/Bs (out/ab-full records), by day"
cat "$out"/ab-full/* 2>/dev/null | while read -r t _; do day "$t"; done | sort | uniq -c | awk '{print $2, "full=" $1}'
echo "# A-cache: cached / compared entries, by ab-runs summary mtime"
# --out dirs nest (out/truth-stage/<x>/ab); an ab-bytes summary has its report.txt beside it
find -H "$out" -maxdepth 5 -path "$out/regress" -prune -o -name summary.txt -newermt '2026-11-30' -print 2>/dev/null | while read -r s; do
  [ -f "${s%/*}/report.txt" ] || continue
  echo "$(day "$(stat -c %Y "$s")") $(grep -c '^cached ' "$s") $(grep -c . "$s") $(grep -cE '^(DIFF|ERROR) ' "$s")"
done | awk '{c[$1] += $2; n[$1] += $3; x[$1] += $4}
  END {for (d in n) printf "%s cached=%d/%d %.0f%% (of the %d not DIFF/ERROR: %.0f%%)\n", d, c[d], n[d], n[d] ? 100 * c[d] / n[d] : 0, n[d] - x[d], (n[d] > x[d]) ? 100 * c[d] / (n[d] - x[d]) : 0}' | sort
