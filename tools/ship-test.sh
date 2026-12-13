#!/usr/bin/env bash
# tools/ship.sh on a toy origin + branch with stub locked.sh/det-build/ab-bytes/prepush.
# Sourced by tools/wave-tools-test.sh (needs $d, $wt, check).
s=$d-ship
rm -rf "${s:?}" && mkdir -p "$s" || exit 2
git init -q --bare "$s/origin.git" && git clone -q "$s/origin.git" "$s/w" 2>/dev/null
sg() { git -C "$s/w" "$@"; }
sg config user.email t@t && sg config user.name t
mkdir -p "$s/w/tools" "$s/w/data/regress" && cp "$wt/tools/ship.sh" "$wt/tools/det-boot.sh" "$s/w/tools/"
touch "$s/w/data/regress/"{e1,e2,e3}.toml && printf '[replay.det]\nframes = 1\n' | tee "$s/w/data/regress/d1.toml" >"$s/w/data/regress/d2.toml"
printf '#!/bin/sh\necho "$*" >>"$SHIP_REC"\n[ -z "$BUILD_FAIL" ]\n' >"$s/w/tools/locked.sh"
printf '#!/bin/sh\nexit 0\n' >"$s/w/tools/det-build.sh"
cat >"$s/w/tools/ab-bytes.sh" <<'EOF'
#!/bin/sh
echo "ab $*" >>"$SHIP_REC"
[ -z "$AB_REFUSE" ] || { echo "ab-bytes --base: $AB_REFUSE" >&2; exit 2; }
[ -z "$AB_REPLAY" ] || echo "ab-bytes --base: A = wave t's abc, $AB_REPLAY"
echo "ab-bytes full=$AB_FULL_OK" >>"$SHIP_REC"
mkdir -p "$SHIP_KEEP" && : >"$SHIP_KEEP/b.regress.txt"
for e in $AB_FAILS; do echo "FAIL    $e   toy" >>"$SHIP_KEEP/b.regress.txt"; done
echo "ab-bytes: ${AB_CH:-0} DIFF, ${AB_ERR:-0} ERROR of 2 entries; kept in $SHIP_KEEP"
echo "ab-bytes: trailer (tools/wave-declared.sh): AB-Entries: 2 selected, ${AB_CH:-0} changed: ${AB_LIST:-} "
EOF
# ab-needed: AN_PICKS on stdout (none: skip, exit 3), AN_ALL adds its ALL line
printf '#!/bin/sh\n[ -n "$AN_ALL" ] && echo "ab-needed: ALL: toy" >&2\n[ -n "$AN_PICKS$AN_ALL" ] || { echo skip; exit 3; }\nfor e in $AN_PICKS; do echo $e; done\n' >"$s/w/tools/ab-needed.sh"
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
export SHIP_REC=$s/rec SHIP_KEEP=$s/keep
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
check "ship: ... prepush only: no A/B, no B build, no trailer commit" 0 bash -c "$(declare -f sg); s='$s'; [ \"\$(cat '$SHIP_REC')\" = prepush ] && [ \$(sg rev-list --count $fixsha..HEAD) = 0 ]"
check "ship: ... the line kept in out/ship.log" 0 grep -q ' SHIP fix-a .* pushed$' "$s/w/out/ship.log"
ship X=1 -- --det
check "ship --det: prepush first, then B built under locked.sh, then ab-bytes --base over every det entry" 0 bash -c "grep -qx 'ab --base target/sim/replay d1 d2' '$SHIP_REC' && head -n 1 '$SHIP_REC' | grep -qx prepush && sed -n 2p '$SHIP_REC' | grep -q '^build nice -n 10 cargo build'"
check "ship --det: ... its trailer committed and pushed" 0 bash -c "$(declare -f sg pushed); s='$s'; pushed && sg log -1 --format=%B | grep -qx 'AB-Entries: 2 selected, 0 changed:' && grep -q ' SHIP fix-a .*pushed; AB-Entries: 2 selected, 0 changed:' '$s/last'"
ship AB_CH=1 AB_LIST=d1 -- --det
check "ship --det: moved det entries are its proof, not a stop" 0 bash -c "$(declare -f sg); s='$s'; grep -q ' SHIP fix-a ' '$s/last' && sg log -1 --format=%B | grep -qx 'AB-Entries: 2 selected, 1 changed: d1'"
ship AB_REPLAY="replayed for 2 of 2: this branch changes data/det/q.convars (every key hashes data/)" -- --det
check "ship --det: an A --base replays is named in the SHIP line" 0 grep -q ' SHIP fix-a .*(A replayed for 2 of 2: this branch changes data/det/q.convars (every key hashes data/))' "$s/last"
ship AB_REFUSE="2 of 2 entries miss wave t's seed (e.g. d1): bakes changed after the seed (e.g. out/truth/x)" -- --det
check "ship --det: a --base refusal's cause is the SHIP-STOP line" 0 grep -q "SHIP-STOP .*A/B gave no result: ab-bytes --base: 2 of 2 .*bakes changed after the seed (e.g. out/truth/x)" "$s/last"
ship AB_ERR=1 -- --det
check "ship --det: an A/B ERROR stops it, after one prepush" 0 bash -c "grep -q 'SHIP-STOP .*A/B: 0 DIFF, 1 ERROR' '$s/last' && [ \$(grep -cx prepush '$SHIP_REC') = 1 ]"
ship PP_FAIL=1 -- --det
check "ship --det: a prepush FAIL stops it before the B build or A/B" 0 bash -c "grep -q 'SHIP-STOP .*prepush: trailers FAIL' '$s/last' && ! grep -q '^ab \|^build ' '$SHIP_REC'"
ship AN_PICKS="e2 d1" -- --det
check "ship --det: ab-needed's live picks join the det entries in one A/B (its det picks aren't doubled)" 0 \
  bash -c "grep -qx 'ab --base target/sim/replay d1 d2 e2' '$SHIP_REC' && grep -qx 'ab-bytes full=' '$SHIP_REC' && grep -q ' SHIP fix-a ' '$s/last'"
