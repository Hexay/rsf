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
: >"$AB_OUT/.held"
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
