#!/usr/bin/env bash
# tools/mem-admit.py under tools/locked.sh, on a private copy with a fake memory cgroup (52 GiB high, $1 GiB used); the
# jobs are sleeps, so a holder's whole peak stays reserved. Sourced by tools/wave-tools-test.sh (needs $wt, $d, check). ~1 min.
q=$d-mem
export MEM_PEAK_HEAVY_G=13.5
rm -rf "${q:?}" && mkdir -p "$q/tools" "$q/out/regress" "$q/cg" || exit 2
cp "$wt"/tools/{locked.sh,lock-lib.sh,out-check.sh,lock-class.sh,mem-admit.py} "$q/tools/"
printf '#!/bin/sh\nexit 0\n' | tee "$q/tools/disk-guard.sh" >"$q/tools/out-census.sh"
chmod +x "$q"/tools/*.sh
mem() { printf 'anon %s\nshmem %s\nfile 9\n' $((($1 - 1) * 1073741824)) 1073741824 >"$q/cg/memory.stat"; echo $((${2:-52} * 1073741824)) >"$q/cg/memory.high"; : >"$q/rec"; : >"$q/out/.locks.log"; }
# ml <job> <seconds> <class> [VAR=x…]: one hold that stamps its start and end
ml() {
  local j=$1 s=$2 c=$3
  shift 3
  (cd "$q" && env -u LOCK_PRIO -u LOCK_SAME_TREE -u RSF_HELD_LOCKS -u RSF_GATE_HELD -u LOCK_PUSH -u LOCK_IDLE GATE_REMOTE=0 MEM_CGROUP="$q/cg" \
    LOCK_REPORT_S=3600 "$@" timeout 40 tools/locked.sh "$c" sh -c "echo $j \$(date +%s.%N) >>rec; sleep $s; echo $j-end \$(date +%s.%N) >>rec" 2>>"$q/err")
}
at() { awk -v j="$1" '$1 == j { print $2 }' "$q/rec"; }
before() { awk -v a="$(at "$1")" -v b="$(at "$2")" 'BEGIN { exit !(a && b && a <= b) }'; }

mem 10
ml A 3 heavy & sleep 1; ml B 1 heavy; wait
check "mem-admit: two heavy jobs run together when both peaks fit (10 + 2 x 13.5 of 48)" 0 before B A-end
mem 26
ml A 3 heavy & sleep 1; ml B 1 heavy; wait
check "mem-admit: the second waits when the first hasn't grown yet (26 + 2 x 13.5; the 2026-12-13 stall)" 0 before A-end B
check "mem-admit: the wait and its reason are logged, then the grant" 0 \
  bash -c "grep -qE '^mem wait heavy .* needs 13.5 GiB; 26.0 used \+ 13.5 reserved of 48.0; holders: heavy pid' '$q/out/.locks.log' && grep -qE '^mem got heavy .* after [0-9]+ s' '$q/out/.locks.log'"
check "mem-admit: no wait record is left" 0 test -z "$(ls "$q"/out/.mem/wait.* 2>/dev/null)"
mem 20
ml V 4 vanilla & sleep 0.5; ml A 3 heavy & sleep 1; ml B 1 heavy; wait
check "mem-admit: a vanilla server counts beside a heavy job" 0 before A V-end
check "mem-admit: ... and a second heavy one waits for either (20 + 4 + 2 x 13.5)" 0 before A-end B

mem 10
ml S 2 synth & sleep 0.5; ml T 0 synth; wait
check "mem-admit: one synth at a time" 0 before S-end T
mem 33
ml S 3 synth & sleep 1; ml A 0 heavy; wait
check "mem-admit: a synth's reserve holds a heavy job back (33 + 2.5 + 13.5)" 0 before S-end A

# light: 8 short jobs at once, only held slots reserve, and a waiting heavy job doesn't stop them until it has waited long
mem 10
for i in 1 2 3 4 5 6 7 8; do ml "L$i" 3 light & done; sleep 2; ml L9 0 light; wait
check "mem-admit: 8 light jobs at once, the 9th waits" 0 bash -c "[ \$(awk '/^L[1-8] / { if (\$2 > s) s = \$2 } /^L[1-8]-end/ { if (!e || \$2 < e) e = \$2 } END { print (s < e) }' '$q/rec') = 1 ] && awk '/^L9 / { n = \$2 } /^L[1-8]-end/ { if (!e || \$2 < e) e = \$2 } END { exit !(n >= e) }' '$q/rec'"
mem 44
ml A 0 light & ml B 0 light; wait
check "mem-admit: light jobs fit where no heavy one does (44 + 2 x 1.5)" 0 test -n "$(at A)$(at B)"
mem 30
ml A 4 heavy & sleep 1; ml H 0 heavy LOCK_PRIO=1 & sleep 1; ml L 0 light; wait
check "mem-admit: a light job passes a waiting heavy one" 0 before L H
mem 30
ml A 4 heavy & sleep 1; ml H 0 heavy LOCK_PRIO=1 & sleep 1; ml L 0 light MEM_LIGHT_RANK_S=0; wait
check "mem-admit: ... but not one that has waited MEM_LIGHT_RANK_S" 0 before H L

# jobs that can't run fail, they don't hang
mem 5 12
check "mem-admit: a peak over the limit fails at once (79)" 79 ml A 0 heavy
check "mem-admit: ... its command never ran, and the log says never fits" 0 bash -c "[ ! -s '$q/rec' ] && grep -q '^mem fail heavy .* never fits' '$q/out/.locks.log'"
mem 40
check "mem-admit: no room and no job left to wait for fails after MEM_STUCK_S (79)" 79 ml A 0 heavy MEM_STUCK_S=2
ml V 8 vanilla & sleep 1
check "mem-admit: a wait ends at MEM_MAX_S (79)" 79 ml A 0 heavy MEM_MAX_S=2
wait

# nested holds: a capture that compiles waits for nobody but others; two of them can't wait for each other
mem 33
nv() { (cd "$q" && env -u LOCK_PRIO -u RSF_HELD_LOCKS MEM_CGROUP="$q/cg" LOCK_REPORT_S=3600 timeout 30 tools/locked.sh vanilla \
  sh -c 'sleep 1; exec tools/locked.sh heavy sleep 1' 2>>"$q/err"); }
check "mem-admit: the reserve of a hold we run inside doesn't block us (33 + 13.5)" 0 nv
mem 31
nv2() { local a b; nv & a=$!; nv & b=$!; wait "$a" && wait "$b"; }
check "mem-admit: two captures that each compile both finish (31 + 4 + 13.5)" 0 nv2

# a gate that waits for memory goes first: a later, smaller job that would fit holds back
mem 30
ml A 4 heavy & sleep 1; ml G 1 gate LOCK_PRIO=1 & sleep 1.5; ml V 0 vanilla; wait
check "mem-admit: a waiting gate isn't passed by a smaller job (30 + 13.5 + 13.3, V needs 4)" 0 before G V

# a waiter that was refused and then outranked in its own queue no longer asks: it holds nobody back (the 2026-12-13 deadlock)
waiter() { local f; for f in "$q"/out/.mem/wait.*; do echo "${f##*.}"; done; }
mem 30
ml A 4 heavy & sleep 1; ml B 1 heavy MEM_RANK_S=0 & sleep 1
ml P 1 heavy LOCK_PUSH_HEAVY=1 MEM_RANK_S=0 & sleep 0.5; ml P2 1 heavy LOCK_PUSH_HEAVY=1 MEM_RANK_S=0 & ml V 0 vanilla MEM_RANK_S=0; wait
check "mem-admit: push builds and a vanilla pass a plain heavy that was refused first, as soon as there is room" 0 \
  awk -v a="$(at A-end)" -v p="$(at P)" -v v="$(at V)" 'BEGIN { exit !(p && v && p - a < 8 && v - a < 8) }'
check "mem-admit: ... and it runs after them, in the heavy queue's order" 0 before P2 B

# a paused waiter stops holding others back after MEM_STALE_S, and keeps its age for when it asks again
mem 30
ml A 4 heavy & sleep 1; ml B 0 heavy MEM_RANK_S=0 & sleep 1.5
b=$(waiter); kill -STOP "$b"; age=$(jq .since "$q/out/.mem/wait.$b")
ml V 0 vanilla MEM_RANK_S=0 MEM_STALE_S=3
check "mem-admit: a job that fits waits behind a live waiter, not behind one silent for MEM_STALE_S" 0 \
  awk -v v="$(at V)" -v a="$age" 'BEGIN { exit !(v - a > 2.5 && v - a < 8) }'
check "mem-admit: ... whose place and age are kept" 0 test "$(jq .since "$q/out/.mem/wait.$b")" = "$age"
kill -CONT "$b"; wait
check "mem-admit: ... and it runs once it asks again" 0 test -n "$(at B)"

# the watchdog: room for the first waiter, yet nothing admitted
mem 30
ml A 2 heavy & sleep 1; ml B 0 heavy MEM_RANK_S=0 & sleep 0.7
b=$(waiter); kill -STOP "$b"
ml V 0 vanilla MEM_RANK_S=0 MEM_STALE_S=60 MEM_STALL_S=2 & sleep 7
check "mem-admit: the log says who blocks whom when the first waiter fits and nothing is admitted" 0 \
  grep -qE "^mem stuck heavy [0-9]+ locker=$b .* covers its 13.5 GiB.*vanilla pid [0-9]+: behind heavy pid $b" "$q/out/.locks.log"
check "mem-admit: ... once per LOCK_REPORT_S" 0 test "$(grep -c '^mem stuck' "$q/out/.locks.log")" = 1
kill -CONT "$b"; wait

# holders that reserved nothing: a script copy from before the check, and a slot parked by hand
mem 26
(cd "$q" && exec flock -o out/.heavy.lock sh -c 'echo O $(date +%s.%N) >>rec; sleep 3; echo O-end $(date +%s.%N) >>rec') & sleep 1
ml B 1 heavy; wait
check "mem-admit: an older copy's heavy job counts with its whole peak" 0 before O-end B
ln -sfn .heavy.lock "$q/out/.heavy2.lock"
(cd "$q" && exec flock -o out/.heavy.lock sleep 2) & sleep 0.5
check "mem-admit: .heavy2.lock linked to .heavy.lock: an older copy gets no second heavy slot" 1 flock -n "$q/out/.heavy2.lock" true
wait
rm -f "$q/out/.heavy2.lock"
touch "$q/out/.heavyb.lock"
flock -n "$q/out/.heavyb.lock" tail -f /dev/null & park=$!
sleep 0.5
check "mem-admit: a slot parked with tail -f /dev/null reserves nothing" 0 ml B 0 heavy
pkill -P "$park" 2>/dev/null; wait "$park" 2>/dev/null

peaks() { python3 -I - "$q/tools/mem-admit.py" <<'E'
import importlib.util, sys
s = importlib.util.spec_from_file_location("m", sys.argv[1]); m = importlib.util.module_from_spec(s); s.loader.exec_module(m)
p = lambda c, w: round(m.peak(c, w.split()) / 2**30, 1)
got = [p("gate", "target/sim/replay regress run --update -j 7"), p("gate", "x/replay regress run -j 7 --accept why a b"),
       p("gate", "env LOCK_GATE_JMAX=3 tools/ab-bytes.sh A B -j 6"), p("vanilla", "tools/truth-run.sh"), p("vanilla", "botfarm --run --vanillas 2"),
       p("synth", "mono-oracle synth out/oracle/inputs"), p("light", "tools/fn-check.sh -j 4")]
print(got); sys.exit(got != [13.3, 3.8, 5.7, 4.0, 8.0, 2.5, 1.5])
E
}
check "mem-admit: a gate's reserve follows -j, its entry count and lane2's cap; a capture's its servers" 0 peaks
unset -f mem ml at before waiter nv nv2 peaks
unset MEM_PEAK_HEAVY_G
