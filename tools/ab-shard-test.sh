#!/usr/bin/env bash
# tools/ab-shard.sh's split, merge and takeover over a stub ab-bytes.sh (a remote-only half that never gets its slot
# with STUB_STUCK); sourced by tools/wave-tools-test.sh (needs its $wt, $d, check). No lock, no buildbox.
h=$d-shard
rm -rf "${h:?}" && mkdir -p "$h/tools" "$h/out" "$h/data/regress" || exit 2
git -C "$h" init -q
cp "$wt/tools/ab-shard.sh" "$h/tools/"
printf '#!/bin/sh\nexit 0\n' >"$h/tools/remote-gate.sh"
cat >"$h/tools/ab-bytes.sh" <<'EOF'
#!/usr/bin/env bash
shift 2
mkdir -p "$AB_OUT"
[ -n "${STUB_STUCK:-}" ] && [ "${RBUILD_PREFER:-}" = remote-only ] && exec sleep 300
[ -n "${STUB_REMFAIL:-}" ] && [ "${GATE_REMOTE:-}" = 0 ] && sleep 2
: >"$AB_OUT/.held"
# rf-wallrt (2026-12-08): the remote half came back rc 1 with no results
[ -n "${STUB_REMFAIL:-}" ] && [ "${RBUILD_PREFER:-}" = remote-only ] && exit 1
echo "lane ${RBUILD_PREFER:-}${GATE_REMOTE:+gr$GATE_REMOTE} class ${LOCK_CLASS:-}" >"$AB_OUT/report.txt"
for e in "$@"; do echo "same $e"; done >"$AB_OUT/summary.txt"
EOF
chmod +x "$h/tools/ab-bytes.sh" "$h/tools/remote-gate.sh"
es=(e{01..40})
shard() { (cd "$h" && AB_OUT=$h/$1 AB_FULL_REC=out/ab-full/t@$1 tools/ab-shard.sh A B "${es[@]}" >/dev/null 2>&1); }
merged() { test "$(awk '{ print $2 }' "$h/$1/summary.txt" | sort | tr '\n' ' ')" = "${es[*]} "; }
shard s1
check "ab-shard: every entry lands in the merged summary once" 0 merged s1
check "ab-shard: both halves got entries" 0 test -s "$h/s1/loc/summary.merged.txt" -a -s "$h/s1/rem/summary.merged.txt"
check "ab-shard: remote half remote-only, local half local-only, both full class" 0 \
  test "$(head -n 1 "$h/s1/rem/report.txt")|$(head -n 1 "$h/s1/loc/report.txt")" = "lane remote-only class full|lane gr0 class full"
check "ab-shard: the full A/B record is written" 0 grep -q "$h/s1" "$h/out/ab-full/t@s1"
STUB_STUCK=1 shard s2
check "ab-shard: a remote half still queued when the local one ends runs locally" 0 merged s2
check "ab-shard: ... and is logged" 0 grep -q 'ran-elsewhere=rem' "$h/out/.locks.log"
check "ab-shard: a half back rc 1 with no results (rf-wallrt) fails the A/B, rc 2" 2 env STUB_REMFAIL=1 bash -c "$(declare -f shard); h='$h' es=(${es[*]}); shard s3"
check "ab-shard: ... with no trailer and no verdict line" 1 grep -qE 'AB-Entries|DIFF, .* ERROR of' "$h/s3/report.txt"
check "ab-shard: ... says FAILED" 0 grep -q 'ab-shard: FAILED' "$h/s3/report.txt"
check "ab-shard: ... writes no full A/B record" 0 test ! -e "$h/out/ab-full/t@s3"
check "ab-shard: ... and the failed lane takes over nothing" 0 test ! -e "$h/s3/loc.queued.out"
# det entries never go to the remote half (buildbox's det bytes differ from the devbox seed's)
printf '[replay.det]\n' >"$h/data/regress/e01.toml"
for e in "${es[@]}"; do [ $(($(cksum <<<"$e" | cut -d' ' -f1) % 100)) -lt 30 ] && rd=$e; done
printf '[replay.det]\n' >"$h/data/regress/$rd.toml"
shard s4
check "ab-shard: a det entry hashed remote runs in the local half" 0 bash -c "grep -qx 'same $rd' '$h/s4/loc/summary.merged.txt' && ! grep -q ' $rd\$' '$h/s4/rem/summary.merged.txt'"
for e in "${es[@]}"; do printf '[replay.det]\n' >"$h/data/regress/$e.toml"; done
shard s5
check "ab-shard: all det: one local run, no remote half" 0 bash -c "$(declare -f merged); h='$h' es=(${es[*]}); merged s5 && test ! -e '$h/s5/rem' && grep -qx 'lane  class ' '$h/s5/report.txt'"
