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
unset -f fqx fg
