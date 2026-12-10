#!/bin/sh
# tools/stepdiff.sh never reuses state from another fn or vector: two different vectors back to back each get
# their own input and overlay stamp, the same one again reuses its overlay, and a failed pick leaves no input.
# usage: tools/stepdiff-test.sh   (run inside the checkout; --dry, so no ours build)
set -u
root=$(cd "$(dirname "$0")/.." && pwd)
f=ResourceEntity.Health
v=$root/data/vectors/server/core-ore/$f.jsonl
dir=$root/out/stepdiff/26139947/$f
fail=0
check() { if eval "$2"; then echo "ok   $1"; else echo "FAIL $1"; fail=1; fi; }
run() { sh "$root/tools/stepdiff.sh" "$f" --input "$1" --dry 2>&1; }

a=$(jq -r .src "$v" | sed -n 1p) b=$(jq -r .src "$v" | sed -n 2p)
[ -n "$a" ] && [ -n "$b" ] && [ "$a" != "$b" ] || { echo "stepdiff-test: $v needs two vectors"; exit 2; }

out=$(run "$v#$a"); ia=$(cat "$dir/input/$f.jsonl"); sa=$(cat "$dir/stamp")
check "first vector picked ($a)" '[ "$(jq -r .src "$dir/input/$f.jsonl")" = "$a" ] && echo "$out" | grep -q "input $a\$"'
out=$(run "$v#$b")
check "second vector replaces the input ($b)" '[ "$(jq -r .src "$dir/input/$f.jsonl")" = "$b" ] && [ "$(cat "$dir/input/$f.jsonl")" != "$ia" ]'
check "second vector rebuilds the overlay" 'echo "$out" | grep -q "overlay built" && [ "$(cat "$dir/stamp")" != "$sa" ]'
out=$(run "$v#$b")
check "same vector again reuses the overlay" 'echo "$out" | grep -q "overlay reused"'
out=$(run "$v#no-such-src"); rc=$?
check "a failed pick exits non-zero" '[ $rc != 0 ]'
check "a failed pick leaves no input" '! [ -e "$dir/input/$f.jsonl" ]'
[ $fail = 0 ] && echo "stepdiff-test: PASS" || echo "stepdiff-test: FAIL"
exit $fail
