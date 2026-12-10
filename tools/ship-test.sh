#!/usr/bin/env bash
# tools/ship.sh on a toy origin + branch with stub ab-needed/locked.sh/ab-bytes/prepush.
# Sourced by tools/wave-tools-test.sh (needs $d, $wt, check).
s=$d-ship
rm -rf "${s:?}" && mkdir -p "$s" || exit 2
git init -q --bare "$s/origin.git" && git clone -q "$s/origin.git" "$s/w" 2>/dev/null
sg() { git -C "$s/w" "$@"; }
sg config user.email t@t && sg config user.name t
mkdir -p "$s/w/tools" "$s/w/data/regress" && cp "$wt/tools/ship.sh" "$s/w/tools/"
touch "$s/w/data/regress/"{e1,e2,e3}.toml && printf '[replay.det]\nframes = 1\n' >"$s/w/data/regress/d1.toml"
cat >"$s/w/tools/ab-needed.sh" <<'EOF'
#!/bin/sh
[ "$1" = --draw ] && { head -n "$2"; exit 0; }
[ -n "$NEED_SKIP" ] && { echo "skip: $NEED_SKIP"; exit 3; }
[ -n "$NEED_ALL" ] && { ls data/regress | sed 's/\.toml$//'; exit 0; }
echo e1; echo e2
EOF
printf '#!/bin/sh\necho "$*" >>"$SHIP_REC"\n[ -z "$BUILD_FAIL" ]\n' >"$s/w/tools/locked.sh"
printf '#!/bin/sh\nexit 0\n' >"$s/w/tools/det-build.sh"
cat >"$s/w/tools/ab-bytes.sh" <<'EOF'
#!/bin/sh
echo "ab $*" >>"$SHIP_REC"
[ -z "$AB_REFUSE" ] || { echo "ab-bytes --base: $AB_REFUSE" >&2; exit 2; }
[ -z "$AB_REPLAY" ] || echo "ab-bytes --base: A = wave t's abc, $AB_REPLAY"
echo "ab-bytes: ${AB_CH:-0} DIFF, ${AB_ERR:-0} ERROR of 2 entries; kept in x"
echo "ab-bytes: trailer (tools/wave-declared.sh): AB-Entries: 2 selected, ${AB_CH:-0} changed: ${AB_LIST:-} "
EOF
printf '#!/bin/sh\n[ -z "$PP_FAIL" ] || { echo "trailers FAIL: toy"; exit 1; }\necho "prepush PASS"\n' >"$s/w/tools/prepush.sh"
chmod +x "$s/w/tools/"*.sh
echo out/ >"$s/w/.gitignore" && echo base >"$s/w/f.txt"
sg add -A && sg commit -q -m base && sg branch -M master && sg push -q origin master
sg checkout -q -b fix-a && echo fix >"$s/w/g.txt" && sg add -A && sg commit -q -m fix
fixsha=$(sg rev-parse HEAD)
export SHIP_REC=$s/rec
# ship [env…] [-- args]: from the fix commit, a fresh run; its stdout's last line in $s/last, rc in $s/rc
ship() {
  sg reset -q --hard "$fixsha"; sg push -q -f origin :fix-a 2>/dev/null; : >"$SHIP_REC"
  (cd "$s/w" && env "$@" tools/ship.sh >"$s/out" 2>&1); echo $? >"$s/rc"; tail -n 1 "$s/out" >"$s/last"
}
pushed() { [ "$(git -C "$s/origin.git" rev-parse -q --verify fix-a)" = "$(sg rev-parse HEAD)" ]; }

