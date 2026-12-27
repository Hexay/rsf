#!/usr/bin/env bash
# tools/fastgate-queue.sh on a toy origin with a stub fastgate.sh (FG_LINE is its last line). Sourced by
# tools/script-tests.sh (needs $d, $wt, check).
f=$d-fastgate
rm -rf "${f:?}" && mkdir -p "$f/tools" || exit 2
git init -q --bare "$f/origin.git" && git clone -q "$f/origin.git" "$f/g" 2>/dev/null
fg() { git -C "$f/g" "$@"; }
fg config user.email t@t && fg config user.name t
echo a >"$f/g/a" && fg add -A && fg commit -q -m a && fg branch -M master && fg push -q origin master
for b in x y; do fg checkout -q -b "$b" master && echo "$b" >"$f/g/$b" && fg add -A && fg commit -q -m "$b" && fg push -q origin "$b"; done
cp "$wt/tools/fastgate-queue.sh" "$f/tools/"
printf '#!/bin/sh\necho "gate $*" >>"%s/rec"\necho "x FASTGATE ${FG_LINE:-PASS} $1"\n' "$f" >"$f/tools/fastgate.sh"
chmod +x "$f/tools/"*.sh
fqx() { local e=(); while [ "$1" != -- ]; do e+=("$1"); shift; done; shift; env FG_ROOT="$f/g" FG_DIR="$f/out" "${e[@]}" "$f/tools/fastgate-queue.sh" "$@"; }
fqx -- add x 2>/dev/null; fqx -- add y 2>/dev/null
check "fastgate-queue: add queues origin/<branch>'s tip, oldest first" 0 bash -c "[ \"\$(cut -d' ' -f1 '$f/out/queue.txt' | paste -sd,)\" = x,y ]"
fg checkout -q x && echo x2 >"$f/g/x" && fg commit -q -am x2 && fg push -q origin x
fqx -- add x 2>/dev/null
check "fastgate-queue: a re-push keeps its place at the new sha" 0 \
  bash -c "[ \"\$(head -n 1 '$f/out/queue.txt')\" = \"x \$(git -C '$f/g' rev-parse x)\" ] && [ \$(wc -l <'$f/out/queue.txt') = 2 ]"
fqx -- once 2>/dev/null
check "fastgate-queue: once while disabled gates nothing" 1 test -s "$f/rec"
fqx -- enable t 2>/dev/null; fqx -- once 2>/dev/null
check "fastgate-queue: a PASS gates the head at its sha and dequeues it" 0 \
  bash -c "grep -qx \"gate x \$(git -C '$f/g' rev-parse x)\" '$f/rec' && [ \"\$(cut -d' ' -f1 '$f/out/queue.txt')\" = y ]"
fqx FG_LINE="FAIL y [1s] infra: fetch failed" -- once 2>/dev/null
check "fastgate-queue: an infra FAIL keeps the push queued and disables the gate" 0 \
  bash -c "grep -q '^y ' '$f/out/queue.txt' && [ ! -s '$f/out/enabled' ] && grep -q 'DISABLE gate infra failure' '$f/out/events.log'"
fqx -- enable t 2>/dev/null; fqx FG_LINE="FAIL y [1s] wire: e1" -- once 2>/dev/null
check "fastgate-queue: a wire FAIL dequeues it, logged" 0 bash -c "[ ! -s '$f/out/queue.txt' ] && grep -q 'FAIL y \[1s\] wire: e1' '$f/out/events.log'"
# sample-cap: tag `spawn` in every entry, `rare` in b only; 10 s each (z unknown: the median), budget 40 at -j 1 fits 3 with the reserved t (3*10*1.12 ≤ 40 < 4*10*1.12)
c=$f/cap
for e in a b c t; do mkdir -p "$c/out/regress/$e"; done
for e in a c t; do echo '{"hits":["spawn"]}' >"$c/out/regress/$e/coverage.json"; done
echo '{"hits":["spawn","rare"]}' >"$c/out/regress/b/coverage.json"
printf 'PASS    %s   x [10.0s] p\n' a b c t >"$c/times.txt"
printf 'a covers a changed fn\nb covers a changed fn\nc covers a changed fn\nz toml changed\n' |
  python3 -I "$wt/tools/sample-cap.py" --root "$c" --budget 40 --jobs 1 --tags "spawn rare" --times "$c/times.txt" \
  --reserve t >"$c/out.txt" 2>"$c/err.txt"
check "sample-cap: a toml change is always kept; the entry covering the rare tag ranks first; the rest capped" 0 \
  bash -c "[ \"\$(paste -sd, '$c/out.txt')\" = z,b ] && grep -q '^capped: a ' '$c/err.txt' && grep -q '^capped: c ' '$c/err.txt'"

