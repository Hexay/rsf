#!/usr/bin/env bash
# tools/locked.sh's gate classes and `left` line (rule: its header) on a toy root with a stub disk-guard;
# sourced by tools/script-tests.sh (needs its $wt, $d, check). No real lock taken (~20 s).
q=$d-gateclass
rm -rf "${q:?}" && mkdir -p "$q/tools" "$q/out" || exit 2
cp "$wt/tools/locked.sh" "$wt/tools/lock-lib.sh" "$wt/tools/lock-class.sh" "$wt/tools/out-check.sh" "$q/tools/"
printf '#!/bin/sh\nexit 0\n' >"$q/tools/disk-guard.sh"
chmod +x "$q/tools/disk-guard.sh"
gk() { (cd "$q" && LOCK_REPORT_S=600 exec "$q/tools/locked.sh" gate "$@"); }
# mark <tag>: a gate hold that appends its tag to $q/order
mark() { gk sh -c 'echo "$1" >>"$2"; sleep 0.3' _ "$1" "$q/order"; }
# race <age_s> <tag:env…>…: one 3 s holder, then each tag queued 1 s apart with its env; prints the serve order
race() {
  local age=$1 a; shift
  : >"$q/order"
  LOCK_AGE_S=$age LOCK_CLASS=full gk sleep 3 & sleep 0.5
  for a in "$@"; do
    # shellcheck disable=SC2086
    env LOCK_AGE_S="$age" ${a#*:} bash -c "$(declare -f gk mark); q=$q; mark ${a%%:*}" & sleep 1
  done
  wait
  tr '\n' ' ' <"$q/order"
}
check "gate class: a small passes a waiting full" 0 test "$(race 3600 F:LOCK_CLASS=full S:LOCK_ENTRIES=3)" = "S F "
check "gate class: a full past LOCK_AGE_S blocks later smalls" 0 test "$(race 1 F:LOCK_CLASS=full S:LOCK_ENTRIES=3)" = "F S "
check "gate class: a wave beats a small and a full" 0 test "$(race 3600 F:LOCK_CLASS=full S:LOCK_ENTRIES=3 W:LOCK_PRIO=1)" = "W S F "
check "gate class: a med passes a waiting full" 0 test "$(race 3600 F:LOCK_CLASS=full M:LOCK_ENTRIES=20)" = "M F "
check "gate class: med and small are FIFO together" 0 test "$(race 3600 M:LOCK_ENTRIES=20 S:LOCK_ENTRIES=3)" = "M S "
check "gate class: a full past LOCK_AGE_S blocks later meds" 0 test "$(race 1 F:LOCK_CLASS=full M:LOCK_ENTRIES=20)" = "F M "
logged() { local t; for t in 'med 20' 'small 3' full wave; do grep -qE "^gate [0-9]+ [0-9]+ [0-9]+ rc=0 [^ ]+ \[$t\] " "$q/out/.locks.log" || return 1; done; }
check "gate class: each hold logs its class and count (med, small, full, wave)" 0 logged
LOCK_CLASS=full gk sleep 3 & sleep 0.5
check "gate class: a queued request killed by timeout (124)" 124 timeout 1.5 env LOCK_ENTRIES=2 LOCK_REPORT_S=600 "$q/tools/locked.sh" gate true
wait
check "gate class: ... logs left with its wait and class" 0 grep -qE '^left gate [0-9]+ [0-9]+ waited=[12] [^ ]+ \[small 2\] true$' "$q/out/.locks.log"
check "gate class: a served hold logs no left" 0 test "$(grep -c '^left ' "$q/out/.locks.log")" = 1
# small lane: a stub det-twice.sh records LOCK_GATE_JMAX; under a 3 s full holder a small one runs at once
printf '#!/bin/sh\necho "jmax=${LOCK_GATE_JMAX:-none}" >>"%s/lane"\n' "$q" >"$q/tools/det-twice.sh"
chmod +x "$q/tools/det-twice.sh"
lane() { : >"$q/lane"; LOCK_CLASS=full gk sleep 3 & sleep 0.5; timeout 2 env "$@" bash -c "$(declare -f gk); q=$q; gk $q/tools/det-twice.sh A B e1 e2"; local rc=$?; wait; cat "$q/lane"; return $rc; }
check "gate lane2: a small det-twice runs beside a full hold, -j capped at 3" 0 test "$(lane LOCK_X=1)" = "jmax=3"
check "gate lane2: a wave's small det-twice waits for the main slot (124)" 124 lane LOCK_PRIO=1
check "gate lane2: a declared-full det-twice waits (124)" 124 lane LOCK_CLASS=full
lane_behind() { : >"$q/lane"; LOCK_CLASS=full gk sleep 3 & sleep 0.5; LOCK_ENTRIES=3 gk true & sleep 0.5; timeout 2 bash -c "$(declare -f gk); q=$q; gk $q/tools/det-twice.sh A B e1 e2"; local rc=$?; wait; cat "$q/lane"; return $rc; }
check "gate lane2: an older small that can't use it doesn't hold it" 0 test "$(lane_behind)" = "jmax=3"
check "gate lane2: logged [lane2]" 0 grep -qE '^gate [0-9]+ [0-9]+ [0-9]+ rc=0 [^ ]+ \[lane2\] \[small 2\] ' "$q/out/.locks.log"
# a small `replay regress run|pin` uses lane2 too, its -j capped at 3; a stub replay records its args
printf '#!/bin/sh\necho "$*" >>"%s/lane"\n' "$q" >"$q/replay"
chmod +x "$q/replay"
lanecmd() { : >"$q/lane"; LOCK_CLASS=full gk sleep 3 & sleep 0.5; timeout 2 bash -c "$(declare -f gk); q=$q; gk $*"; local rc=$?; wait; cat "$q/lane"; return $rc; }
check "gate lane2: a 2-entry regress run, -j 6 capped at 3" 0 test "$(lanecmd "$q/replay" regress run -j 6 e1 e2)" = "regress run -j 3 e1 e2"
check "gate lane2: a regress run without -j gets -j 3" 0 test "$(lanecmd "$q/replay" regress run e1)" = "regress run -j 3 e1"
check "gate lane2: a regress pin runs beside a full hold" 0 test "$(lanecmd "$q/replay" regress pin out/botfarm/x e1)" = "regress pin out/botfarm/x e1"
check "gate lane2: a 13-entry (med) regress run beside a full hold, -j 3" 0 \
  test "$(lanecmd "$q/replay" regress run $(seq -f e%g 13))" = "regress run -j 3 $(seq -f e%g 13 | tr '\n' ' ' | sed 's/ $//')"
check "gate lane2: a 101-entry regress run waits (124)" 124 lanecmd "$q/replay" regress run $(seq -f e%g 101)
check "gate lane2: a med det-twice runs beside a full hold, -j capped at 3" 0 test "$(lane LOCK_ENTRIES=20)" = "jmax=3"
# a pending wave (.merge-pending.<live pid>): smalls keep lane2, everything else yields
pend() { : >"$q/lane"; mkdir -p "$q/out/regress" && : >"$q/out/regress/.merge-pending.$$"; timeout 2 env "$@" bash -c "$(declare -f gk); q=$q; gk $q/tools/det-twice.sh A B e1 e2"; local rc=$?; rm -f "$q/out/regress/.merge-pending.$$"; cat "$q/lane"; return $rc; }
check "gate lane2: a small det-twice runs while a wave is pending, -j 3" 0 test "$(pend LOCK_ENTRIES=2)" = "jmax=3"
check "gate lane2: ... a med waits (124)" 124 pend LOCK_ENTRIES=20
pend_behind() {
  : >"$q/lane"; mkdir -p "$q/out/regress" && : >"$q/out/regress/.merge-pending.$$"
  timeout 3 env LOCK_ENTRIES=20 bash -c "$(declare -f gk); q=$q; gk $q/tools/det-twice.sh A B e1 e2" & local mp=$!; sleep 0.5
  timeout 2 env LOCK_ENTRIES=2 bash -c "$(declare -f gk); q=$q; gk $q/tools/det-twice.sh A B e1 e2"; local rc=$?
  kill "$mp" 2>/dev/null; wait; rm -f "$q/out/regress/.merge-pending.$$"; cat "$q/lane"; return $rc
}
check "gate lane2: ... a small behind a yielding med still gets lane2" 0 test "$(pend_behind)" = "jmax=3"
# a small-1 one-vanilla botfarm capture (fix-recapture) uses lane2; a stub botfarm records its args
mkdir -p "$q/bf" && printf '#!/bin/sh\necho "$*" >>"%s/lane"\n' "$q" >"$q/bf/botfarm" && chmod +x "$q/bf/botfarm"
bfcap() { LOCK_ENTRIES=1 lanecmd "$q/bf/botfarm" --run rc-x "$@"; }
check "gate lane2: a 1-entry botfarm --run capture runs beside a full hold" 0 test "$(bfcap --vanillas 1)" = "--run rc-x --vanillas 1"
check "gate lane2: ... --vanillas 2 waits (124)" 124 bfcap --vanillas 2
check "gate lane2: ... declared 2 entries waits (124)" 124 env LOCK_ENTRIES=2 bash -c "$(declare -f lanecmd gk); q=$q; lanecmd $q/bf/botfarm --run rc-x"
ol() { (. "$q/tools/lock-class.sh" && one_vanilla_run "$@"); }
check "one_vanilla_run: task botfarm -- --run" 0 ol task botfarm -- --run x --vanillas=1
check "one_vanilla_run: no --run (a hunt's other forms) is not one" 1 ol x/botfarm triage hunt-3
med_free() { : >"$q/lane"; timeout 2 env LOCK_ENTRIES=20 bash -c "$(declare -f gk); q=$q; gk $q/tools/det-twice.sh A B e1 e2"; cat "$q/lane"; }
check "gate lane2: a med takes a free main slot, not the lane" 0 test "$(med_free)" = "jmax=none"
check "gate class: an unreadable count is refused at once (2)" 2 timeout 1 "$q/tools/locked.sh" gate sh -c 'exit 0'
check "gate class: ... and says how to declare it" 0 grep -q 'declare LOCK_ENTRIES=<n>' <("$q/tools/locked.sh" gate true 2>&1)
check "gate class: a wave's unreadable count is let through" 0 env LOCK_PRIO=1 LOCK_REPORT_S=600 "$q/tools/locked.sh" gate true
nest() { env LOCK_ENTRIES=1 LOCK_REPORT_S=600 "$q/tools/locked.sh" vanilla "$q/tools/locked.sh" gate sh -c 'exit 0'; }
check "gate class: LOCK_ENTRIES passes through a vanilla hold to its inner gate call" 0 nest
check "gate class: ... which logs it as small 1" 0 grep -qE '^gate [0-9]+ [0-9]+ [0-9]+ rc=0 [^ ]+ \[small 1\] sh -c' "$q/out/.locks.log"
check "gate class: a botfarm repro capture is small 1" 0 bash -c ". '$q/tools/lock-class.sh' && test \"\$(gate_class nice -n 10 target/sim/botfarm repro run --probes p)\" = 'small 1'"
check "gate class: task repro:run is small 1" 0 bash -c ". '$q/tools/lock-class.sh' && test \"\$(gate_class task repro:run -- x)\" = 'small 1'"
check "gate class: an undeclared botfarm triage is refused (2)" 2 bash -c ". '$q/tools/lock-class.sh' && gate_class target/sim/botfarm triage hunt-2 2>/dev/null"
# `task regress -- <names>` (a stub task on PATH records its args): small ones use lane2 with -j 3 after `--`
mkdir -p "$q/bin" && printf '#!/bin/sh\necho "$*" >>"%s/lane"\n' "$q" >"$q/bin/task" && chmod +x "$q/bin/task"
check "gate lane2: task regress -- e1 e2 --fresh runs beside a full hold, -j 3" 0 \
  test "$(PATH=$q/bin:$PATH lanecmd task regress -- e1 e2 --fresh)" = "regress -- -j 3 e1 e2 --fresh"
l2c() { (. "$q/tools/lock-class.sh" && lane2_cmd 3 "$@" && echo "${l2[*]}"); }
check "lane2_cmd: -j 2 kept" 0 test "$(l2c nice -n 10 x/replay regress run -j 2 e1)" = "nice -n 10 x/replay regress run -j 2 e1"
check "lane2_cmd: det-twice untouched" 0 test "$(l2c x/tools/det-twice.sh A B e1)" = "x/tools/det-twice.sh A B e1"
gc() { (. "$q/tools/lock-class.sh" && gate_class "$@"); }
check "gate class: det-twice entries read off the command" 0 test "$(gc nice -n 10 /x/tools/det-twice.sh /b out -j 3 e1 e2 e3)" = "small 3"
check "gate class: a whole-set det-twice is full" 0 test "$(gc /x/tools/det-twice.sh /b out -j 3)" = full
check "gate class: a named regress run is small" 0 test "$(gc env A=1 target/sim/replay regress run -j 3 --accept 'why' e1 e2 e3)" = "small 3"
check "gate class: a whole-set regress run is full" 0 test "$(gc target/sim/replay regress run -j 3 --update)" = full
check "gate class: 13 named entries are med" 0 test "$(gc target/sim/replay regress run $(seq -f e%g 13))" = "med 13"
check "gate class: 101 named entries are full, counted" 0 test "$(gc target/sim/replay regress run $(seq -f e%g 101))" = "full 101"
check "gate class: LOCK_CLASS=full keeps the count" 0 test "$(LOCK_CLASS=full gc target/sim/replay regress run e1 e2)" = "full 2"
check "gate class: task regress -- names, flags skipped" 0 test "$(gc task regress -- e1 e2 --fresh --accept 'a b')" = "small 2"
check "gate class: task regress -- 20 names is med" 0 test "$(gc task regress -- $(seq -f e%g 20))" = "med 20"
check "gate class: a whole-set task regress is full" 0 test "$(gc task regress -- --update)" = full
check "gate class: a declared small over 12 is refused (2)" 2 env LOCK_CLASS=small LOCK_ENTRIES=13 "$q/tools/locked.sh" gate true
check "gate class: a declared small without a count is refused (2)" 2 env LOCK_CLASS=small "$q/tools/locked.sh" gate true
# a prepush [push] build hold is prio 1 but has no lane2: it never calls lock-class.sh's small_lane (db174be8d printed `small_lane: command not found`)
check "locked.sh: a [push] build hold runs clean (rc 0, no stderr)" 0 test "$(cd "$q" && LOCK_REPORT_S=600 LOCK_PUSH=1 tools/locked.sh build true 2>&1)" = ""
check "locked.sh: ... and is logged as [push]" 0 grep -qE "^build [0-9]+ [0-9]+ [0-9]+ rc=0 [^ ]+ \[push\] true$" "$q/out/.locks.log"
