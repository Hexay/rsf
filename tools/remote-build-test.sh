#!/usr/bin/env bash
# tools/remote-build-host.sh's orphan kill and host slot cap, run locally (fake HOME, stub cargo/sccache);
# sourced by tools/script-tests.sh (needs its $wt, $d, check). No ssh, no buildbox.
h=$d-rbuild
rm -rf "${h:?}" && mkdir -p "$h/home" "$h/bin" "$h/src/co" || exit 2
cat >"$h/bin/cargo" <<'EOF'
#!/bin/sh
[ -n "${STUB_EXE:-}" ] && { echo "{\"reason\":\"compiler-artifact\",\"executable\":\"$PWD/$STUB_EXE\"}"; exit 0; }
exec sleep "${STUB_S:-300}"
EOF
printf '#!/bin/sh\nexit 0\n' >"$h/bin/sccache"
chmod +x "$h/bin/cargo" "$h/bin/sccache"
: >"$h/src/co.files"
J=$h/home/rsf-build/jobs
# the host's memory and disk stalls come from toy files: enough memory and no stall unless a test says otherwise
for g in 4 40; do echo "MemAvailable: $((g * 1048576)) kB" >"$h/mem$g"; done
for p in 10 80; do printf 'some avg10=0.00 avg60=90.00 total=0\nfull avg10=0.00 avg60=%s.00 total=0\n' $p >"$h/io$p"; done
hs() { HOME=$h/home PATH=$h/bin:$PATH RBUILD_ORPHAN_S=4 RBUILD_STALL_S=4 RBUILD_MEMINFO=$h/mem${MEM:-40} RBUILD_IOPRESSURE=$h/io${IO:-10} bash "$wt/tools/remote-build-host.sh" "$@"; }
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

# the executable list is relative to the target dir remote-build.sh fetches from, also for a crate outside the root
# workspace (fix-thrown's rsf-physx build came back absolute, so never fetched)
exe_rel() { next "$1" 0 2 && attach "$1" && waiter_rc "$1"; kill "$(cat "$h/$1.holder")" 2>/dev/null; cat "$J/$1.exe"; }
check "remote-build-host: a workspace bin is listed relative to target/" 0 \
  test "$(STUB_EXE=target/release/protogen exe_rel e1)" = release/protogen
check "remote-build-host: an rsf-physx bin relative to its own target/" 0 \
  test "$(STUB_EXE=crates/rsf-physx/target/release/drop-spike exe_rel e2)" = release/drop-spike
check "remote-build-host: a --manifest-path workspace's test exe relative to its own target/" 0 \
  test "$(STUB_EXE=tools/mono-oracle/target/sim/deps/mono_oracle-1a2b exe_rel e3)" = sim/deps/mono_oracle-1a2b
# the client side: which workspace buildbox builds (it runs cargo at its checkout root)
dry() { (cd "$wt/$1" && RBUILD_DRY_ARGS=1 "$wt/tools/remote-build.sh" "${@:2}" | head -n 1); }
check "remote-build: run inside tools/mono-oracle, buildbox gets its --manifest-path" 0 \
  test "$(dry tools/mono-oracle build --release)" = "build --manifest-path tools/mono-oracle/Cargo.toml --release"
check "remote-build: --manifest-path=X is sent relative to the checkout" 0 \
  test "$(dry . build --manifest-path="$wt/tools/mono-oracle/Cargo.toml")" = "build --manifest-path tools/mono-oracle/Cargo.toml"
check "remote-build: the root workspace gets no --manifest-path" 0 test "$(dry crates build -p replay)" = "build -p replay"
# rsf-io include!s out/emit/rsf-io/*.rs (gitignored): synced as data, or its emit build fails on buildbox
inc=$(cd "$wt" && git grep -lF '/out/emit/rsf-io/traits.rs' -- '*.rs' | head -n 1)
[ -n "$inc" ] && [ -e "$wt/out/emit/rsf-io/traits.rs" ] &&
  check "remote-build: an out/ file the build include!s is synced" 0 \
    grep -q ' emit/rsf-io/traits\.rs' <(cd "$wt" && RBUILD_DRY_ARGS=1 tools/remote-build.sh build -p rsf-io | grep '^data: ')

low_start() { MEM=4 start m1 300 2; }
check "remote-build-host: no job with less free memory than one needs" 74 low_start
low_probe() { MEM=4 hs probe; }
within 5 flock -n "$h/home/rsf-build/slot1.lock" true
check "remote-build-host: a probe with too little memory and no job of ours says unusable" 74 low_probe
IO=80 next t0 7 2 && attach t0
waiter_rc t0; wrc=$?
check "remote-build-host: a busy disk alone, with memory left, cancels nothing" 0 test "$wrc" = 0
kill "$(cat "$h/t0.holder")" 2>/dev/null
RBUILD_STALL_GB=100 IO=80 next t1 300 2 && attach t1
waiter_rc t1; wrc=$?
check "remote-build-host: a job on a stalled host is cancelled and ends with 74" 0 test "$wrc" = 74
check "remote-build-host: ...its cargo is gone" 0 within 5 cargo_gone t1
kill "$(cat "$h/t1.holder")" 2>/dev/null

next s1 300 5 && attach s1
check "remote-build-host: 1 job however many slots the client asks for" 74 start s2 300 5
check "remote-build-host: the refusal names the 1 slot" 0 grep -q 'all 1 buildbox slots busy' <(start s3 300 5 2>&1)
check "remote-build-host: ...but usable while our own job holds the memory" 0 low_probe
hs cancel s1; kill "$(cat "$h/s1.holder")" 2>/dev/null
check "remote-build-host: a cancelled job ends" 0 within 10 cargo_gone s1
left() { find /proc -mindepth 2 -maxdepth 2 -name cwd -lname "$h/*" 2>/dev/null | cut -d/ -f3; }
check "remote-build-host: nothing left running in the toy checkout" 0 within 60 sh -c '[ -z "$(find /proc -mindepth 2 -maxdepth 2 -name cwd -lname "$1/*" 2>/dev/null)" ]' _ "$h"
for p in $(left); do echo "left: $(ps -o pid=,ppid=,args= -p "$p" | cut -c1-160)"; done
