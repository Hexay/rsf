#!/usr/bin/env bash
# tools/ab-bytes.sh's split hold: replays and stores under the gate, judges after it; through a stub locked.sh that
# records what the held run left at release. Sourced by tools/wave-tools-test.sh (needs its $wt, $d, check, and the
# ab-bytes stub replays $d/repA, $d/repB). No real lock.
h=$d-split
rm -rf "${h:?}" && mkdir -p "$h/tools" "$h/out" "$h/data/regress" || exit 2
git -C "$h" init -q && git -C "$h" -c user.name=t -c user.email=t@t commit -q --allow-empty -m init
cp "$wt/tools/ab-bytes.sh" "$wt/tools/rm-out.sh" "$h/tools/"
for e in s x e; do : >"$h/data/regress/$e.toml"; done
cat >"$h/tools/locked.sh" <<'EOF'
#!/usr/bin/env bash
shift
"$@"
rc=$?
o=${AB_OUT:?}
[ -n "${STUB_CORRUPT:-}" ] && echo 'exit 0' >>"$o/.ab-state/state.sh"
[ -n "${STUB_NOSTATE:-}" ] && rm -rf "$o/.ab-state"
{ echo "rc=$rc"
  echo "trailer=$(grep -c 'AB-Entries' "$o/report.txt")"
  echo "verdicts=$(grep -cE '^(same|DIFF|ERROR|cached) ' "$o/summary.txt")"
  echo "record=$(ls out/ab-full 2>/dev/null | wc -l)"
  echo "state=$([ -s "$o/.ab-state/state.sh" ] && echo 1 || echo 0)"
  echo "pins=$([ -x "$o/bin/b" ] && echo 1 || echo 0)"
} >"$o/at-release.txt"
exit $rc
EOF
chmod +x "$h/tools/locked.sh"
abs() { (cd "$h" && AB_CACHE=0 AB_OUT=$h/$1 tools/ab-bytes.sh "$d/repA" "$d/repB" s x e >/dev/null 2>&1); }
rel() { grep -qx "$2" "$h/$1/at-release.txt"; }
check "ab-split: a split full A/B exits 1 on DIFF" 1 abs sp1
check "ab-split: the held run exits 0 having saved its state" 0 rel sp1 'rc=0'
check "ab-split: ... with the state, pins and no trailer, verdict or record at release" 0 \
  bash -c "grep -qx state=1 '$h/sp1/at-release.txt' && grep -qx pins=1 '$h/sp1/at-release.txt' && grep -qx trailer=0 '$h/sp1/at-release.txt' && grep -qx verdicts=0 '$h/sp1/at-release.txt' && grep -qx record=0 '$h/sp1/at-release.txt'"
check "ab-split: the judge gives the same verdicts as a held run" 0 test "$(sort "$h/sp1/summary.txt" | tr '\n' ' ')" = "DIFF x ERROR e same s "
check "ab-split: report holds both phases and ends on the trailer" 0 \
  bash -c "grep -q '^b: ' '$h/sp1/report.txt' && grep -q 'gate released, judging outside it' '$h/sp1/report.txt' && grep -q '^ab-bytes: judged outside the gate' '$h/sp1/report.txt' && tail -n 1 '$h/sp1/report.txt' | grep -q '^ab-bytes: trailer'"
check "ab-split: DIFF/ERROR kept, same deleted, state and pins gone" 0 \
  test -d "$h/sp1/a/x" -a -d "$h/sp1/b/x" -a ! -e "$h/sp1/a/s" -a ! -e "$h/sp1/.ab-state" -a ! -e "$h/sp1/bin" -a ! -e "$h/sp1/tree"
check "ab-split: the full A/B record is written after the judge" 0 grep -rqF " $h/sp1" "$h/out/ab-full"
rm -rf "${h:?}/out/ab-full"
check "ab-split: a judge that dies (corrupt state) is rc 2" 2 env STUB_CORRUPT=1 bash -c "$(declare -f abs); h='$h' d='$d'; abs sp2"
check "ab-split: ... FAILED, no trailer, no record" 0 \
  bash -c "grep -q '^ab-bytes: FAILED' '$h/sp2/report.txt' && ! grep -q 'AB-Entries' '$h/sp2/report.txt' && test -z \"\$(ls '$h/out/ab-full' 2>/dev/null)\""
check "ab-split: a held run exiting 0 with neither state nor trailer is rc 2, not a pass" 2 env STUB_NOSTATE=1 bash -c "$(declare -f abs); h='$h' d='$d'; abs sp3"
check "ab-split: ... and writes no record" 0 test -z "$(ls "$h/out/ab-full" 2>/dev/null)"
check "ab-split: a directly held run (AB_HELD=1, no AB_SPLIT) still judges in one process" 1 \
  bash -c "cd '$h' && AB_HELD=1 AB_CACHE=0 AB_OUT='$h/sp4' tools/ab-bytes.sh '$d/repA' '$d/repB' s x e >/dev/null 2>&1"
check "ab-split: ... with no state dir and its trailer" 0 bash -c "test ! -e '$h/sp4/.ab-state' && grep -q '^ab-bytes: trailer' '$h/sp4/report.txt'"
