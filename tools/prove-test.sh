#!/usr/bin/env bash
# tools/prove.sh on a toy origin + branch with stub cargo, replays, baseline, ab-bytes, ab-needed and checks.
# Sourced by tools/script-tests.sh (needs $d, $wt, check).
p=$d-prove
rm -rf "${p:?}" && mkdir -p "$p/bin" || exit 2
git init -q --bare "$p/origin.git" && git clone -q "$p/origin.git" "$p/w" 2>/dev/null
pg() { git -C "$p/w" "$@"; }
pg config user.email t@t && pg config user.name t
mkdir -p "$p/w/tools" "$p/w/data/regress" && cp "$wt/tools/prove.sh" "$wt/tools/rundir-lib.sh" "$wt/tools/wire-judge.py" "$p/w/tools/"
for e in e1 e2 e3; do echo "name = \"$e\"" >"$p/w/data/regress/$e.toml"; done
export PROVE_REC=$p/rec
for s in quickcheck prepush det-build; do printf '#!/bin/sh\necho "%s $*" >>"$PROVE_REC"\n' "$s" >"$p/w/tools/$s.sh"; done
printf '#!/bin/sh\necho ship >>"$PROVE_REC"\necho "SHIP toy pushed"\n' >"$p/w/tools/ship.sh"
printf '#!/bin/sh\nshift\nexec "$@"\n' >"$p/w/tools/locked.sh"
printf '#!/bin/sh\necho "%s/bin/replay-master"\n' "$p" >"$p/w/tools/replay-at.sh"
# baseline: every entry PASS with 0 differ
printf '#!/bin/sh\nb=out/baseline/$2; mkdir -p $b; echo $2 >$b/commit\nfor e in e1 e2 e3; do printf "%%s\\tPASS\\t0/1\\t0\\t0\\n" $e; done >$b/table.tsv\necho $b\n' >"$p/w/tools/baseline.sh"
# ab-bytes --baseline <bl> <bin> <entry>…: each entry PASS, same bytes; the replayed entries in $PROVE_REC
cat >"$p/w/tools/ab-bytes.sh" <<'EOF'
#!/bin/sh
shift 3
echo "ab-bytes $*" >>"$PROVE_REC"
mkdir -p out/ab-runs/t
for e in "$@"; do echo "PASS    $e    0/1 differ, 0 payload≠, 0 state≠ [1s] out/regress/$e/last-t"; done >out/ab-runs/t/b.regress.txt
for e in "$@"; do echo "same $e"; done
echo "ab-bytes: done (out/ab-runs/t)"
EOF
# ab-needed: AN=skip (exit 3), all (ALL + a targeted pick), else the picks named in AN
cat >"$p/w/tools/ab-needed.sh" <<'EOF'
#!/bin/sh
[ "$1" = --draw ] && { head -n "$2"; exit 0; }
case $AN in
  skip) echo "skip: the diff reaches no port fn the replay runs"; exit 3 ;;
  all) echo "ab-needed: ALL: tools/replay/src/x.rs: the replay binary links it" >&2; echo e1 ;;
  *) echo "$AN" | tr , '\n' ;;
esac
EOF
# replay stubs: --build-info names HEAD; a capture run writes a report unless CRASH names its side
for side in branch master; do
  cat >"$p/bin/replay-$side" <<EOF
#!/bin/sh
[ "\$1" = --build-info ] && { echo "{\"commit\":\"\$(git rev-parse HEAD)\",\"dirty\":false}"; exit 0; }
[ "\$1" = regress ] && { env | grep '^RSF_REGRESS_' | grep -v LEASE >"\$PROVE_REC.env"; shift 5
  for e in "\$@"; do echo "PASS    \$e    0/1 differ, 0 payload≠, 0 state≠ [1s] out/regress/\$e/last-t"; done; exit 0; }
