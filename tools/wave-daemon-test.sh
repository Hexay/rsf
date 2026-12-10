#!/usr/bin/env bash
# tools/wave-daemon.sh and tools/wave-checks.sh on a toy origin + main checkout whose merge-batch is a stub printing
# $MB_OUT. Sourced by tools/wave-tools-test.sh (needs $d, $wt, check).
t=$d-wd
rm -rf "${t:?}" && mkdir -p "$t" || exit 2
git init -q --bare "$t/origin.git" && git clone -q "$t/origin.git" "$t/main" 2>/dev/null
tg() { git -C "$t/main" "$@"; }
tg config user.email t@t && tg config user.name t
mkdir -p "$t/main/tools" "$t/main/out/coord"
printf '#!/bin/sh\necho "$*" >>"$MB_ARGS"; [ -e /proc/$$/fd/9 ] && echo held >>"$MB_ARGS.fd9"; cat "$MB_OUT"\n' >"$t/main/tools/merge-batch.sh"
chmod +x "$t/main/tools/merge-batch.sh" && cp "$t/main/tools/merge-batch.sh" "$t/main/out/coord/"
echo out/ >"$t/main/.gitignore" && echo base >"$t/main/f.txt"
tg add -A && tg commit -q -m base && tg branch -M master && tg push -q origin master
for b in pa pb pc px; do
  tg checkout -q -b "$b" master
  case $b in pa) echo a >"$t/main/f.txt" ;; px) echo x >"$t/main/f.txt" ;; *) echo "$b" >"$t/main/$b.txt" ;; esac
  tg add -A && tg commit -q -m "$b" && tg push -q origin "$b"
done
tg checkout -q master
mkdir -p "$t/lockq"
export WD_ROOT=$t/main WD_DIR=$t/main/out/wave-daemon WD_POLL=1 WD_MIN_FREE_G=0 WD_LOCKQ=$t/lockq WD_LOCKLOG=$t/locks.log
export MB_ARGS=$t/mb.args MB_OUT=$t/mb.out
: >"$WD_LOCKLOG"
wd() { "$wt/tools/wave-daemon.sh" "$@"; }
evs() { cut -d' ' -f2- "$WD_DIR/events.log"; }
export -f evs
mbout() { printf '%s\n' "$@" >"$MB_OUT"; }

wd add pa >/dev/null && wd add pb >/dev/null
check "wave-daemon: add queues pins in order" 0 test "$(cut -d' ' -f1 "$WD_DIR/queue.txt" | tr '\n' ' ')" = "pa pb "
check "wave-daemon: --install is refused (main's solo waves)" 2 wd add pa --install x
check "wave-daemon: once --dry plans every runnable pin" 0 test "$(wd once --dry)" = "would run: pa pb"
mbout "VERIFIED pa" "VERIFIED pb" "WAVE MOVED pa: 2 entries (out/merge-wave/t/moved-pa.txt)" "WAVE MOVED pa: 2 entries (out/merge-wave/t/moved-pa.txt)"
wd once >/dev/null
check "wave-daemon: one merge-batch --no-wait with every pin" 0 test "$(cat "$MB_ARGS")" = "--no-wait pa pb"
check "wave-daemon: landed pins leave the queue" 0 test ! -s "$WD_DIR/queue.txt"
check "wave-daemon: LANDED and MOVED events" 0 bash -c "evs | grep -q '^LANDED pa ' && evs | grep -qF 'MOVED pa: 2 entries (out/merge-wave/t/moved-pa.txt)'"
check "wave-daemon: a repeated WAVE line is one event" 0 test "$(evs | grep -c '^MOVED ')" = 1

# pair conflict: the earlier-queued pin runs, the other waits queued
wd add pa >/dev/null && wd add px >/dev/null
check "wave-daemon: a pair conflict runs the earlier pin" 0 test "$(wd once --dry)" = "would run: pa"
check "wave-daemon: ... with CONFLICT pa px in the events, px still queued" 0 \
  bash -c "grep -q 'CONFLICT pa px' '$WD_DIR/events.log' && grep -q '^px ' '$WD_DIR/queue.txt'"
wd rm pa >/dev/null; wd rm px >/dev/null

# stale: pushed after main queued it
wd add pb >/dev/null
tg checkout -q pb && echo more >>"$t/main/pb.txt" && tg commit -q -am more && tg push -q origin pb && tg checkout -q master
check "wave-daemon: a pin pushed since it was queued doesn't run (STALE)" 1 bash -c "'$wt/tools/wave-daemon.sh' once --dry"
check "wave-daemon: ... STALE event" 0 grep -q 'STALE pb ' "$WD_DIR/events.log"
wd rm pb >/dev/null

