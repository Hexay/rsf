# tools/prove-rejudge.sh on prove-test.sh's toy, which sources this (needs its $p, $gc, pg, prove, said, pa).
cp "$wt/tools/prove-rejudge.sh" "$p/w/tools/" && pg add -A && pg commit -q -m rejudge
rejudge() { : >"$PROVE_REC"; (cd "$p/w" && PATH="$p/bin:$PATH" tools/prove-rejudge.sh >"$p/out" 2>&1); }
sleep 1 && prove WIREFAIL=e2 PP_FAIL=1 -- --full
check "rejudge: a proof that failed more than trailers can't be judged again" 2 rejudge
sleep 1 && prove WIREFAIL=e2 -- --full
r=$p/w/$(grep -o 'out/prove/[^ ]*/' "$p/out" | tail -n 1); r=${r%/}
check "prove --full: only a trailer missing keeps the replay and says so" 0 bash -c "$(declare -f said); p='$p'
  said 'ready to ship: no (wire e2)' 1 && said 'no second replay' 1 && [ -x '$r/bin/replay' ] && [ ! -e '$r/manifest' ]"
check "rejudge: still no trailer: not ready, no manifest" 1 rejudge
check "rejudge: it names the entry" 0 bash -c "grep -q 'no trailer: e2' '$p/out' && [ ! -e '$r/manifest' ]"
pg commit -q --allow-empty -m accept -m 'Regress-Accept: e1: another entry'
check "rejudge: another entry's trailer doesn't count" 1 rejudge
pg commit -q --allow-empty -m accept -m 'Regress-Accept: e2: vanilla does it too'
echo x >>"$p/w/out/ab-runs/t/b/e3.sums"
check "rejudge: a result file changed since the proof: refused" 2 rejudge
sed -i '$d' "$p/w/out/ab-runs/t/b/e3.sums"
check "rejudge: the trailer committed: ready" 0 rejudge
check "rejudge: nothing replayed or built again" 1 grep -qE '^(ab-bytes|det-build|prepush$|regress .* --update)' "$PROVE_REC"
pg push -q origin fix-a
tip=$(pg rev-parse origin/master)
check "proof-accept: the rejudged proof stands for the tree with the trailers" 0 bash -c "$(declare -f pa); p='$p' gc='$gc'; pa -- $tip && grep -qx 'out/prove/fix-a/${r##*/}' '$p/pa.out'"
echo changed >"$p/w/g.txt" && pg commit -q -am changed
check "rejudge: another tree: refused" 2 rejudge
unset -f rejudge