ship AN_PICKS="e2" AB_FAILS="e2 d2" -- --det
check "ship --det: a live entry B fails stops it, named, before the trailer commit (a det FAIL doesn't)" 0 \
  bash -c "grep -q 'SHIP-STOP .*A/B: live WORSE: e2 (' '$s/last' && [ \$(grep -cx prepush '$SHIP_REC') = 1 ]"
ship AN_ALL=1 -- --det
check "ship --det: ab-needed ALL A/Bs every live entry, past the full-A/B refusal" 0 \
  bash -c "grep -qx 'ab --base target/sim/replay d1 d2 e1 e2 e3' '$SHIP_REC' && grep -qx 'ab-bytes full=1' '$SHIP_REC'"
ship QC_FAIL=1 -- --det
check "ship --det: a quickcheck FAIL stops it before any lock, build or A/B, naming it" 0 \
  bash -c "grep -q 'SHIP-STOP .*quickcheck: porttags lint FAIL' '$s/last' && [ ! -s '$SHIP_REC' ]"
ship BUILD_FAIL=1 -- --det
check "ship --det: a failed build stops it before the A/B" 0 bash -c "grep -q 'SHIP-STOP .*build failed' '$s/last' && ! grep -q '^ab ' '$SHIP_REC'"
ship X=1 -- --vector
check "ship --vector: fnlocal, prepush, every vector test, fnlocal --status on it; no B build or A/B" 0 \
  bash -c "[ \"\$(grep -v '^porttags-build' '$SHIP_REC' | cut -d' ' -f1-3 | paste -sd'|' -)\" = 'porttags fnlocal|prepush|vector-check out/ship/fix-a/vectors|porttags fnlocal --status' ] && ! grep -q '^ab \|^build ' '$SHIP_REC'"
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
check "ship --vector: the wave baseline vector-check used reaches fnlocal --status; the SHIP line carries each proof" 0 \
  bash -c "grep -q '^porttags fnlocal --status out/ship/fix-a/vectors/status.json --baseline out/ship/fix-a/vectors/baseline.json$' '$SHIP_REC' && grep -q ' SHIP fix-a .* pushed; vectors pass: A.B (improved 0->3)$' '$s/last'"
