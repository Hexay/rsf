#!/usr/bin/env bash
# tools/ab-bytes.sh's per-entry replay limits: max(120 s, 5 × p95) of the waves' recorded `[Ns]`, written for the
# replay as RSF_REGRESS_TIMEOUTS; entries with under 5 samples are left to regress's 600 s. Sourced by
# tools/wave-tools-test.sh after tools/ab-sumdiff-test.sh (needs its $h toy, $d's stub replays, check).
rm -rf "${h:?}/out/merge-wave" "$h/out/ab-cache" "$h/out/ab-full"
for i in 1 2 3 4 5 6; do
  w=$h/out/merge-wave/2026120$i-000000 && mkdir -p "$w"
  t=10.0; [ $i = 6 ] && t=100.0
  { echo "PASS    s   0/1 differ [10.0s] out/regress/s/last-w"
    echo "PASS    x   0/1 differ [$t s] out/regress/x/last-w" | sed 's/ s]/s]/'
    [ $i -le 2 ] && echo "PASS    e   0/1 differ [30.0s] out/regress/e/last-w"
    echo "regress: done"; } >"$w/regress.txt"
done
printf '#!/usr/bin/env bash\n[ -n "${RSF_REGRESS_TIMEOUTS:-}" ] && cp "$RSF_REGRESS_TIMEOUTS" %q\nexec %q "$@"\n' "$h/seen-timeouts.txt" "$d/repB" >"$h/repT"
chmod +x "$h/repT"
rm -f "$h/seen-timeouts.txt"
(cd "$h" && AB_HELD=1 AB_CACHE=0 AB_OUT=$h/to1 tools/ab-bytes.sh "$d/repA" "$h/repT" s x e >/dev/null 2>&1)
check "ab-timeout: the replay gets RSF_REGRESS_TIMEOUTS" 0 test -s "$h/seen-timeouts.txt"
check "ab-timeout: a fast entry gets the 120 s floor, a slow p95 5 × it" 0 test "$(sort "$h/seen-timeouts.txt" | tr '\n' ' ')" = "s 120 x 500 "
check "ab-timeout: an entry with under 5 samples is not listed (600 s)" 1 grep -q '^e ' "$h/seen-timeouts.txt"
check "ab-timeout: the report says how many entries got a limit" 0 grep -q '^limits: 2 of 3 entries' "$h/to1/report.txt"
rm -f "$h/seen-timeouts.txt"
: >"$h/data/regress/newdet.toml"
(cd "$h" && AB_HELD=1 AB_CACHE=0 AB_OUT=$h/to2 tools/ab-bytes.sh "$d/repA" "$h/repT" newdet >/dev/null 2>&1)
check "ab-timeout: an entry with no wave history (a new det entry) is not listed: the global timeout, not 120 s" 1 \
  grep -q '^newdet ' "$h/seen-timeouts.txt"
rm -f "$h/data/regress/newdet.toml"
rm -rf "${h:?}/out/merge-wave"