# vecstatus-after.sh: a stub check (2 s, records the tip) in a toy checkout; tips landing meanwhile collapse to the newest
v=$f/vs
mkdir -p "$v/r/tools" "$v/r/out/vectors-status" && git -C "$v/r" init -q && cp "$wt/tools/vecstatus-after.sh" "$v/r/tools/"
vg() { git -C "$v/r" -c user.email=t@t -c user.name=t "$@"; }
vg add -A && vg commit -q -m t0 && for i in 1 2 3; do vg commit -q --allow-empty -m "c$i"; done
vg worktree add -q --detach "$v/wt" HEAD && ln -s "$v/r/out" "$v/wt/out"
printf '#!/bin/sh\nsleep "${STUB_S:-0}"; h=$(git rev-parse HEAD); echo "$h" >>"%s/rec"; echo {} >"out/vectors-status/$h.emit.json"\n' "$v" >"$v/stub.sh"
chmod +x "$v/stub.sh" "$v/r/tools/vecstatus-after.sh"
va() { env VECSTATUS_WT="$v/wt" VECSTATUS_CHECK="$v/stub.sh" "$@"; }
c1=$(vg rev-parse HEAD~2) c3=$(vg rev-parse HEAD)
va STUB_S=2 "$v/r/tools/vecstatus-after.sh" "$c1" & vr=$!
sleep 0.5
va "$v/r/tools/vecstatus-after.sh" "$(vg rev-parse HEAD~1)"
va "$v/r/tools/vecstatus-after.sh" "$c3"
wait "$vr"
check "vecstatus-after: tips landing during a run collapse to the newest (c1 then c3)" 0 test "$(paste -sd' ' "$v/rec")" = "$c1 $c3"
va "$v/r/tools/vecstatus-after.sh" "$c3"
check "vecstatus-after: a tip with a status already is not rerun" 0 test "$(wc -l <"$v/rec")" = 2
# fn-check's artifact starts while an older tip's status still holds the runner, and its tips collapse too
cp "$wt/tools/fn-artifact-after.sh" "$v/r/tools/"
printf '#!/bin/sh\necho "$1" >>"%s/art"\nsleep 1\n' "$v" >"$v/art.sh" && chmod +x "$v/art.sh"
(
  exec 9>"$v/r/out/vectors-status/.run.lock" && flock 9
  for i in "$c1" "$(vg rev-parse HEAD~1)" "$c3"; do FN_ARTIFACT="$v/art.sh" "$v/r/tools/vecstatus-after.sh" "$i" 9>&-; sleep 0.3; done
)
sleep 2.5
check "vecstatus-after: the artifact runner doesn't wait for vecstatus's; newest tip wins (c1 then c3)" 0 test "$(paste -sd' ' "$v/art")" = "$c1 $c3"

# fastgate.sh itself on a docs-only branch, read through a pipe as the daemon does, with a vecstatus stub that outlives it
l=$f/land
git clone -q "$f/origin.git" "$l" 2>/dev/null && mkdir -p "$l/tools" "$l/out/regress"
lg() { git -C "$l" -c user.email=t@t -c user.name=t "$@"; }
lg config user.email t@t && lg config user.name t
lg checkout -q -b doc origin/master && echo d >"$l/D.md" && lg add D.md && lg commit -q -m doc && lg push -q origin doc
cp "$wt/tools/fastgate.sh" "$wt/tools/docs-only.sh" "$l/tools/"
printf '#!/bin/sh\nexit 0\n' | tee "$l/tools/emit-merge-regen.sh" >"$l/tools/prepush.sh"
printf '#!/bin/sh\necho "start $1" >>"%s.rec"\nsleep 5\necho end >>"%s.rec"\n' "$l" "$l" >"$l/tools/vecstatus-after.sh"
chmod +x "$l/tools/"*.sh
line=$(env -u FG_LOCKED -u FG_VECSTATUS FG_ROOT="$l" "$l/tools/fastgate.sh" doc 2>&1 | tail -n 1)
grep -qx end "$l.rec" 2>/dev/null && late=1 || late=
check "fastgate: a docs-only branch lands" 0 bash -c '[[ $0 == *" FASTGATE PASS doc "* ]]' "$line"
check "fastgate: stdout closes while the vecstatus child still runs" 0 test -z "$late"
for _ in $(seq 100); do grep -qx end "$l.rec" 2>/dev/null && break; sleep 0.1; done
check "fastgate: the vecstatus child gets the landed tip and outlives the gate" 0 \
  test "$(paste -sd' ' "$l.rec")" = "start $(git -C "$f/origin.git" rev-parse master) end"

# full set (FASTGATE.md § Full set): a risky path anywhere in the diff picks every entry, with its reasons
full() { printf '%s\n' "$@" | python3 -I "$wt/tools/wire-judge.py" full; }
check "fastgate: a clock or judge change asks for the full set" 0 \
  test "$(full docs/x.md crates/rsf-server/src/clocks/due.rs tools/wave-judge.sh)" = "clocks, judge: crates/rsf-server/src/clocks/due.rs (+1 more)"
check "fastgate: an RNG in any crate asks for the full set" 0 full crates/rsf-ai/src/rng.rs
check "fastgate: a port fn change keeps the sample" 1 full crates/rsf-server/src/metabolism/food.rs tools/replay/src/sendcounts.rs
# an outcome served from the cache ends `[0.7s cached]`: its reasons are read as a replay's
printf 'FAIL    a   0/1 differ, 3 state≠ — WORSE: state≠ 3>2 [0.7s%s] out/regress/a/last-x-1\n' '' >"$f/j1"
printf 'FAIL    a   0/1 differ, 3 state≠ — WORSE: state≠ 3>2 [0.7s%s] out/regress/a/last-x-1\n' ' cached' >"$f/j2"
printf 'FAIL    a   1/1 differ — WORSE: differ 1>0 [0.7s cached] out/regress/a/last-x-1\n' >"$f/j3"
wv() { python3 -I "$wt/tools/wire-judge.py" verdicts "$1"; }
check "wire-judge: a state-only rise is internal, replayed" 0 test "$(wv "$f/j1")" = "$(printf 'a\tFAIL\tinternal\tstate≠ 3>2')"
check "wire-judge: a state-only rise is internal, cached" 0 test "$(wv "$f/j2")" = "$(printf 'a\tFAIL\tinternal\tstate≠ 3>2')"
check "wire-judge: a cached differ is wire" 0 test "$(wv "$f/j3")" = "$(printf 'a\tFAIL\twire\tdiffer 1>0')"
unset -f fqx fg vg va lg full wv
