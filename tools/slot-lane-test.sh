#!/usr/bin/env bash
# tools/locked.sh slot lanes and tools/rustc-wrap.sh's rsf_server gate on private copies (stub remote-build.sh, toy
# crates, rustc slowed 4 s; no real slot, build dir lock or buildbox touched); sourced by tools/wave-tools-test.sh
# (needs its $wt, $d, check). ~1.5 min.
k=$d-slots
rm -rf "${k:?}" && mkdir -p "$k/tools" "$k/out" || exit 2
cp "$wt"/tools/{locked.sh,lock-lib.sh,out-check.sh,rustc-wrap.sh,lock-class.sh,disk-guard.sh,out-prune.sh,rm-out.sh,out-census.sh} "$k/tools/"
printf '#!/bin/sh\n[ "$1" = --probe ] && exit 0\nexec "$@"\n' >"$k/tools/remote-build.sh"
chmod +x "$k"/tools/*.sh

# Lanes: one local, one remote slot. R0 holds the remote slot 8 s; R1 (remote-only) queues first, then L (local-only),
# then R2. L gets the free local slot at once though R1 heads the queue; R1 still takes the remote slot before R2.
job() { (cd "$k" && env BUILD_SLOTS=1 REMOTE_SLOTS=1 LOCK_REPORT_S=3600 "${@:2}" tools/locked.sh build sh -c "echo $1 \$(date +%s.%N) >>out/got; sleep \${HOLD:-1}") & }
lanes() {
  local t
  (
    unset LOCK_PRIO LOCK_SAME_TREE RBUILD_PREFER LOCK_REMOTE_OK RBUILD_SLOT RSF_HELD_LOCKS
    : >"$k/out/got"
    job R0 LOCK_REMOTE_OK=1 RBUILD_PREFER=remote-only HOLD=8; sleep 1
    job R1 LOCK_REMOTE_OK=1 RBUILD_PREFER=remote-only; sleep 1
    date +%s.%N >"$k/out/t"; job L; sleep 1
    job R2 LOCK_REMOTE_OK=1 RBUILD_PREFER=remote-only
    wait
  )
}
got() { awk -v j="$1" '$1 == j { print $2 }' "$k/out/got"; }
lanes
check "slot lanes: a local-only waiter behind a remote-only head gets the local slot at once" 0 \
  awk -v a="$(got L)" -v t="$(cat "$k/out/t")" 'BEGIN { exit !(a - t < 3) }'
check "slot lanes: remote lane FIFO, R1 before R2" 0 awk -v a="$(got R1)" -v b="$(got R2)" 'BEGIN { exit !(a < b) }'
check "slot lanes: remote-only jobs ran in the remote slot" 0 grep -q '\[remote\]' "$k/out/.locks.log"

# Push class: one slot held 4 s; A (plain) queues, then P (LOCK_PUSH=1, prepush) passes it; nested calls don't inherit it
(
  unset LOCK_PRIO LOCK_SAME_TREE RBUILD_PREFER LOCK_REMOTE_OK RBUILD_SLOT RSF_HELD_LOCKS LOCK_PUSH
  : >"$k/out/got"
  job H HOLD=4; sleep 1
  job A; sleep 1
  (cd "$k" && env BUILD_SLOTS=1 REMOTE_SLOTS=0 LOCK_REPORT_S=3600 LOCK_PUSH=1 tools/locked.sh build \
    sh -c 'echo P $(date +%s.%N) ${LOCK_PUSH:-unset} >>out/got') &
  wait
)
check "push class: a prepush hold passes an earlier plain build" 0 awk -v a="$(got A)" -v p="$(got P)" 'BEGIN { exit !(p < a) }'
check "push class: its command doesn't see LOCK_PUSH" 0 grep -q '^P .* unset$' "$k/out/got"
(
  unset LOCK_PRIO LOCK_SAME_TREE RBUILD_PREFER LOCK_REMOTE_OK RBUILD_SLOT RSF_HELD_LOCKS LOCK_PUSH
  : >"$k/out/got"
  job H HOLD=5; sleep 1
  job A LOCK_PLAIN_AGE_S=2; sleep 1
  job P LOCK_PUSH=1
  wait
)
check "build aging: a plain build past LOCK_PLAIN_AGE_S goes before a later push" 0 awk -v a="$(got A)" -v p="$(got P)" 'BEGIN { exit !(a && a < p) }'
check "push class: logged [push]" 0 grep -qE '^build [0-9]+ [0-9]+ [0-9]+ rc=0 [^ ]+ \[push\] sh -c' "$k/out/.locks.log"

# Idle class: one slot held 4 s; I (LOCK_IDLE=1) queues, then plain A passes it; nested calls keep it
(
  unset LOCK_PRIO LOCK_SAME_TREE RBUILD_PREFER LOCK_REMOTE_OK RBUILD_SLOT RSF_HELD_LOCKS LOCK_PUSH LOCK_IDLE
  : >"$k/out/got"
  job H HOLD=4; sleep 1
  (cd "$k" && env BUILD_SLOTS=1 REMOTE_SLOTS=0 LOCK_REPORT_S=3600 LOCK_IDLE=1 tools/locked.sh build \
    sh -c 'echo I $(date +%s.%N) ${LOCK_IDLE:-unset} >>out/got') &
  sleep 1
  job A
  wait
)
check "idle class: a later plain build passes an idle one" 0 awk -v a="$(got A)" -v i="$(got I)" 'BEGIN { exit !(a < i) }'
check "idle class: its command keeps LOCK_IDLE" 0 grep -q '^I .* 1$' "$k/out/got"
# the gate first: while it builds (a live .merge-building mark) the others get one heavy slot together, the gate any free
# one, and idle jobs no new build or heavy slot, nor while a push is queued
# hj <job> <class> [VAR=x…]: a hold of HOLD seconds that stamps its start, then its end as <job>-end
hj() {
  local j=$1 c=$2
  shift 2
  (cd "$k" && env -u LOCK_PRIO -u LOCK_SAME_TREE -u RSF_HELD_LOCKS -u LOCK_IDLE -u LOCK_PUSH REMOTE_SLOTS=0 LOCK_REPORT_S=3600 "$@" \
    timeout 40 tools/locked.sh "$c" sh -c "echo $j \$(date +%s.%N) >>out/got; sleep \${HOLD:-0}; echo $j-end \$(date +%s.%N) >>out/got") &
}
le() { awk -v a="$(got "$1")" -v b="$(got "$2")" 'BEGIN { exit !(a && b && a <= b) }'; }
gmark=$k/out/regress/.merge-building.$$
mkdir -p "$k/out/regress" "$k/out/fastgate"
(
  : >"$k/out/got"; : >"$gmark"
  hj A heavy HOLD=4; sleep 1; hj B heavy; hj G heavy LOCK_PRIO=1 HOLD=1
  wait
)
check "gate first: while it builds, a second agent heavy waits for the first" 0 le A-end B
check "gate first: ... and the gate takes the other slot at once" 0 le G A-end
(
  : >"$k/out/got"
  hj G heavy LOCK_PRIO=1 HOLD=4; sleep 1; hj A heavy
  wait
)
check "gate first: an agent's one heavy runs beside the gate's" 0 le A G-end
(
  : >"$k/out/got"
  hj I build LOCK_IDLE=1; sleep 2; rm -f "$gmark"; echo "M $(date +%s.%N)" >>"$k/out/got"
  wait
)
check "gate first: an idle build waits for the building gate" 0 le M I
(
  : >"$k/out/got"; echo on >"$k/out/fastgate/enabled"; echo "b sha" >"$k/out/fastgate/queue.txt"; echo $$ >"$k/out/fastgate/pid"
  hj I heavy LOCK_IDLE=1; hj A heavy; sleep 2; : >"$k/out/fastgate/queue.txt"; echo "M $(date +%s.%N)" >>"$k/out/got"
  wait
)
check "gate first: an idle heavy waits while a push is queued" 0 le M I
check "gate first: ... a plain one doesn't" 0 le A M
(
  : >"$k/out/got"; echo "b sha" >"$k/out/fastgate/queue.txt"; echo 999999999 >"$k/out/fastgate/pid"
  hj I heavy LOCK_IDLE=1; sleep 3; echo "M $(date +%s.%N)" >>"$k/out/got"
  wait
)
check "gate first: a queue without a live daemon holds nobody" 0 le I M
(
  : >"$k/out/got"; : >"$gmark"
  hj D heavy LOCK_IDLE=1 LOCK_IDLE_S=3; hj I heavy LOCK_IDLE=1; sleep 6; rm -f "$gmark"; echo "M $(date +%s.%N)" >>"$k/out/got"
  wait
)
check "idle deadline: past LOCK_IDLE_S it runs though a gate still builds" 0 le D M
check "idle deadline: ... one without it still waits" 0 le M I
(
  : >"$k/out/got"
  hj A heavy HOLD=3; sleep 1; hj B heavy
  wait
)
check "gate first: with no gate two agents' heavies run together" 0 le B A-end
rm -f "$k/out/fastgate"/{enabled,queue.txt,pid}

# heavy order, one slot held 5 s by H: A (plain), then P (a push build's nested heavy), then G (the gate) queue
horder() { # horder <age s>
  : >"$k/out/got"
  hj H heavy HEAVY_SLOTS=1 HOLD=5; sleep 1
  hj A heavy HEAVY_SLOTS=1 LOCK_PLAIN_AGE_S="$1"; sleep 1
  (cd "$k" && env -u LOCK_PRIO -u LOCK_SAME_TREE -u RSF_HELD_LOCKS -u LOCK_IDLE REMOTE_SLOTS=0 HEAVY_SLOTS=1 LOCK_PUSH=1 \
    timeout 40 tools/locked.sh build tools/locked.sh heavy \
    sh -c 'echo P $(date +%s.%N) "${LOCK_PUSH:-}${LOCK_PUSH_HEAVY:-unset}" >>out/got') &
  sleep 1; hj G heavy HEAVY_SLOTS=1 LOCK_PRIO=1
  wait
}
order() { awk '$1 ~ /^[GPA]$/ { printf "%s", $1 }' "$k/out/got"; }
(horder 1200)
check "heavy push: the gate, then the push, then the earlier plain one" 0 test "$(order)" = GPA
check "heavy push: its command sees neither variable" 0 grep -q '^P .* unset$' "$k/out/got"
check "heavy push: logged [push]" 0 grep -qE '^heavy [0-9]+ [0-9]+ [0-9]+ rc=0 [^ ]+ \[push\] sh -c' "$k/out/.locks.log"
(horder 2)
check "heavy push: a plain one past LOCK_PLAIN_AGE_S goes before the later push, after the gate" 0 test "$(order)" = GAP
check "heavy push: no ticket left behind" 0 test -z "$(ls "$k/out/.locks.queue/heavy")"
(cd "$k" && env -u LOCK_PRIO -u RSF_HELD_LOCKS REMOTE_SLOTS=0 LOCK_PUSH=1 tools/locked.sh build tools/locked.sh synth true)
check "heavy push: another class inside a push build stays plain" 1 grep -q '^synth .*\[push\]' "$k/out/.locks.log"
check "heavy push: ... and ran" 0 grep -q '^synth .* rc=0 ' "$k/out/.locks.log"
unset -f hj le horder order
check "idle class: logged [idle]" 0 grep -qE '^build [0-9]+ [0-9]+ [0-9]+ rc=0 [^ ]+ \[idle\] sh -c' "$k/out/.locks.log"

# detab: one holder; a second det A/B waits for it; detab under a held gate is refused (order detab → gate)
(
  unset LOCK_PRIO LOCK_SAME_TREE RBUILD_PREFER LOCK_REMOTE_OK RBUILD_SLOT RSF_HELD_LOCKS
  : >"$k/out/got"
  for j in 1 2; do (cd "$k" && LOCK_REPORT_S=3600 tools/locked.sh detab sh -c "echo s$j \$(date +%s.%N) >>out/got; sleep 3; echo e$j \$(date +%s.%N) >>out/got") & done
  wait
)
check "detab: two det A/Bs don't overlap" 0 awk '{ t[$1] = $2 } END { exit !((t["s2"] >= t["e1"]) || (t["s1"] >= t["e2"])) }' "$k/out/got"
check "detab: logged" 0 test "$(grep -c '^detab ' "$k/out/.locks.log")" = 2
check "detab: requested under a held gate is refused (78)" 78 bash -c "cd '$k' && RSF_HELD_LOCKS=gate tools/locked.sh detab true"

# A wave caps agents' local build slots (4 here): 1 while it builds, none once pending; WAVE_*_SLOTS override
capped() { # capped <building|pending> [env…]: how many of 4 jobs (6 s each; waiters take a slot ~1 s apart) start in 5 s
  local m t
  sleep 60 & m=$!
  mkdir -p "$k/out/regress" && : >"$k/out/regress/.merge-$1.$m"
  : >"$k/out/got"; t=$(date +%s.%N)
  (
    unset LOCK_PRIO LOCK_SAME_TREE RBUILD_PREFER LOCK_REMOTE_OK RBUILD_SLOT RSF_HELD_LOCKS
    for j in 1 2 3 4; do
      (cd "$k" && env BUILD_SLOTS=4 REMOTE_SLOTS=0 LOCK_REPORT_S=3600 "${@:2}" timeout 14 tools/locked.sh build sh -c "echo c$j \$(date +%s.%N) >>out/got; sleep 6") &
    done
    wait
  )
  kill "$m"; rm -f "$k/out/regress/.merge-$1.$m"
  awk -v t="$t" '$2 - t < 5 { n++ } END { print n + 0 }' "$k/out/got"
}
check "wave caps: no wave, all 4 slots" 0 test "$(capped none)" = 4
check "wave caps: 1 agent build slot while a wave builds" 0 test "$(capped building)" = 1
check "wave caps: none once it is pending (gate priority)" 0 test "$(capped pending)" = 0
check "wave caps: WAVE_PENDING_SLOTS=3 restores the old 3" 0 test "$(capped pending WAVE_PENDING_SLOTS=3)" = 3
check "wave caps: WAVE_BUILD_SLOTS=0 waits out the build" 0 test "$(capped building WAVE_BUILD_SLOTS=0)" = 0
check "wave caps: WAVE_PENDING_SLOTS=1 lets 1 through" 0 test "$(capped pending WAVE_PENDING_SLOTS=1)" = 1
# out/.wave-pending, the trial's switch
wp() { echo "$1" >"$k/out/.wave-pending"; capped "${2:-pending}"; rm -f "$k/out/.wave-pending"; }
now=$(date +%s)
check "wave trial: a live file lets 1 through during the replays" 0 test "$(wp "1 $((now + 600))")" = 1
check "wave trial: ... and changes nothing while the gate builds" 0 test "$(wp "1 $((now + 600))" building)" = 1
for c in "1 $((now - 1))" "1 $((now + 200000))" "1" "3 $((now + 600))" "1 x" ""; do
  check "wave trial: '${c/$now/now}' means 0" 0 test "$(wp "$c")" = 0
done
# one in all: H, granted before the replays on the 2nd slot, uses it up though the 1st slot is free
sleep 60 & wm=$!
echo "1 $((now + 600))" >"$k/out/.wave-pending"
(
  unset LOCK_PRIO LOCK_SAME_TREE RBUILD_PREFER LOCK_REMOTE_OK RBUILD_SLOT RSF_HELD_LOCKS LOCK_PUSH LOCK_IDLE
  : >"$k/out/got"
  one() { (cd "$k" && env BUILD_SLOTS=2 REMOTE_SLOTS=0 LOCK_REPORT_S=3600 timeout 40 tools/locked.sh build \
    sh -c "echo $1 \$(date +%s.%N) >>out/got; sleep $2; echo $1-end \$(date +%s.%N) >>out/got") & }
  one F 2; sleep 0.5; one H 6; sleep 1; : >"$k/out/regress/.merge-pending.$wm"; sleep 1.5; one A 1
  until grep -q A-end "$k/out/got"; do sleep 0.2; done
)
kill "$wm"; rm -f "$k/out/regress/.merge-pending.$wm" "$k/out/.wave-pending"
check "wave trial: a build from before the replays counts as the one" 0 awk -v a="$(got A)" -v h="$(got H-end)" 'BEGIN { exit !(a && h && a >= h) }'
unset -f wp
# Virtual slots: <n> live heavy waiters lend n extra build slots (at most BUILD_VIRTUAL); how many of 7 jobs (10 s each) start in 8 s
vslots() {
  local m t i
  sleep 60 & m=$!
  mkdir -p "$k/out/.locks.queue/heavy"
  for ((i = 0; i < $1; i++)); do : >"$k/out/.locks.queue/heavy/1.$i.$m"; done
  : >"$k/out/got"; t=$(date +%s.%N)
  (
    unset LOCK_PRIO LOCK_SAME_TREE RBUILD_PREFER LOCK_REMOTE_OK RBUILD_SLOT RSF_HELD_LOCKS
    for j in 1 2 3 4 5 6 7; do
      (cd "$k" && env BUILD_SLOTS=4 REMOTE_SLOTS=0 LOCK_REPORT_S=3600 "${@:2}" timeout 20 tools/locked.sh build sh -c "echo v$j \$(date +%s.%N) >>out/got; sleep 10") &
    done
    wait
  )
  kill "$m"; rm -f "$k/out/.locks.queue/heavy/1."*".$m"
  awk -v t="$t" '$2 - t < 8 { n++ } END { print n + 0 }' "$k/out/got"
}
check "virtual slots: no heavy waiter, 4 slots" 0 test "$(vslots 0)" = 4
check "virtual slots: one heavy waiter lends a 5th" 0 test "$(vslots 1)" = 5
check "virtual slots: three lend at most BUILD_VIRTUAL (2)" 0 test "$(vslots 3)" = 6
check "virtual slots: BUILD_VIRTUAL=0 turns it off" 0 test "$(vslots 3 BUILD_VIRTUAL=0)" = 4

# rustc-wrap gate: toy rsf-server trees w1-w3 and rsf-other o1-o2; peak concurrency from the slow rustc's own stamps.
cat >"$k/slow-rustc" <<'EOF'
#!/bin/bash
case " $* " in *" --crate-name rsf_server "* | *" --crate-name rsf_other "*)
  echo "start $(date +%s.%N)" >>"$SLOT_LOG"; sleep 4; echo "end $(date +%s.%N)" >>"$SLOT_LOG" ;; esac
exec rustc "$@"
EOF
chmod +x "$k/slow-rustc"
toy() {
  mkdir -p "$k/$1/src" "$k/$1/.cargo"
  printf '[package]\nname = "%s"\nversion = "0.1.0"\nedition = "2021"\n[workspace]\n' "$2" >"$k/$1/Cargo.toml"
  echo 'pub fn f() {}' >"$k/$1/src/lib.rs"
  printf '[build]\nrustc-wrapper = "%s"\n' "$k/tools/rustc-wrap.sh" >"$k/$1/.cargo/config.toml"
}
for i in 1 2 3; do toy "w$i" rsf-server; done
for i in 1 2; do toy "o$i" rsf-other; done
peak() { sort -k2,2n -k1,1 "$k/$1.times" | awk '$1 == "start" { n++; if (n > m) m = n } $1 == "end" { n-- } END { print m + 0 }'; }
# scenario <name> <tree>:L|B…   L = inside `locked.sh build`, B = bare cargo; one heavy slot, two build slots
scenario() {
  local name=$1 spec
  shift
  (
    export RUSTC=$k/slow-rustc REMOTE_SLOTS=0 BUILD_SLOTS=2 HEAVY_SLOTS=1 LOCK_REPORT_S=3600 SLOT_LOG=$k/$name.times
    unset RSF_RUSTC_SLOT LOCK_PRIO LOCK_SAME_TREE RSF_HELD_LOCKS RSF_LTO
    : >"$SLOT_LOG"
    for spec in "$@"; do touch "$k/${spec%:*}/src/lib.rs"; done
    for spec in "$@"; do
      (
        cd "$k/${spec%:*}" || exit
        if [ "${spec#*:}" = L ]; then "$k/tools/locked.sh" build cargo build -q --offline; else cargo build -q --offline; fi
      ) >"$k/$name.${spec%:*}.log" 2>&1 &
    done
    wait
  )
}
scenario gated w1:L w2:B w3:B
check "rustc-wrap: one rsf_server rustc at once, a slot holder's and two bare cargos'" 0 test "$(peak gated)" = 1
check "rustc-wrap: every gated rustc ran" 0 test "$(grep -c ^start "$k/gated.times")" = 3
scenario held w1:L w2:L
check "rustc-wrap: two slot holders still run one rsf_server rustc at once (2026-11-23)" 0 test "$(peak held)" = 1
scenario virt w1:L w2:L w3:L
check "rustc-wrap: a virtual slot's rsf_server rustc still queues for heavy" 0 \
  bash -c "[ \"\$(sort -k2,2n -k1,1 '$k/virt.times' | awk '\$1 == \"start\" { n++; if (n > m) m = n } \$1 == \"end\" { n-- } END { print m + 0 }')\" = 1 ] && [ \$(grep -c ^start '$k/virt.times') = 3 ]"
scenario other o1:L o2:L
check "rustc-wrap: other crates aren't gated" 0 test "$(peak other)" = 2

# Both build slots busy; a bare cargo in w1 holds w1's build-dir lock and its rsf_server rustc queues; then two
# LOCK_PRIO cargos in w1 take both slots and block on that build-dir lock. LOCK_SAME_TREE lets it finish (994b0daf5).
deadlock() {
  (
    export RUSTC=$k/slow-rustc REMOTE_SLOTS=0 BUILD_SLOTS=2 HEAVY_SLOTS=1 LOCK_REPORT_S=3600 SLOT_LOG=$k/deadlock.times
    unset RSF_RUSTC_SLOT LOCK_PRIO LOCK_SAME_TREE RSF_HELD_LOCKS RSF_LTO
    : >"$SLOT_LOG"
    touch "$k/w1/src/lib.rs"
    for i in 1 2; do (cd "$k/w3" && "$k/tools/locked.sh" build sleep 6) & done
    sleep 1
    (cd "$k/w1" && cargo build -q --offline) >"$k/deadlock.bare.log" 2>&1 &
    sleep 3
    for i in 1 2; do (cd "$k/w1" && LOCK_PRIO=1 "$k/tools/locked.sh" build cargo build -q --offline) >"$k/deadlock.l$i.log" 2>&1 & done
    wait
  )
}
check "rustc-wrap: a bare and two locked cargos in one tree don't deadlock both slots" 0 timeout 90 bash -c "$(declare -f deadlock); k=$k; deadlock"
# a timed-out deadlock leaves its cargos blocked
for p in /proc/[0-9]*; do case $(readlink "$p/cwd" 2>/dev/null) in "$k"/w*) kill -9 "${p#/proc/}" 2>/dev/null ;; esac; done
