# What later gates read back from a landed tip: tools/vector-check.sh's out/vectors-baseline/<sha>.json (stub cargo) and
# tools/nightly.sh's coverage.json (its own lines on toy run dirs). Sourced by tools/script-tests.sh (needs $d, $wt, check).
v=$d-landing
rm -rf "${v:?}" && mkdir -p "$v/tools" "$v/bin" || exit 2
vg() { git -C "$v" "$@"; }
vg init -q -b master && vg config user.email t@t && vg config user.name t
cp "$wt/tools/vector-check.sh" "$wt/tools/rm-out.sh" "$v/tools/"
printf '#!/bin/sh\nshift\nexec "$@"\n' >"$v/tools/locked.sh"
echo 'print("{}")' >"$v/tools/vector-status.py"
cat >"$v/bin/cargo" <<'EOF'
#!/bin/sh
[ "$1" = metadata ] && { echo '{"target_directory":"target"}'; exit 0; }
case "$*" in *" -p rsf-server "*) echo "{\"base\":\"${RSF_VECTORS_BASELINE##*/}\"}" >"$RSF_VECTORS_STATUS" ;; esac
case "$*" in *" -p rsf-${VC_FAIL:-none} "*) exit 1 ;; esac
EOF
chmod +x "$v/tools/"*.sh "$v/bin/cargo"
printf 'out\ntarget\n' >"$v/.gitignore"
vg add -A && vg commit -q -m t0 && vg update-ref refs/remotes/origin/master HEAD
vc() { (cd "$v" && PATH=$v/bin:$PATH env "$@" tools/vector-check.sh out/vc); }
t0=$(vg rev-parse HEAD) bl=$v/out/vectors-baseline
check "vector-check: a failing test on a landed tip exits 1" 1 vc VC_FAIL=io
check "vector-check: ... and writes no baseline" 0 test ! -e "$bl"
check "vector-check: a landed tip that passes exits 0" 0 vc X=1
check "vector-check: ... and is the next baseline, with rsf-server's statuses" 0 cmp -s "$v/out/vc/server.json" "$bl/$t0.json"
vg commit -q --allow-empty -m branch
check "vector-check: a branch tip passes against its merge base's baseline" 0 vc X=1
check "vector-check: ... which the tests and fnlocal read" 0 \
  bash -c "grep -q '\"base\":\"$t0.json\"' '$v/out/vc/server.json' && cmp -s '$bl/$t0.json' '$v/out/vc/baseline.json'"
check "vector-check: ... and writes none of its own" 0 test "$(ls "$bl")" = "$t0.json"

# nightly: a run dir's coverage, or the entry's last one for a cached outcome; a retry log's run counts too
n=$v/out/regress
for e in a b c; do mkdir -p "$n/$e/last-x-1"; done
echo '{"hits":["A.A","A.Z"]}' >"$n/a/last-x-1/coverage.json"; echo '{"hits":["B.Old"]}' >"$n/b/last-x-1/coverage.json"
echo '{"hits":["B.B","A.A"]}' >"$n/b/coverage.json"; echo '{"hits":["C.C"]}' >"$n/c/last-x-1/coverage.json"
printf '%s\n' 'PASS    a   0/1 differ [1.0s] out/regress/a/last-x-1' 'PASS    b   0/1 differ [0.1s cached]' \
  'ERROR   c   timed out (see out/regress/c/last-x-0.log)' 'regress: 2 pass' >"$v/out/regress.txt"
echo 'FAIL    c   1/1 differ — WORSE: x [1.0s] out/regress/c/last-x-1' >"$v/out/regress-retry.txt"
union=$(sed -n "/^awk '\$1 !~ /,/>\"\$log\/coverage.json\"\$/p" "$wt/tools/nightly.sh")
(cd "$v" && log=$v/out && eval "$union")
check "nightly: coverage.json is the union over the runs, cached and retried entries included" 0 \
  test "$(jq -c '[.entries, .hits]' "$v/out/coverage.json")" = '[3,["A.A","A.Z","B.B","C.C"]]'
unset -f vg vc