# failed checks pause: a dirty checkout, a merge-batch copy unlike origin/master's, low disk
wd add pc >/dev/null
echo stray >"$t/main/stray.txt"
check "wave-daemon: a dirty main checkout pauses" 1 wd once --dry
check "wave-daemon: ... named in status" 0 bash -c "'$wt/tools/wave-daemon.sh' status | grep -q '^paused: .*dirty'"
check "wave-daemon: paused, no wave starts" 1 wd once --dry
rm -f "$t/main/stray.txt"; wd resume >/dev/null
echo '# local' >>"$t/main/out/coord/merge-batch.sh"
check "wave-daemon: a merge-batch copy unlike origin/master's pauses" 1 wd once --dry
cp "$t/main/tools/merge-batch.sh" "$t/main/out/coord/"; wd resume >/dev/null
check "wave-daemon: under WD_MIN_FREE_G pauses" 1 env WD_MIN_FREE_G=999999 "$wt/tools/wave-daemon.sh" once --dry
check "wave-daemon: ... with a PAUSE event" 0 grep -q 'PAUSE .* GB free' "$WD_DIR/events.log"
wd resume >/dev/null

# an unattributed test failure bisects by halves; the next wave runs the first half only
wd add pa >/dev/null && wd add pb >/dev/null
: >"$MB_ARGS"
mbout "NOT LANDED pc: test: no single branch named; wave of pc pa pb" "NOT LANDED pa: test: no single branch named; wave of pc pa pb" \
  "NOT LANDED pb: test: no single branch named; wave of pc pa pb"
wd once >/dev/null
check "wave-daemon: an unattributed test failure bisects (BISECT pc pa | pb)" 0 grep -q 'BISECT pc pa | pb' "$WD_DIR/events.log"
check "wave-daemon: ... the next wave is the first half" 0 test "$(wd once --dry)" = "would run: pc pa"
mbout "NOT LANDED pc: build: error in pc.rs" "NOT LANDED pa: held: build failed on pc; re-queue"
wd once >/dev/null
check "wave-daemon: a blamed pin is HELD and dequeued; a held-for-another pin stays" 0 \
  bash -c "grep -q 'HELD pc: build: error' '$WD_DIR/events.log' && test \"\$(cut -d' ' -f1 '$WD_DIR/queue.txt' | tr '\n' ' ')\" = 'pa pb '"
mbout "NOT LANDED pa: regress: its binary fails e1" "VERIFIED pb"
wd once >/dev/null
check "wave-daemon: a regress (ceiling) failure goes to main (NEEDS-MAIN), dequeued" 0 \
  bash -c "grep -q 'NEEDS-MAIN pa: regress' '$WD_DIR/events.log' && test ! -s '$WD_DIR/queue.txt'"
wd add pa >/dev/null
mbout "NOT LANDED pa"
check "wave-daemon: no result line it can read pauses" 0 bash -c "'$wt/tools/wave-daemon.sh' once >/dev/null; '$wt/tools/wave-daemon.sh' status | grep -q '^paused'"
wd resume >/dev/null
mbout "PREFLIGHT porttags FAIL pa" "NOT LANDED pa"
wd once >/dev/null
check "wave-daemon: a preflight failure holds that pin" 0 grep -q 'HELD pa: PREFLIGHT porttags FAIL' "$WD_DIR/events.log"

# the gate queue's head goes first: a live agent ticket and no `got gate` yet waits (capped by WD_GATE_WAIT_S)
wd add pb >/dev/null; mbout "VERIFIED pb"
: >"$t/lockq/2.1.$$"
check "wave-daemon: a waiting agent gate request goes first" 0 \
  bash -c "WD_GATE_WAIT_S=2 '$wt/tools/wave-daemon.sh' once >/dev/null; grep -q 'GATE-FIRST waited 2 s' '$WD_DIR/events.log'"
rm -f "$t/lockq/2.1.$$"

# a wave's children (detached archives) never hold the daemon lock's fd 9
: >"$WD_DIR/paused"; wd add pc >/dev/null; mbout "VERIFIED pc"; rm -f "$MB_ARGS.fd9"
(exec 9>"$t/fd9"; wd once >/dev/null)
check "wave-daemon: merge-batch ran pc" 0 test "$(tail -n 1 "$MB_ARGS")" = "--no-wait pc"
check "wave-daemon: ... without the daemon's fd 9" 0 test ! -e "$MB_ARGS.fd9"

# start runs a copy (merge-batch resets the checkout it may live in), one instance; stop ends it after its pass
wd start >/dev/null
for _ in 1 2 3 4 5 6 7 8 9 10; do grep -q 'RUN pid' "$WD_DIR/events.log" && break; sleep 0.5; done
check "wave-daemon: start runs the copy in out/wave-daemon/bin" 0 bash -c "'$wt/tools/wave-daemon.sh' status | grep -q '^running pid' && test -x '$WD_DIR/bin/wave-checks.sh'"
check "wave-daemon: a second instance refuses" 1 "$WD_DIR/bin/wave-daemon.sh" run
m=$(stat -c %y "$WD_DIR/bin/wave-daemon.sh")
check "wave-daemon: start refuses while one runs (bash reads its bin/ copy lazily)" 1 wd start
check "wave-daemon: ... leaving the bin/ copy alone" 0 test "$(stat -c %y "$WD_DIR/bin/wave-daemon.sh")" = "$m"
wd stop >/dev/null
for _ in 1 2 3 4 5 6 7 8 9 10; do grep -q 'STOPPED' "$WD_DIR/events.log" && break; sleep 0.5; done
check "wave-daemon: stop ends it" 0 grep -q 'STOPPED' "$WD_DIR/events.log"
