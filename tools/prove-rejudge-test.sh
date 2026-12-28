# tools/prove-rejudge.sh on prove-test.sh's toy, which sources this (needs its $p, $gc, pg, prove, said, pa).
cp "$wt/tools/prove-rejudge.sh" "$p/w/tools/" && pg add -A && pg commit -q -m rejudge
# as in a worktree: out/ is a link to the shared one
mv "$p/w/out" "$p/shared-out" && ln -s "$p/shared-out" "$p/w/out"
rejudge() { : >"$PROVE_REC"; (cd "$p/w" && PATH="$p/bin:$PATH" tools/prove-rejudge.sh >"$p/out" 2>&1); }
sleep 1 && prove CRASH=branch PP_FAIL=1 -- --full --capture "$p/cap"
check "rejudge: a proof that failed on more than trailers and prepush can't be judged again" 2 rejudge
# a failed prepush: a fix outside the replay's build inputs (src/ in the toy) needs a prepush, no second replay
sleep 1 && prove PP_FAIL=1 -- --full
r=$p/w/$(grep -o 'out/prove/[^ ]*/' "$p/out" | tail -n 1); r=${r%/}
check "prove --full: only prepush failing keeps the replay" 0 bash -c "$(declare -f said); p='$p'; said 'ready to ship: no (pp)' 1 && [ -x '$r/bin/replay' ] && [ ! -e '$r/manifest' ]"
export PP_FAIL=1
check "rejudge: prepush still failing: not ready, no manifest" 1 rejudge
unset PP_FAIL
check "rejudge: no manifest after a failed prepush" 1 test -e "$r/manifest"
echo fixed >"$p/w/test.txt" && pg add test.txt && pg commit -q -m 'fix the test'
check "rejudge: a fix outside the replay's inputs: ready" 0 rejudge
check "rejudge: prepush ran on it, nothing replayed" 0 bash -c "grep -qx 'prepush ' '$PROVE_REC' && ! grep -qE '^(ab-bytes|det-build|regress .* --update)' '$PROVE_REC'"
pg push -q origin fix-a
tip=$(pg rev-parse origin/master)
check "proof-accept: that proof stands for the fixed tree" 0 bash -c "$(declare -f pa); p='$p' gc='$gc'; pa -- $tip && grep -qx 'out/prove/fix-a/${r##*/}' '$p/pa.out'"
mkdir -p "$p/w/src" && echo code >"$p/w/src/fix.rs" && pg add src && pg commit -q -m 'a fix in the replay'
check "rejudge: a fix in a replay build input: refused" 2 rejudge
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
echo changed >>"$p/w/src/fix.rs" && pg commit -q -am changed
check "rejudge: another replay build input: refused" 2 rejudge
unset -f rejudge
rm "$p/w/out" && mv "$p/shared-out" "$p/w/out"