while [ \$# -gt 0 ]; do [ "\$1" = --out ] && o=\$2; shift; done
[ "\$CRASH" = $side ] && { echo "thread 'main' panicked"; exit 101; }
mkdir -p "\$o" && echo '{"totals":{"differ":1,"payload":0},"state":{"totals":{"differences":2}}}' >"\$o/report.json" && echo $side >"\$o/ours.jsonl"
EOF
done
printf '#!/bin/sh\nmkdir -p target/sim && cp "%s/bin/replay-branch" target/sim/replay\n' "$p" >"$p/bin/cargo"
chmod +x "$p/w/tools/"*.sh "$p/bin/"*
mkdir -p "$p/cap" && echo '{}' >"$p/cap/tap.jsonl"
echo out/ >"$p/w/.gitignore" && echo base >"$p/w/f.txt"
pg add -A && pg commit -q -m base && pg branch -M master && pg push -q origin master
pg checkout -q -b fix-a && echo fix >"$p/w/g.txt" && pg add -A && pg commit -q -m fix
# prove [env…] [-- args]: a fresh run; summary in $p/out, rc in $p/rc
prove() {
  local env=()
  while [ $# -gt 0 ] && [ "$1" != -- ]; do env+=("$1"); shift; done
  [ "${1:-}" = -- ] && shift
  : >"$PROVE_REC"
  (cd "$p/w" && env PATH="$p/bin:$PATH" "${env[@]}" tools/prove.sh "$@" >"$p/out" 2>&1); echo $? >"$p/rc"
}
said() { grep -q -- "$1" "$p/out" && grep -qx "$2" "$p/rc"; }

prove X=1 -- --entries e2
check "prove: ready without --ship never ships" 0 bash -c "$(declare -f said); p='$p'; said 'ready to ship: yes' 0 && ! grep -qx ship '$PROVE_REC'"
prove X=1 -- --entries e2 --ship
check "prove --ship: ships when ready" 0 grep -qx ship "$PROVE_REC"
prove AN=e3 -- --reach
check "prove --reach: the picks only" 0 bash -c "$(declare -f said); p='$p'; said 'entries (reach): 1;' 0 && grep -qx 'ab-bytes e3' '$PROVE_REC'"
prove AN=all -- --reach
check "prove --reach: ALL replays every entry" 0 bash -c "grep -qx 'ab-bytes e1 e2 e3' '$PROVE_REC' && grep -q 'reach: all, tools/replay' '$p/out'"
prove AN=skip -- --reach
check "prove --reach: none reached draws 5" 0 bash -c "grep -qx 'ab-bytes e1 e2 e3' '$PROVE_REC' && grep -q 'reach: none (the diff reaches' '$p/out'"
prove CRASH=master -- --entries e1 --capture "$p/cap"
check "prove --capture: master crashing doesn't block, the branch's counts shown" 0 bash -c "$(declare -f said); p='$p'
  said 'capture cap: master: crashed (exit 101) .*; branch: differ 1, payload 0, state 2' 0 && said 'ready to ship: yes' 0"
prove CRASH=branch -- --entries e1 --capture "$p/cap"
check "prove --capture: the branch crashing blocks" 0 bash -c "$(declare -f said); p='$p'; said 'capture cap: branch: crashed (exit 101)' 1"
prove X=1 -- --entries e1 --capture "$p/cap"
check "prove --capture: both sides ran, counts before→after" 0 bash -c "$(declare -f said); p='$p'; said 'capture cap: differ 1→1, payload 0→0, state 2→2, bytes DIFF' 0"
# the real baseline.sh builds master's side: a trial's RSF_REGRESS_* never reaches it; a staged truth builds apart
cp "$wt/tools/baseline.sh" "$p/w/tools/" && printf '#!/bin/sh\ngit worktree add -q --detach "$1" "$3"\n' >"$p/w/tools/worktree-add.sh"
chmod +x "$p/w/tools/"*.sh && pg add -A && pg commit -q -m 'real baseline'
m=$(pg rev-parse master) bl=$p/w/out/baseline
rm -rf "$bl" && prove RSF_REGRESS_FRAME_GRID=1 RSF_REGRESS_SERVER=x -- --entries e1
check "prove: a trial's RSF_REGRESS_* never reaches master's baseline" 0 bash -c "[ -s '$bl/$m/table.tsv' ] && [ -f '$PROVE_REC.env' ] && ! grep -q . '$PROVE_REC.env'"
mkdir -p "$p/truth" && echo a >"$p/truth/x"
rm -rf "$bl" "$PROVE_REC.env" && prove RSF_REGRESS_TRUTH="$p/truth" RSF_REGRESS_FRAME_GRID=1 -- --entries e1
check "prove: a staged truth's baseline is master on it, apart in truth-<key>/" 0 bash -c "[ -s \"\$(echo '$bl'/truth-*/$m/table.tsv)\" ] && [ ! -e '$bl/$m' ] &&
  [ \"\$(cat '$PROVE_REC.env')\" = 'RSF_REGRESS_TRUTH=$p/truth' ]"
