#!/usr/bin/env bash
# tools/fastgate-queue.sh on a toy origin with a stub fastgate.sh (FG_LINE is its last line). Sourced by
# tools/wave-tools-test.sh (needs $d, $wt, check).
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
unset -f fqx fg vg va
