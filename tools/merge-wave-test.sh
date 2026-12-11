#!/usr/bin/env bash
# tools/merge-wave.sh end to end on a toy origin + branch: stub cargo stage, det-build, replay and byte tools.
# Sourced by tools/wave-tools-test.sh (needs $d, $wt, check).
m=$d-mw
rm -rf "${m:?}" && mkdir -p "$m" || exit 2
git init -q --bare "$m/origin.git" && git clone -q "$m/origin.git" "$m/w" 2>/dev/null
mg() { git -C "$m/w" "$@"; }
mg config user.email t@t && mg config user.name t && mg config merge.regress.driver true
mkdir -p "$m/w/tools" "$m/w/data/regress" "$m/w/target/sim"
cp "$wt/tools/merge-wave.sh" "$m/w/tools/"
touch "$m/w/data/regress/e1.toml"
# MW_REC: every stub call; the replay stub's regress verdict is MW_VERDICT (PASS|FAIL)
for t in wave-cargo det-build disk-guard wave-hashes ab-bytes wave-declared truth-install; do
  printf '#!/bin/sh\necho "%s $*" >>"$MW_REC"\nexit 0\n' "$t" >"$m/w/tools/$t.sh"
done
printf '#!/bin/sh\necho "docs-only $*" >>"$MW_REC"\necho crates/x.rs\nexit 1\n' >"$m/w/tools/docs-only.sh"
printf '#!/bin/sh\n[ "$1" = gate ] || [ "$1" = build ] && shift\nexec "$@"\n' >"$m/w/tools/locked.sh"
printf '#!/bin/sh\nrm -rf "$@"\n' >"$m/w/tools/rm-out.sh"
cat >"$m/w/target/sim/replay" <<'EOF'
#!/bin/sh
echo "replay $*" >>"$MW_REC"
echo "$MW_VERDICT    e1   0/1 differ [1.0s] out/regress/e1/last-t"
[ "$MW_VERDICT" = PASS ]
EOF
chmod +x "$m/w/tools/"*.sh "$m/w/target/sim/replay"
printf 'out/\ntarget/\n' >"$m/w/.gitignore"
mg add -A && mg commit -q -m base && mg branch -M master && mg push -q origin master
mg checkout -q -b pa && echo a >"$m/w/a.txt" && mg add a.txt && mg commit -q -m pa && mg push -q origin pa && mg checkout -q master
export MW_REC=$m/rec
mw() { : >"$MW_REC"; (cd "$m/w" && MW_VERDICT=$1 tools/merge-wave.sh --test pa >"$m/out" 2>&1); echo $? >"$m/rc"; mg reset -q --hard origin/master; }
mw FAIL
w=$(ls -d "$m/w/out/merge-wave"/*/ | tail -n 1)
check "merge-wave (toy): a failing try skips the hashes and the A-cache seed" 0 \
  bash -c "! grep -qE '^(wave-hashes|ab-bytes)' '$MW_REC' && grep -q 'hashes and A-cache seed skipped' '$m/out'"
check "merge-wave (toy): ... leaving a seed line that seeds nothing" 0 grep -qx 'ab-bytes --seed: 0 run dirs stored (regress failed; skipped)' "$w/ab-seed.txt"
check "merge-wave (toy): ... and still holds the branch (WAVE FAIL, rc 1)" 0 bash -c "grep -q '^WAVE FAIL pa regress: e1' '$m/out' && grep -qx 1 '$m/rc'"
rm -rf "${m:?}/w/out/merge-wave"
mw PASS
check "merge-wave (toy): a passing try hashes, seeds and lands" 0 \
  bash -c "grep -q '^wave-hashes store' '$MW_REC' && grep -q '^ab-bytes --seed' '$MW_REC' && grep -q 'PASS; HEAD' '$m/out' && grep -qx 0 '$m/rc'"
