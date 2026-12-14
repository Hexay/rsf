#!/usr/bin/env bash
# tools/ship.sh on a toy origin + branch with stub quickcheck/prepush/porttags/vector-check.
# Sourced by tools/script-tests.sh (needs $d, $wt, check).
s=$d-ship
rm -rf "${s:?}" && mkdir -p "$s" || exit 2
git init -q --bare "$s/origin.git" && git clone -q "$s/origin.git" "$s/w" 2>/dev/null
sg() { git -C "$s/w" "$@"; }
sg config user.email t@t && sg config user.name t
mkdir -p "$s/w/tools" && cp "$wt/tools/ship.sh" "$s/w/tools/"
printf '#!/bin/sh\n[ -z "$QC_FAIL" ] || { echo "porttags lint FAIL"; exit 1; }\n[ "$QUICKCHECK_CLIPPY" = 0 ] || { echo "quickcheck FAIL: ship ran its clippy"; exit 1; }\necho "quickcheck PASS"\n' >"$s/w/tools/quickcheck.sh"
printf '#!/bin/sh\necho prepush >>"$SHIP_REC"\n[ -z "$PP_FAIL" ] || { echo "trailers FAIL: toy"; exit 1; }\necho "prepush PASS"\n' >"$s/w/tools/prepush.sh"
# --vector: porttags fnlocal (FL_RC, FL_STOP; with --status FL_BAD fails) and vector-check (VC_FAIL), both recorded
printf '#!/bin/sh\necho "$PWD/tools/porttags"\n' >"$s/w/tools/porttags-build.sh"
cat >"$s/w/tools/porttags" <<'EOF'
#!/bin/sh
echo "porttags $*" >>"$SHIP_REC"
[ "$2" = --status ] && [ -n "$FL_BAD" ] && { echo "fnlocal: STOP $FL_BAD: doesn't pass its vectors"; exit 1; }
[ "${FL_RC:-0}" = 1 ] && { echo "fnlocal: STOP $FL_STOP"; exit 1; }
[ "${FL_RC:-0}" = 3 ] && { echo "fnlocal: no port fn changed"; exit 3; }
[ "$2" = --status ] && [ -n "$FL_PROOF" ] && { echo "$FL_PROOF"; echo "fnlocal: fn-local, 1 port fn(s)"; exit 0; }
echo A.B; echo C.D; echo "fnlocal: fn-local, 2 port fn(s)"
EOF
printf '#!/bin/sh\necho "vector-check $*" >>"$SHIP_REC"\n[ -z "$VC_FAIL" ] || { echo "vector-check: rsf-io vectors FAIL (x.log)" >&2; exit 1; }\nmkdir -p "$1" && rm -f "$1/baseline.json" && { [ -z "$VC_BASE" ] || : >"$1/baseline.json"; }\necho "$1/status.json"\n' >"$s/w/tools/vector-check.sh"
chmod +x "$s/w/tools/"*.sh "$s/w/tools/porttags"
echo out/ >"$s/w/.gitignore" && echo base >"$s/w/f.txt"
sg add -A && sg commit -q -m base && sg branch -M master && sg push -q origin master
sg checkout -q -b fix-a && echo fix >"$s/w/g.txt" && sg add -A && sg commit -q -m fix
fixsha=$(sg rev-parse HEAD)
export SHIP_REC=$s/rec
# ship [env…] [-- args]: from the fix commit, a fresh run; its stdout's last line in $s/last, rc in $s/rc
ship() {
  local env=()
  while [ $# -gt 0 ] && [ "$1" != -- ]; do env+=("$1"); shift; done
  [ "${1:-}" = -- ] && shift
  sg reset -q --hard "$fixsha"; sg push -q -f origin :fix-a 2>/dev/null; : >"$SHIP_REC"
  (cd "$s/w" && env "${env[@]}" tools/ship.sh "$@" >"$s/out" 2>&1); echo $? >"$s/rc"; tail -n 1 "$s/out" >"$s/last"
}
pushed() { [ "$(git -C "$s/origin.git" rev-parse -q --verify fix-a)" = "$(sg rev-parse HEAD)" ]; }

ship X=1
check "ship: a clean run pushes, its last line SHIP" 0 bash -c "grep -q ' SHIP fix-a .* pushed$' '$s/last' && grep -qx 0 '$s/rc'"
check "ship: ... prepush only, no commit of its own" 0 bash -c "$(declare -f sg); s='$s'; [ \"\$(cat '$SHIP_REC')\" = prepush ] && [ \$(sg rev-list --count $fixsha..HEAD) = 0 ]"
check "ship: ... the line kept in out/ship.log" 0 grep -q ' SHIP fix-a .* pushed$' "$s/w/out/ship.log"
ship QC_FAIL=1
check "ship: a quickcheck FAIL stops it before prepush, naming it" 0 \
  bash -c "grep -q 'SHIP-STOP .*quickcheck: porttags lint FAIL' '$s/last' && [ ! -s '$SHIP_REC' ]"
ship X=1 -- --vector
check "ship --vector: fnlocal, prepush, every vector test, fnlocal --status on it" 0 \
  bash -c "[ \"\$(grep -v '^porttags-build' '$SHIP_REC' | cut -d' ' -f1-3 | paste -sd'|' -)\" = 'porttags fnlocal|prepush|vector-check out/ship/fix-a/vectors|porttags fnlocal --status' ]"
check "ship --vector: ... pushed, the SHIP line naming the proven fns" 0 bash -c "$(declare -f sg pushed); s='$s'; pushed && grep -q ' SHIP fix-a .* pushed; vectors pass: A.B,C.D$' '$s/last'"
ship FL_RC=1 FL_STOP="crates/rsf-ai/src/x.rs:9: outside any port fn (S)" -- --vector
check "ship --vector: a non-fn-local diff stops it, naming the line, before any test" 0 \
  bash -c "grep -q 'SHIP-STOP .*--vector: not fn-local: crates/rsf-ai/src/x.rs:9: outside any port fn (S)' '$s/last' && ! grep -q 'vector-check\|prepush' '$SHIP_REC'"
ship FL_RC=3 -- --vector
check "ship --vector: no port fn changed stops it (nothing to prove)" 0 grep -q 'SHIP-STOP .*--vector: no port fn changed' "$s/last"
ship VC_FAIL=1 -- --vector
check "ship --vector: a failing vector test stops it, unpushed" 0 \
  bash -c "$(declare -f sg pushed); s='$s'; grep -q 'SHIP-STOP .*--vector: rsf-io vectors FAIL (x.log)' '$s/last' && ! pushed"
ship FL_BAD=C.D -- --vector
check "ship --vector: a changed fn short of its vectors stops it, named" 0 \
  bash -c "grep -q \"SHIP-STOP .*--vector: C.D: doesn't pass its vectors\" '$s/last'"
ship VC_BASE=1 FL_PROOF="A.B (improved 0->3)" -- --vector
check "ship --vector: the baseline vector-check used reaches fnlocal --status; the SHIP line carries each proof" 0 \
  bash -c "grep -q '^porttags fnlocal --status out/ship/fix-a/vectors/status.json --baseline out/ship/fix-a/vectors/baseline.json$' '$SHIP_REC' && grep -q ' SHIP fix-a .* pushed; vectors pass: A.B (improved 0->3)$' '$s/last'"
ship X=1 -- --vector
check "ship --vector: ... and no --baseline when vector-check found none" 0 grep -q '^porttags fnlocal --status out/ship/fix-a/vectors/status.json$' "$SHIP_REC"
ship QC_FAIL=1 -- --vector
check "ship --vector: a quickcheck FAIL stops it before fnlocal" 0 bash -c "grep -q 'SHIP-STOP .*quickcheck' '$s/last' && [ ! -s '$SHIP_REC' ]"
ship X=1 -- --vector --dry
check "ship --vector --dry: checks fn-locality, then stops before prepush and the vectors" 0 \
  bash -c "grep -q 'SHIP-DRY .*would prepush, run the vectors and push$' '$s/last' && [ \"\$(cat '$SHIP_REC')\" = 'porttags fnlocal' ]"
printf '#!/bin/sh\necho "fastgate $*" >>"$SHIP_REC"\n' >"$s/w/tools/fastgate-queue.sh" && chmod +x "$s/w/tools/fastgate-queue.sh"
ship X=1
check "ship: no fast gate queueing while it is disabled" 1 grep -q '^fastgate' "$SHIP_REC"
mkdir -p "$s/w/out/fastgate" && echo on >"$s/w/out/fastgate/enabled"
ship X=1
check "ship: the fast gate enabled: the push queues itself, said in the SHIP line" 0 \
  bash -c "grep -qx 'fastgate add fix-a' '$SHIP_REC' && grep -q ' SHIP fix-a .* pushed; fast gate queued$' '$s/last'"
rm -rf "${s:?}/w/out/fastgate"
ship PP_FAIL=1
check "ship: a prepush FAIL stops it, unpushed, naming it" 0 bash -c "$(declare -f sg pushed); s='$s'; grep -q 'SHIP-STOP .*prepush: trailers FAIL: toy' '$s/last' && ! pushed"
ship X=1 -- --dry
check "ship --dry: stops before prepush" 0 bash -c "grep -q 'SHIP-DRY .*would prepush and push$' '$s/last' && [ ! -s '$SHIP_REC' ]"
ship X=1 -- --bogus
check "ship: an unknown flag is usage (2)" 0 grep -qx 2 "$s/rc"
echo dirty >>"$s/w/g.txt"; (cd "$s/w" && tools/ship.sh >"$s/out" 2>&1)
check "ship: uncommitted changes stop it" 0 grep -q 'SHIP-STOP .*uncommitted changes' "$s/out"
sg checkout -q -- g.txt
# master's newer ship.sh (it records NEWSHIP): the running one re-runs the merged script, once
sg checkout -q master && { sed -n 1p "$s/w/tools/ship.sh"; echo 'echo NEWSHIP >>"$SHIP_REC"'; sed 1d "$s/w/tools/ship.sh"; } >"$s/new.sh" &&
  cp "$s/new.sh" "$s/w/tools/ship.sh" && sg commit -q -am newship && sg push -q origin master && sg checkout -q fix-a
ship X=1
check "ship: a merge that changes ship.sh re-runs the merged ship.sh once, then ships" 0 \
  bash -c "grep -q ' SHIP fix-a .* pushed$' '$s/last' && [ \"\$(grep -c NEWSHIP '$SHIP_REC')\" = 1 ] && grep -q 'running the merged one' '$s/out'"
# a conflicting master: the merge is aborted, nothing left half-merged
sg checkout -q master && echo master >"$s/w/g.txt" && sg add -A && sg commit -q -m m && sg push -q origin master && sg checkout -q fix-a
ship X=1
check "ship: a conflict with origin/master stops it, merge aborted" 0 bash -c "$(declare -f sg); s='$s'; grep -q 'SHIP-STOP .*conflicts' '$s/last' && ! sg rev-parse -q --verify MERGE_HEAD >/dev/null"
