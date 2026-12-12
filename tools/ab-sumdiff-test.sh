#!/usr/bin/env bash
# tools/ab-bytes.sh's DIFF from cached sums: an entry whose A key has cached outputs and whose B differs is DIFF with
# a per-file list and no A replay; `--explain` replays both sides of named entries on the small lane. Sourced by
# tools/wave-tools-test.sh after tools/ab-amiss-test.sh (needs its $h toy and stub locked.sh, $d's stub replays, check).
rm -rf "${h:?}/out/ab-cache" "$h/out/ab-full" "$h/out/regress"
# seed repA's outputs for x, s and e (x's B ours.jsonl differs, s's matches, e's B ERRORs)
(cd "$h" && "$d/repA" regress run s x e >"$h/seed.log" && tools/ab-bytes.sh --seed "$d/repA" "$h/seed.log" >/dev/null 2>&1)
sd() { (cd "$h" && AB_OUT=$h/$1 FULL_A_MISS=1 tools/ab-bytes.sh "$d/repA" "$d/repB" s x e >/dev/null 2>&1); }
check "ab-sumdiff: a seeded A with a differing B is DIFF (rc 1)" 1 sd sd1
check "ab-sumdiff: verdicts as with an A replay" 0 test "$(sort "$h/sd1/summary.txt" | tr '\n' ' ')" = "DIFF x ERROR e cached s "
check "ab-sumdiff: x's A was not replayed" 0 bash -c "! grep -qE '^(PASS|FAIL) +x ' '$h/sd1/a.regress.txt' && test ! -e '$h/sd1/a/x' -a -d '$h/sd1/b/x'"
check "ab-sumdiff: its block lists the differing file and points at --explain" 0 \
  bash -c "grep -q '^  DIFF ours.jsonl' '$h/sd1/x.diff' && grep -q 'tools/ab-bytes.sh --explain $h/sd1 x' '$h/sd1/x.diff'"
check "ab-sumdiff: the a: line counts it" 0 grep -q '1 DIFF from cached sums' "$h/sd1/report.txt"
check "ab-sumdiff: the binaries are recorded for --explain" 0 test "$(wc -l <"$h/sd1/binaries.txt")" = 2
check "ab-sumdiff: a seeded A whose B ERRORed is not replayed" 0 bash -c "! grep -qsE '^[A-Z]+ +e ' '$h/sd1/a.regress.txt'"
check "ab-sumdiff: ... and its block and the a: line say so" 0 \
  bash -c "grep -q '^  a: not replayed (B ERRORed' '$h/sd1/e.diff' && grep -q ', 0 replayed, 1 not (B ERRORed)' '$h/sd1/report.txt'"
ex() { (cd "$h" && AB_OUT= tools/ab-bytes.sh --explain "$h/sd1" "$@" >"$h/ex.out" 2>&1); }
check "ab-sumdiff: --explain with no entries takes the sums-only DIFFs, replays both sides (rc 1)" 1 ex
check "ab-sumdiff: ... into <dir>/explain-*, with statediff, both run dirs kept" 0 \
  bash -c "d=\$(ls -d '$h'/sd1/explain-* | tail -n 1); grep -qx 'DIFF x' \"\$d/summary.txt\" && grep -q 'statediff: stub' \"\$d/report.txt\" && test -d \"\$d/a/x\" -a -d \"\$d/b/x\""
check "ab-sumdiff: --explain refuses more than 12 entries (lane2)" 2 ex e{1..13}
check "ab-sumdiff: --explain refuses a dir without binaries.txt" 2 bash -c "cd '$h' && tools/ab-bytes.sh --explain '$h/nope' x 2>/dev/null"