ship X=1 -- --vector
check "ship --vector: ... and no --baseline when vector-check found none" 0 grep -q '^porttags fnlocal --status out/ship/fix-a/vectors/status.json$' "$SHIP_REC"
ship QC_FAIL=1 -- --vector
check "ship --vector: a quickcheck FAIL stops it before fnlocal" 0 bash -c "grep -q 'SHIP-STOP .*quickcheck' '$s/last' && [ ! -s '$SHIP_REC' ]"
ship X=1 -- --vector --dry
check "ship --vector --dry: proves, then stops before prepush" 0 \
  bash -c "grep -q 'SHIP-DRY .*would prepush, and push; vectors pass: A.B,C.D' '$s/last' && ! grep -qx prepush '$SHIP_REC'"
ship X=1 -- --det --vector
check "ship: --det with --vector is usage (2)" 0 grep -qx 2 "$s/rc"
mkdir -p "$s/w/out/wave-daemon" && echo "fix-a 0123456789abcdef" >"$s/w/out/wave-daemon/queue.txt"
ship X=1
check "ship: a branch in the daemon's queue re-ships under its name, the SHIP line asking for a re-queue" 0 \
  bash -c "grep -q ' SHIP fix-a .* pushed; was queued at 012345678: re-queue (tools/wave-daemon.sh add fix-a)$' '$s/last'"
rm "$s/w/out/wave-daemon/queue.txt"
mkdir -p "$s/w/out/merge-wave/20990101-000000" "$s/w/out/regress" && : >"$s/w/out/merge-wave/20990101-000000/merge-fix-a.txt"
: >"$s/w/out/regress/.merge-pending.$$"
ship X=1
check "ship: a branch in the running wave stops it, before any work" 0 \
  bash -c "grep -q 'SHIP-STOP .*in the running wave .*; ship again (same name) after it ends' '$s/last' && [ ! -s '$SHIP_REC' ]"
rm "$s/w/out/regress/.merge-pending.$$"
ship X=1
check "ship: ... not once that wave has ended" 0 grep -q ' SHIP fix-a .* pushed$' "$s/last"
rm -rf "${s:?}/w/out/merge-wave"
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
check "ship --dry: stops before prepush" 0 bash -c "grep -q 'SHIP-DRY .*would prepush, and push' '$s/last' && [ ! -s '$SHIP_REC' ]"
ship X=1 -- --det --dry
check "ship --det --dry: stops before the commit" 0 bash -c "$(declare -f sg); s='$s'; grep -q 'SHIP-DRY .*would prepush, commit .AB-Entries: 2 selected, 0 changed:' '$s/last' && [ \$(sg rev-parse HEAD) = '$fixsha' ]"
printf '[replay.det]\nframes = 32\n"world.sav" = "w1"\n' >"$s/w/data/regress/det-boot-w1.toml"
printf '[replay.det]\nframes = 9\n"world.sav" = "w1"\nmin_det_prefix = 3\n' >"$s/w/data/regress/d3.toml"
sg add -A && sg commit -q -m boot && fixsha=$(sg rev-parse HEAD)
ship AB_CH=1 AB_LIST=det-boot-w1 -- --det
check "ship --det: a world under BOOT_FRAMES A/Bs only its det-boot entry" 0 grep -qx 'ab --base target/sim/replay d1 d2 det-boot-w1' "$SHIP_REC"
check "ship --det: ... and its DIFF declares the world's skipped entries" 0 bash -c "$(declare -f sg); s='$s'; sg log -1 --format=%B | grep -qx 'AB-Entries: 2 selected, 2 changed: d3,det-boot-w1'"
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
