#!/usr/bin/env bash
# buildbox share (remote-host-lib.sh gate_room): the remote gate's -j and slot beside a remote build, and the build's
# floor beside a gate; run locally (fake HOME, stub ab-bytes/cargo). Sourced by tools/wave-tools-test.sh (needs its
# $wt, $d, check). No ssh, no buildbox.
s=$d-rshare
rm -rf "${s:?}" && mkdir -p "$s/home/rsf-build/jobs" "$s/home/rsf-gate/tree/tools" "$s/home/rsf-gate/tree/out/regress" \
  "$s/home/rsf-gate/bin" "$s/bin" "$s/src/co" || exit 2
printf '#!/bin/sh\necho "AB_J=$AB_J"\necho "args=$*"\n' >"$s/home/rsf-gate/tree/tools/ab-bytes.sh"
printf '#!/bin/sh\nexec sleep 300\n' >"$s/bin/cargo"
printf '#!/bin/sh\nexit 0\n' >"$s/bin/sccache"
chmod +x "$s/home/rsf-gate/tree/tools/ab-bytes.sh" "$s/bin/cargo" "$s/bin/sccache"
: >"$s/src/co.files"
room() { (. "$wt/tools/remote-host-lib.sh" && gate_room "$@"); }
room17() { BB_CAP_GB=17 room "$@"; }
check "gate_room: alone, AB_J" 0 test "$(room 28000 0 0)" = 4
check "gate_room: beside a build at its peak, -j 2 under 20 GB" 0 test "$(room 12000 1 16384)" = 2
check "gate_room: a young build's unspent reserve counts against the floor" 1 room 20000 1 2000
check "gate_room: no -j fits beside a build under 17 GB" 0 grep -q 'no room' <(room17 28000 1 16384)
check "gate_room: the floor's refusal names MemAvailable" 0 grep -q 'MemAvailable 9 GB' <(room 9500 0 0)

within() { local n=$(($1 * 5)); shift; while [ $n -gt 0 ]; do "$@" && return 0; sleep 0.2; n=$((n - 1)); done; return 1; }
held() { ! flock -n "$1" true; }
unheld() { flock -n "$1" true; }
# small numbers so the real MemAvailable and load never matter: alone -j 3, beside a build -j 2
gh() { HOME=$s/home BB_CAP_GB=3 BB_BUILD_GB=1 BB_JOB_MB=1000 RGATE_MEM_MIN_GB=0 RGATE_LOAD_MAX=100000 bash "$wt/tools/remote-gate-host.sh" "$@"; }
done_rc() { [ -s "$s/home/rsf-gate/jobs/$1.rc" ]; }
slot=$s/home/rsf-build/slot1.lock glock=$s/home/rsf-gate/gate.lock
gh start g1 a b x
check "remote-gate-host: alone, the job ends" 0 within 10 done_rc g1
check "remote-gate-host: alone, it runs at its room (-j 3)" 0 grep -q '^AB_J=3$' "$s/home/rsf-gate/jobs/g1.log"
(exec 9>"$slot"; flock 9; exec sleep 300) &
holder=$!
within 10 held "$slot" && within 5 unheld "$glock"
check "remote-gate-host: the probe passes beside a remote build" 0 gh probe
gh start g2 a b x
check "remote-gate-host: beside a build, the job ends" 0 within 10 done_rc g2
check "remote-gate-host: beside a build, -j 2" 0 grep -q '^AB_J=2$' "$s/home/rsf-gate/jobs/g2.log"
# rf-wallrt (2026-12-08): the slot flag overwrote $b and ab-bytes got "0" as replay B
check "remote-gate-host: ab-bytes gets both binaries, alone and beside a build" 0 \
  test "$(grep -h '^args=' "$s/home/rsf-gate/jobs/g1.log" "$s/home/rsf-gate/jobs/g2.log" | sort -u)" = "args=a b x"
check "remote-gate-host: ...and says so" 0 grep -q 'beside a remote build' "$s/home/rsf-gate/jobs/g2.log"
kill "$holder"

bh() { HOME=$s/home PATH=$s/bin:$PATH RBUILD_ORPHAN_S=4 bash "$wt/tools/remote-build-host.sh" "$@"; }
bstart() { bh start "$1" "$s/src/co" c0 false 1 build; }
bfloor() { BB_BUILD_GB=100000 bstart "$1" 2>&1; }
bopen() { BB_BUILD_GB=0 RBUILD_MEM_MIN_GB=0 bstart "$1"; }
within 5 unheld "$slot"
(exec 8>"$glock"; flock 8; exec sleep 300) &
gholder=$!
within 10 held "$glock"
check "remote-build-host: beside a gate, refused under the floor" 74 bfloor b1
check "remote-build-host: ...naming MemAvailable" 0 grep -q 'beside the remote gate' <(bfloor b1)
check "remote-build-host: beside a gate, starts above the floor" 0 bopen b2
within 5 test -s "$s/home/rsf-build/jobs/b2.cpid" && bh cancel b2
kill "$gholder"
