# tools/ab-bytes.sh on a toy repo with two stub replays and a pass-through locked.sh. Sourced by
# tools/script-tests.sh (needs $d, $wt, check).
b=$d-ab
rm -rf "${b:?}" && mkdir -p "$b/tools" "$b/out" "$b/a" "$b/b" || exit 2
git init -q "$b"
cp "$wt/tools/ab-bytes.sh" "$wt/tools/rm-out.sh" "$wt/tools/rundir-lib.sh" "$b/tools/"
printf '#!/bin/sh\necho "$1 entries=$LOCK_ENTRIES" >>"%s/lock.rec"\nshift\nexec "$@"\n' "$b" >"$b/tools/locked.sh"
# the side is the binary's dir: x's ours.jsonl differs, l differs in source positions only, v in a randlog value, e has
# no run dir on b, f fails on b with the same bytes, n has no run dir on either side
cat >"$b/replay" <<'EOF'
#!/usr/bin/env bash
side=$(basename "$(dirname "$0")")
[ "$1 $2 $3 $4" = "regress run --fresh -j" ] || exit 9
shift 5
for e in "$@"; do
  case $side$e in be | an | bn) echo "ERROR   $e   panicked"; continue ;; esac
  r=out/regress/$e/last-toy-$side; mkdir -p "$r"
  o=o; [ "$side$e" = bx ] && o=o2
  at=mod.rs:128 line=10 s0=1
  [ "$side$e" = bl ] && at=init.rs:73 line=25
  [ "$side$e" = bv ] && s0=2
  echo "$o" >"$r/ours.jsonl"
  echo "{\"at\":\"src/$at\",\"s0\":[$s0],\"site\":\"A.B\"}" >"$r/randlog.jsonl"
  echo "{\"ev\":\"uid\",\"site\":\"src/b.rs:$line\",\"callers\":\"c.rs:$line\"}" >"$r/det-spawns.jsonl"
  for f in report coverage probe.fns; do echo "\"$side\"" >"$r/$f.json"; done
  l=PASS; [ "$side$e" = bf ] && l=FAIL
  echo "$l    $e   0/1 differ [1.0s] $r"
done
EOF
chmod +x "$b/replay" "$b/tools/"*.sh && cp "$b/replay" "$b/a/replay" && cp "$b/replay" "$b/b/replay"
abr() { (cd "$b" && tools/ab-bytes.sh a/replay b/replay "$@" 2>&1); }
check "ab-bytes: identical outputs: same, exit 0" 0 abr s
check "ab-bytes: randlog \"at\" and det-spawns line shifts, report, coverage and probe.fns don't count" 0 test "$(abr l | head -n 1)" = "same l"
check "ab-bytes: a randlog value does, naming the file" 0 test "$(abr v | head -n 1)" = "DIFF v: randlog.jsonl"
check "ab-bytes: a regress FAIL with the same bytes is same" 0 test "$(abr f | head -n 1)" = "same f"
check "ab-bytes: a DIFF exits 1" 1 abr s x
rm -rf "${b:?}/out/ab-runs"
abr s x e >"$b/out.txt"
k=$(echo "$b"/out/ab-runs/*)
check "ab-bytes: DIFF names its file, ERROR the side without a run dir" 0 \
  test "$(cut -c1-30 "$k/summary.txt" | sed 's/ (.*//' | paste -sd'|')" = "same s|DIFF x: ours.jsonl|ERROR e: no output"
check "ab-bytes: ... and that side's log" 0 grep -qE '^ERROR e: no output \(out/ab-runs/[^ ]+/b\.regress\.txt\)$' "$k/summary.txt"
check "ab-bytes: the last line counts them" 0 grep -qE '^ab-bytes: 1 DIFF, 1 ERROR of 3 \(out/ab-runs/' <(tail -n 1 "$b/out.txt")
check "ab-bytes: run dirs kept for the DIFF, not for a same" 0 test -d "$k/a/x" -a -d "$k/b/x" -a ! -e "$k/a/s" -a ! -e "$k/b/s"
check "ab-bytes: nothing compared exits 2" 2 abr n
: >"$b/lock.rec"; abr s x >/dev/null
check "ab-bytes: each side is one gate hold declaring its entries" 0 test "$(paste -sd'|' "$b/lock.rec")" = "gate entries=2|gate entries=2"
check "ab-bytes: no entries is usage (2)" 2 abr
# a baseline (tools/baseline.sh) stands for side a: a's sums, no a run
mkdir -p "$b/bl/sums" && cp "$k"/a/*.sums "$b/bl/sums/" && echo c0ffee >"$b/bl/commit"
: >"$b/lock.rec"
check "ab-bytes --baseline: same and DIFF as with A run" 0 test "$( (cd "$b" && tools/ab-bytes.sh --baseline bl b/replay s x 2>&1) | head -n 2 | paste -sd'|')" = "same s|DIFF x: ours.jsonl"
check "ab-bytes --baseline: only b runs" 0 test "$(paste -sd'|' "$b/lock.rec")" = "gate entries=2"
check "ab-bytes --baseline: a dir without sums is refused (2)" 2 bash -c "cd '$b' && tools/ab-bytes.sh --baseline a b/replay s"
# --remote: tools/remote-regress.sh (stubbed) brings b's regress output and sums; a DIFF's run dir is fetched
printf '#!/bin/sh\ncase $1 in\nrun) o=$4; shift 4; mkdir -p $o/b; for e; do echo "PASS $e [1.0s] out/regress/$e/last-src-1" >>$o/b.regress.txt; cp bl/sums/s.sums $o/b/$e.sums; done; echo "ours.jsonl 0" >>$o/b/x.sums ;;\nfetch) mkdir -p $3/b/$4 ;;\nesac\n' >"$b/tools/remote-regress.sh"
chmod +x "$b/tools/remote-regress.sh"
: >"$b/lock.rec"; rm -rf "${b:?}/out/ab-runs"
check "ab-bytes --remote: same and DIFF from the remote side's sums" 0 test "$( (cd "$b" && tools/ab-bytes.sh --baseline bl --remote h c0ffee s x 2>&1) | head -n 2 | paste -sd'|')" = "same s|DIFF x: ours.jsonl"
check "ab-bytes --remote: no local run, the DIFF's run dir fetched" 0 test ! -s "$b/lock.rec" -a -d "$(echo "$b"/out/ab-runs/*)/b/x"
unset -f abr