ship X=1
check "ship: a clean run pushes, its last line SHIP" 0 bash -c "grep -q ' SHIP fix-a ' '$s/last' && grep -qx 0 '$s/rc'"
check "ship: ... the A/B is ab-bytes --base on ab-needed's set" 0 grep -qx 'ab --base target/sim/replay e1 e2' "$SHIP_REC"
check "ship: ... B built under locked.sh first" 0 grep -q '^build nice -n 10 cargo build' "$SHIP_REC"
check "ship: ... the trailer committed and pushed" 0 bash -c "$(declare -f sg pushed); s='$s'; pushed && sg log -1 --format=%B | grep -qx 'AB-Entries: 2 selected, 0 changed:'"
check "ship: ... the line kept in out/ship.log" 0 grep -q ' SHIP fix-a .*pushed; AB-Entries: 2 selected, 0 changed:' "$s/w/out/ship.log"
ship NEED_ALL=1
check "ship: ALL over every entry: A/B every det entry + ab-needed's draw over the rest" 0 grep -qx 'ab --base target/sim/replay d1 e1 e2 e3' "$SHIP_REC"
check "ship: ... the SHIP line says so" 0 grep -q ' SHIP fix-a .*(ALL fallback: 1 det + 3 tripwire; the wave measures the rest)' "$s/last"
ship NEED_SKIP="no covered tag"
check "ship: a skip commits AB-Skip" 0 bash -c "$(declare -f sg); s='$s'; sg log -1 --format=%B | grep -qx 'AB-Skip: no covered tag'"
check "ship: ... and no A/B or B build (prepush's cargo stage is the one build)" 0 test ! -s "$SHIP_REC"
ship AB_CH=1 AB_LIST=e1
check "ship: moved entries stop it (1), uncommitted, unpushed" 0 bash -c "$(declare -f sg pushed); s='$s'; grep -qx 1 '$s/rc' && grep -q 'SHIP-STOP .*moved entries: 2 selected, 1 changed: e1' '$s/last' && [ \$(sg rev-parse HEAD) = '$fixsha' ] && ! pushed"
ship AB_CH=1 AB_LIST=e1 SHIP_CHANGED_OK=1
check "ship: SHIP_CHANGED_OK=1 commits the movers in the trailer" 0 bash -c "$(declare -f sg); s='$s'; grep -q ' SHIP fix-a ' '$s/last' && sg log -1 --format=%B | grep -qx 'AB-Entries: 2 selected, 1 changed: e1'"
ship AB_REPLAY="replayed for 2 of 2: this branch changes data/det/q.convars (every key hashes data/)"
check "ship: an A --base replays is named in the SHIP line" 0 grep -q ' SHIP fix-a .*(A replayed for 2 of 2: this branch changes data/det/q.convars (every key hashes data/))' "$s/last"
ship AB_REFUSE="2 of 2 entries miss wave t's seed (e.g. e1): bakes changed after the seed (e.g. out/truth/x)"
check "ship: a --base refusal's cause is the SHIP-STOP line" 0 grep -q "SHIP-STOP .*A/B gave no result: ab-bytes --base: 2 of 2 .*bakes changed after the seed (e.g. out/truth/x)" "$s/last"
ship AB_ERR=1
check "ship: an A/B ERROR stops it" 0 grep -q 'SHIP-STOP .*A/B: 0 DIFF, 1 ERROR' "$s/last"
ship PP_FAIL=1
check "ship: a prepush FAIL stops it, unpushed, naming it" 0 bash -c "$(declare -f sg pushed); s='$s'; grep -q 'SHIP-STOP .*prepush: trailers FAIL: toy' '$s/last' && ! pushed"
ship BUILD_FAIL=1
check "ship: a failed build stops it before the A/B" 0 bash -c "grep -q 'SHIP-STOP .*build failed' '$s/last' && ! grep -q '^ab ' '$SHIP_REC'"
sg reset -q --hard "$fixsha"; (cd "$s/w" && tools/ship.sh --dry >"$s/out" 2>&1)
check "ship: --dry stops before the commit" 0 bash -c "$(declare -f sg); s='$s'; tail -n 1 '$s/out' | grep -q 'SHIP-DRY .*would commit .AB-Entries: 2 selected, 0 changed:' && [ \$(sg rev-parse HEAD) = '$fixsha' ]"
echo dirty >>"$s/w/g.txt"; (cd "$s/w" && tools/ship.sh >"$s/out" 2>&1)
check "ship: uncommitted changes stop it" 0 grep -q 'SHIP-STOP .*uncommitted changes' "$s/out"
sg checkout -q -- g.txt
# a conflicting master: the merge is aborted, nothing left half-merged
sg checkout -q master && echo master >"$s/w/g.txt" && sg add -A && sg commit -q -m m && sg push -q origin master && sg checkout -q fix-a
ship X=1
check "ship: a conflict with origin/master stops it, merge aborted" 0 bash -c "$(declare -f sg); s='$s'; grep -q 'SHIP-STOP .*conflicts' '$s/last' && ! sg rev-parse -q --verify MERGE_HEAD >/dev/null"
