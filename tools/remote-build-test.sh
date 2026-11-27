#!/usr/bin/env bash
# tools/remote-build-host.sh's orphan kill and host slot cap, run locally (fake HOME, stub cargo/sccache);
# sourced by tools/wave-tools-test.sh (needs its $wt, $d, check). No ssh, no buildbox.
h=$d-rbuild
rm -rf "${h:?}" && mkdir -p "$h/home" "$h/bin" "$h/src/co" || exit 2
printf '#!/bin/sh\nexec sleep "${STUB_S:-300}"\n' >"$h/bin/cargo"
printf '#!/bin/sh\nexit 0\n' >"$h/bin/sccache"
chmod +x "$h/bin/cargo" "$h/bin/sccache"
: >"$h/src/co.files"
J=$h/home/rsf-build/jobs
hs() { HOME=$h/home PATH=$h/bin:$PATH RBUILD_ORPHAN_S=4 bash "$wt/tools/remote-build-host.sh" "$@"; }
start() { local id=$1; shift; STUB_S=$1 hs start "$id" "$h/src/co" c0 false "$2" build; }
# one host slot: the last job's shell holds it a moment past its rc file
next() { within 5 flock -n "$h/home/rsf-build/slot1.lock" true && start "$@"; }
within() { local n=$(($1 * 5)); shift; while [ $n -gt 0 ]; do "$@" && return 0; sleep 0.2; n=$((n - 1)); done; return 1; }
cargo_up() { [ -s "$J/$1.cpid" ] && kill -0 "$(cat "$J/$1.cpid")" 2>/dev/null; }
cargo_gone() { [ -s "$J/$1.cpid" ] && ! kill -0 "$(cat "$J/$1.cpid")" 2>/dev/null && [ -s "$J/$1.rc" ]; }
# attach <id>: a `wait` whose stdin stays open while a holder process lives, like remote-build.sh's fifo
attach() {
  mkfifo "$h/$1.hb"
  (exec 4<>"$h/$1.hb"; exec sleep 300) &
  echo $! >"$h/$1.holder"
  hs wait "$1" <"$h/$1.hb" >"$h/$1.out" 2>&1 &
  echo $! >"$h/$1.waiter"
}
# not inside check: its $( ) subshell can't wait on our children
waiter_rc() { wait "$(cat "$h/$1.waiter")"; }

start o1 300 2 && attach o1
check "remote-build-host: an attached job runs" 0 within 5 cargo_up o1
kill "$(cat "$h/o1.holder")"
check "remote-build-host: its client killed, the job cancels itself" 0 within 15 cargo_gone o1
check "remote-build-host: the orphan cancel is logged" 0 grep -q 'no client attached for [0-9]* s: cancelling' "$J/o1.log"
check "remote-build-host: the wait exits on stdin EOF" 0 within 5 sh -c '! kill -0 "$1" 2>/dev/null' _ "$(cat "$h/o1.waiter")"

next n1 300 2
check "remote-build-host: a job never attached to cancels itself" 0 within 15 cargo_gone n1

next a1 7 2 && attach a1
waiter_rc a1; wrc=$?
check "remote-build-host: an attached job outliving the grace finishes, rc 0" 0 test "$wrc" = 0
check "remote-build-host: ...and is not cancelled" 1 grep -q 'no client attached' "$J/a1.log"
kill "$(cat "$h/a1.holder")" 2>/dev/null

next s1 300 5 && attach s1
check "remote-build-host: 1 job however many slots the client asks for" 74 start s2 300 5
check "remote-build-host: the refusal names the 1 slot" 0 grep -q 'all 1 buildbox slots busy' <(start s3 300 5 2>&1)
hs cancel s1; kill "$(cat "$h/s1.holder")" 2>/dev/null
check "remote-build-host: a cancelled job ends" 0 within 10 cargo_gone s1
left() { find /proc -mindepth 2 -maxdepth 2 -name cwd -lname "$h/*" 2>/dev/null | cut -d/ -f3; }
check "remote-build-host: nothing left running in the toy checkout" 0 within 60 sh -c '[ -z "$(find /proc -mindepth 2 -maxdepth 2 -name cwd -lname "$1/*" 2>/dev/null)" ]' _ "$h"
for p in $(left); do echo "left: $(ps -o pid=,ppid=,args= -p "$p" | cut -c1-160)"; done
