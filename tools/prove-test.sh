#!/usr/bin/env bash
# tools/prove.sh on a toy origin + branch with stub cargo, replays, baseline, ab-bytes, ab-needed and checks.
# Sourced by tools/script-tests.sh (needs $d, $wt, check).
p=$d-prove
rm -rf "${p:?}" && mkdir -p "$p/bin" || exit 2
git init -q --bare "$p/origin.git" && git clone -q "$p/origin.git" "$p/w" 2>/dev/null
pg() { git -C "$p/w" "$@"; }
pg config user.email t@t && pg config user.name t
mkdir -p "$p/w/tools" "$p/w/data/regress" && cp "$wt/tools/prove.sh" "$wt/tools/rundir-lib.sh" "$wt/tools/wire-judge.py" \
  "$wt/tools/proof-accept.sh" "$wt/tools/fastgate.sh" "$wt/tools/docs-only.sh" "$wt/tools/rm-out.sh" "$p/w/tools/"
for e in e1 e2 e3; do echo "name = \"$e\"" >"$p/w/data/regress/$e.toml"; done
export PROVE_REC=$p/rec WIDE_LOAD=0
# replay_jobs: 11 on an idle box only; a gate mark, a queued push or a held gate slot keeps 7
rj() { (. "$wt/tools/lock-lib.sh" && WIDE_LOAD=$1 replay_jobs "$p/w"); }
mkdir -p "$p/w/out/regress" "$p/w/out/fastgate"
check "replay_jobs: idle box: 11" 0 test "$(rj 1000)" = 11
check "replay_jobs: loaded box: 7" 0 test "$(rj 0)" = 7
: >"$p/w/out/regress/.merge-pending.1"
check "replay_jobs: the fast gate replaying: 7" 0 test "$(rj 1000)" = 7
rm -f "$p/w/out/regress/.merge-pending.1" && echo x >"$p/w/out/fastgate/queue.txt"
check "replay_jobs: a push queued: 7" 0 test "$(rj 1000)" = 7
rm -f "$p/w/out/fastgate/queue.txt" && : >"$p/w/out/regress/.gate.lock"
(exec 9>"$p/w/out/regress/.gate.lock" && flock 9 && exec sleep 30) & fl=$!
check "replay_jobs: the gate slot held: 7" 0 bash -c "for i in \$(seq 50); do [ \"\$($(declare -f rj); wt='$wt' p='$p' rj 1000)\" = 7 ] && exit 0; sleep 0.1; done; exit 1"
kill "$fl" 2>/dev/null; wait "$fl" 2>/dev/null; unset -f rj
for s in quickcheck det-build; do printf '#!/bin/sh\necho "%s $*" >>"$PROVE_REC"\n' "$s" >"$p/w/tools/$s.sh"; done
echo '[ -z "$QC_FAIL" ] || { echo "porttags lint FAIL"; exit 1; }' >>"$p/w/tools/quickcheck.sh"
# emit-merge-regen: REGEN=1 commits a regenerated file as the real one does
printf '#!/bin/sh\n[ -z "$REGEN" ] || { echo gen >gen.txt; git add gen.txt; git commit -q -m regen; }\n' >"$p/w/tools/emit-merge-regen.sh"
# prepush: PP_RELINK=1 rebuilds target/sim/replay as a real one might; PP_FAIL=1 fails (not its --trailers)
cat >"$p/w/tools/prepush.sh" <<'EOF'
#!/bin/sh
echo "prepush $*" >>"$PROVE_REC"
echo "prefer $1 ${RBUILD_PREFER:-none} ${RBUILD_REMOTE_AHEAD:-none}" >>"$PROVE_REC"
[ -z "$PP_RELINK" ] || echo relinked >target/sim/replay
[ -z "$PP_FAIL" ] || [ "$1" = --trailers ] || { echo "prepush FAIL after 1 s"; exit 1; }
EOF
printf '#!/bin/sh\necho ship >>"$PROVE_REC"\necho "SHIP toy pushed"\n' >"$p/w/tools/ship.sh"
printf '#!/bin/sh\nshift\nexec "$@"\n' >"$p/w/tools/locked.sh"
printf '#!/bin/sh\necho "%s/bin/replay-master"\n' "$p" >"$p/w/tools/replay-at.sh"
# baseline: every entry PASS with 0 differ
printf '#!/bin/sh\nb=out/baseline/$2; mkdir -p $b; echo $2 >$b/commit\nfor e in e1 e2 e3; do printf "%%s\\tPASS\\t0/1\\t0\\t0\\n" $e; done >$b/table.tsv\necho $b\n' >"$p/w/tools/baseline.sh"
# ab-bytes --baseline <bl> <bin> <entry>…: each entry PASS, same bytes; the replayed entries in $PROVE_REC
cat >"$p/w/tools/ab-bytes.sh" <<'EOF'
#!/bin/sh
# PP_BESIDE=1: prepush must have started (up to 5 s) before the replays end
[ -z "$PP_BESIDE" ] || for i in 1 2 3 4 5 6 7 8 9 10; do grep -q '^prepush' "$PROVE_REC" && break; sleep 0.5; done
grep -q '^prepush' "$PROVE_REC" && echo "ab-bytes: prepush running" >>"$PROVE_REC"
echo "ab-bin $3" >>"$PROVE_REC"
shift 3
echo "ab-bytes $*" >>"$PROVE_REC"
mkdir -p out/ab-runs/t/b
for e in "$@"; do [ "$e" = "$WIREFAIL" ] && { echo "FAIL    $e    1/1 differ, 0 payload≠, 0 state≠, 1 causes — WORSE: differ 1>0 [1s] out/regress/$e/last-t"; continue; }
  echo "PASS    $e    0/1 differ, 0 payload≠, 0 state≠ [1s] out/regress/$e/last-t"; done >out/ab-runs/t/b.regress.txt
for e in "$@"; do echo "ours.jsonl $(printf '%064d' 0)" >"out/ab-runs/t/b/$e.sums"; done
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
[ "\$1" = --build-info ] && { echo "{\"commit\":\"\${C:-\$(git rev-parse HEAD)}\",\"dirty\":false}"; exit 0; }
[ "\$1" = regress ] && { env | grep '^RSF_REGRESS_' | grep -v LEASE >"\$PROVE_REC.env"; echo "regress $side \$*" >>"\$PROVE_REC"
  case " \$* " in *" --cached-only "*) [ -n "\$CACHEMISS" ] && { echo "regress: 1 of 3 entries not cached for this binary (first: e1)"; exit 3; }
    case " \$* " in *" --fresh "*) echo "regress: 0 of 3 entries not cached for this binary (first: -)"; exit 3 ;; esac ;; esac
  for e in "\$@"; do case \$e in regress|run|-*|[0-9]*) continue ;; esac
    echo "PASS    \$e    0/1 differ, 0 payload≠, 0 state≠ [1s] out/regress/\$e/last-t"; done; exit 0; }
while [ \$# -gt 0 ]; do [ "\$1" = --out ] && o=\$2; shift; done
[ "\$CRASH" = $side ] && { echo "thread 'main' panicked"; exit 101; }
mkdir -p "\$o" && echo '{"totals":{"differ":1,"payload":0},"state":{"totals":{"differences":2}}}' >"\$o/report.json" && echo $side >"\$o/ours.jsonl"
EOF
done
# cargo: the built replay names the commit it was built from (C=)
cat >"$p/bin/cargo" <<EOF
#!/bin/sh
[ "\$1" = metadata ] && { echo "{\"target_directory\":\"\$PWD/target\"}"; exit 0; }
echo "cargo \$*" >>"\$PROVE_REC"
mkdir -p target/sim && { echo '#!/bin/sh'; echo "C=\$(git rev-parse HEAD)"; tail -n +2 "$p/bin/replay-branch"; } >target/sim/replay && chmod +x target/sim/replay
EOF
# replay_inputs.py: the toy's replay build inputs are src/; `outside` fails while $PROVE_REC.uncounted exists
printf '%s\n' 'import os, subprocess, sys' 'if sys.argv[1] == "touched":' \
  '    d = subprocess.run(["git", "diff", "--name-only", sys.argv[2]], capture_output=True, text=True, check=True).stdout.split()' \
  '    hit = [f for f in d if f.startswith("src/")]' '    hit and print(hit[0])' '    sys.exit(0 if hit else 3)' \
  'if os.path.exists(os.environ["PROVE_REC"] + ".uncounted"): sys.exit("uncounted: y.txt")' >"$p/w/tools/replay_inputs.py"
chmod +x "$p/w/tools/"*.sh "$p/bin/"*
mkdir -p "$p/cap" && echo '{}' >"$p/cap/tap.jsonl"
printf 'out/\ntarget/\n' >"$p/w/.gitignore" && echo base >"$p/w/f.txt"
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
prove REGEN=1 -- --entries e2
check "prove: the tree proven has emit/generated/ regenerated as the gate's merge" 0 bash -c "$(declare -f said); p='$p'
  said 'ready to ship: yes' 0 && [ \"\$(git -C '$p/w' log -1 --format=%s)\" = regen ]"
prove QC_FAIL=1 -- --entries e2 --ship
check "prove: a failed quickcheck ends it unbuilt, naming the finding" 0 bash -c "$(declare -f said); p='$p'
  said 'quickcheck: porttags lint FAIL' 1 && said 'PROVE not-ready' 1 && ! grep -qE '^(det-build|prepush\$|ab-bytes|ship)' '$PROVE_REC'"
prove AN=e3 -- --reach
check "prove --reach: the picks only" 0 bash -c "$(declare -f said); p='$p'; said 'entries (reach): 1;' 0 && grep -qx 'ab-bytes e3' '$PROVE_REC'"
prove AN=all -- --reach
check "prove --reach: ALL replays every entry" 0 bash -c "grep -qx 'ab-bytes e1 e2 e3' '$PROVE_REC' && grep -q 'reach: all, tools/replay' '$p/out'"
prove AN=skip -- --reach
check "prove --reach: none reached draws 5" 0 bash -c "grep -qx 'ab-bytes e1 e2 e3' '$PROVE_REC' && grep -q 'reach: none (the diff reaches' '$p/out'"
prove CRASH=master -- --entries e1 --capture "$p/cap"
check "prove --capture: master crashing doesn't block, the branch's counts shown" 0 bash -c "$(declare -f said); p='$p'
  said 'capture cap: master: crashed (exit 101) .*; branch: differ 1, payload 0, state 2' 0 && said 'ready to ship: yes' 0"
# a new second: a run dir of the same stamp would still hold the last run's capture report
sleep 1 && prove CRASH=branch -- --entries e1 --capture "$p/cap"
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

# master one commit past its newest baseline (m's): compared with m, c2 named as not covered, nothing built
prove -- --entries e1
pg checkout -q master && echo c2 >"$p/w/h.txt" && pg add h.txt && pg commit -q -m c2 && pg push -q origin master && pg checkout -q fix-a
c2=$(pg rev-parse master)
rm -f "$PROVE_REC.env" && prove -- --entries e1
check "prove: no baseline of the merge base: the newest ancestor's, the uncovered commits named, nothing built" 0 bash -c "$(declare -f said); p='$p'
  said 'vs master ${m:0:9}, the newest baseline: 1 master commit(s) up to the merge base ${c2:0:9} not covered' 0 && [ ! -e '$PROVE_REC.env' ] && [ ! -e '$bl/$c2' ]"
prove -- --entries e1 --exact-base
check "prove --exact-base: waits for (builds) the merge base's own" 0 bash -c "$(declare -f said); p='$p'; said 'vs master ${c2:0:9}\$' 0 && [ -s '$bl/$c2/table.tsv' ]"
check "prove: a proof of some entries writes no manifest" 1 test -e "$p/w/$(grep -o 'out/prove/[^ ]*/' "$p/out" | tail -n 1)manifest"
check "prove: a proof without a manifest keeps no copy of its replay" 1 test -e "$p/w/$(grep -o 'out/prove/[^ ]*/' "$p/out" | tail -n 1)bin"
sleep 1 && prove PP_BESIDE=1 PP_RELINK=1 -- --entries e1
check "prove: prepush runs beside the replays, which run a copy prepush's cargo can't relink" 0 bash -c "$(declare -f said); p='$p'; said 'ready to ship: yes' 0 &&
  grep -qx 'ab-bytes: prepush running' '$PROVE_REC' && grep -q '^ab-bin $p/w/out/prove/fix-a/.*/bin/replay\$' '$PROVE_REC' && grep -q 'checks: .*prepush ok' '$p/out'"
sleep 1 && prove PP_FAIL=1 -- --entries e1
check "prove: a prepush failure beside the replays blocks and is named" 0 bash -c "$(declare -f said); p='$p'; said 'ready to ship: no (.*pp' 1 && said '  prepush: prepush FAIL' 1"
check "prove: prepush builds where prepush.sh picks by default" 0 grep -qx 'prefer  none none' "$PROVE_REC"
sleep 1 && prove PROVE_PREPUSH_PREFER=remote-only -- --entries e1
check "prove: PROVE_PREPUSH_PREFER sends prepush alone to buildbox" 0 grep -qx 'prefer  remote-only 0' "$PROVE_REC"
: >"$PROVE_REC.uncounted"; sleep 1 && prove -- --entries e1; rm -f "$PROVE_REC.uncounted"
check "prove: a file the build read that replay_inputs.py doesn't count ends it unreplayed" 0 bash -c "$(declare -f said); p='$p'; said 'replay inputs: uncounted: y.txt' 1 && ! grep -q '^ab-bytes' '$PROVE_REC'"

# a full proof the gate may accept (tools/proof-accept.sh, fastgate.sh); gate stubs in the toy first
printf '#!/bin/sh\nexit 0\n' >"$p/w/tools/emit-merge-regen.sh"
printf '#!/bin/sh\necho "wave-judge $*" >>"$PROVE_REC"\necho "wave-judge: 0 fail(s) left"\n' >"$p/w/tools/wave-judge.sh"
chmod +x "$p/w/tools/"*.sh && pg add -A && pg commit -q -m 'gate stubs'
sleep 1 && prove PP_RELINK=1 -- --full
r=$p/w/$(grep -o 'out/prove/[^ ]*/' "$p/out" | tail -n 1)
check "prove --full: a ready full proof writes a manifest that verifies, the replay that ran kept" 0 bash -c \
  "grep -qx 'mode full' '$r/manifest' && grep -qx 'env -' '$r/manifest' && sha256sum --quiet -c '$r/manifest.sha256' && '$r/bin/replay' --build-info | grep -q \"\$(git -C '$p/w' rev-parse HEAD)\""
# a keyed input moved while it ran (REGRESS.md § Outcome cache): the gate would miss its outcomes
sleep 1 && prove CACHEMISS=1 -- --full
r2=$p/w/$(grep -o 'out/prove/[^ ]*/' "$p/out" | tail -n 1)
check "prove --full: outcomes not cached at the proof's end write no manifest, saying why" 0 bash -c "$(declare -f said); p='$p'
  said 'no manifest, the gate re-runs every entry: outcomes not cached at the proof.s end .*1 of 3 entries not cached' 0 && [ ! -e '$r2/manifest' ] && [ ! -e '$r2/bin' ]"
pg push -q origin fix-a
gc=$p/gc
git clone -q "$p/origin.git" "$gc" 2>/dev/null && ln -s "$p/w/out" "$gc/out" && git -C "$gc" config user.email t@t && git -C "$gc" config user.name t
# pa [env…] -- <tip>: proof-accept.sh check in the gate checkout at the proven head; output in $p/pa.out
pa() {
  local e=(); while [ "$1" != -- ]; do e+=("$1"); shift; done
  git -C "$gc" fetch -q && git -C "$gc" checkout -q -f --detach origin/fix-a
  (cd "$gc" && env "${e[@]}" tools/proof-accept.sh check "$2" >"$p/pa.out" 2>&1)
}
check "proof-accept: the proven tree on its own base is accepted" 0 bash -c "$(declare -f pa); p='$p' gc='$gc'; pa -- $c2 && grep -q '^out/prove/fix-a/' '$p/pa.out'"
check "proof-accept: the proven tree on a tip the proof didn't compare with is accepted (the gate re-judges)" 0 bash -c "$(declare -f pa); p='$p' gc='$gc'; pa -- $m && grep -q '^out/prove/fix-a/' '$p/pa.out'"
check "proof-accept: a tree adding no proven commit has no proof" 1 bash -c "git -C '$gc' checkout -q -f --detach origin/master && echo x >'$gc/x.txt' && git -C '$gc' add x.txt &&
  git -C '$gc' commit -q -m x && (cd '$gc' && tools/proof-accept.sh check $c2)"
printf '#!/bin/sh\necho elsewhere\n' >"$p/bin/uname" && chmod +x "$p/bin/uname"
check "proof-accept: a proof from another host falls back" 2 bash -c "$(declare -f pa); p='$p' gc='$gc'; pa PATH='$p/bin:$PATH' -- $c2; r=\$?; grep -q 'proven on' '$p/pa.out' && exit \$r"
rm -f "$p/bin/uname"
# fastgate.sh --dry on the toy: the accepted proof's cached outcomes stand in for the replays; a cache miss replays
fgd() { : >"$PROVE_REC"; git -C "$gc" checkout -q -f --detach origin/master
  (cd "$gc" && env -u FG_LOCKED PATH="$p/bin:$PATH" FG_ROOT="$gc" AN=e1 "$@" tools/fastgate.sh --dry fix-a 2>&1 | tail -n 1) >"$p/fg.out"
  fr=$(ls -td "$p/w/out/fastgate/runs/"*fix-a | head -n 1); }
fgd
check "fastgate: a matching proof is accepted: its cached outcomes ratchet, the gate's replay doesn't run" 0 bash -c "grep -q 'FASTGATE DRY fix-a' '$p/fg.out' &&
  grep -q '^proof-accepted: ' '$fr/select.txt' && grep -q 'regress run --update --cached-only' '$PROVE_REC' && ! grep -q 'regress run --update -j' '$PROVE_REC' && grep -q '^sums ' '$fr/proof'"
check "fastgate: an accepted proof's kept replay judges and lands: nothing built" 0 bash -c "! grep -q '^cargo build' '$PROVE_REC' &&
  grep -q '^wave-judge --bin .*/out/prove/fix-a/.*/bin/replay ' '$PROVE_REC'"
sleep 1 && fgd CACHEMISS=1
check "fastgate: a proof that falls back builds the gate's own replay" 0 bash -c "grep -q '^cargo build' '$PROVE_REC' && grep -q '^wave-judge --bin target/sim/replay ' '$PROVE_REC'"
check "fastgate: a proof whose outcomes aren't cached falls back to the normal run, saying why" 0 bash -c "grep -q 'FASTGATE DRY fix-a' '$p/fg.out' &&
  ! grep -q proof-accepted '$fr/select.txt' && grep -q 'cached run exit 3' '$fr/proof.txt' && grep -q 'regress run --update -j' '$PROVE_REC' && [ ! -e '$fr/proof' ]"
sleep 1 && prove RSF_REGRESS_FRAME_GRID=1 -- --full
check "proof-accept: a proof under a trial variable falls back" 2 bash -c "$(declare -f pa); p='$p' gc='$gc'; pa -- $c2; r=\$?; grep -q 'proven under RSF_REGRESS_FRAME_GRID' '$p/pa.out' && exit \$r"
echo tampered >>"$p/w/out/ab-runs/t/b/e2.sums"
check "proof-accept: a result file changed since the proof falls back" 2 bash -c "$(declare -f pa); p='$p' gc='$gc'; pa -- $c2; r=\$?; grep -q 'result files changed' '$p/pa.out' && exit \$r"
rr=$p/w/out/prove/fix-a/zz-remote && mkdir -p "$rr" && : >"$rr/compare.txt"
(cd "$p/w" && tools/proof-accept.sh write "$rr" "$(git rev-parse HEAD)" "$c2" "$c2" 3 out/ab-runs/t - buildbox)
check "proof-accept: a remote proof (no replay here) falls back" 2 bash -c "$(declare -f pa); p='$p' gc='$gc'; pa -- $c2; r=\$?; grep -q 'no local replay (remote buildbox)' '$p/pa.out' && exit \$r"
# a fresh proof; forge <key> <value>: its copy with one manifest line changed and rehashed, the newest manifest
sleep 1 && prove -- --full && pg push -q origin fix-a
r=$(realpath "$p/w/$(grep -o 'out/prove/[^ ]*/' "$p/out" | tail -n 1)") fz=$p/w/out/prove/fix-a/zz-forged
check "proof-accept: a fresh proof of the tree is accepted again" 0 bash -c "$(declare -f pa); p='$p' gc='$gc'; pa -- $c2 && grep -qx 'out/prove/fix-a/${r##*/}' '$p/pa.out'"
forge() { rm -rf "$fz" && cp -a "$r" "$fz" && sed -i "s#$r#$fz#g; s#^$1 .*#$1 $2#" "$fz/manifest" &&
  awk '{ print $2 }' "$r/manifest.sha256" | sed "s#^$r/#$fz/#" | xargs -d '\n' sha256sum >"$fz/manifest.sha256"; }
mkdir -p "$p/w/out/ab-runs/t2/b" && cp "$p/w/out/ab-runs/t/b/e1.sums" "$p/w/out/ab-runs/t/b/e2.sums" "$p/w/out/ab-runs/t2/b/"
for kv in 'mode partial|not a ready full proof' 'ready no|not a ready full proof' 'entries 2|2 entries proven, 3 here' \
  "ab $p/w/out/ab-runs/t2|sums for 2 of 3 entries" 'env RSF_TRUTH|proven under RSF_TRUTH' 'host elsewhere|proven on elsewhere' \
  "head $m|the kept replay is the build of '$(pg rev-parse HEAD) false', not of the proven head ${m:0:9}"; do
  forge ${kv%%|*}
  check "proof-accept: a manifest's '${kv%% *}' that doesn't hold falls back" 2 bash -c "$(declare -f pa); p='$p' gc='$gc'; pa -- $c2; r=\$?; grep -qF \"${kv#*|}\" '$p/pa.out' && exit \$r"
done
rm -rf "$fz"
# master moves past the proof: the gate's merge is another tree; it stands for the proof when no replay build input moved
pg checkout -q master && echo doc >"$p/w/doc.txt" && pg add doc.txt && pg commit -q -m doc && pg push -q origin master && pg checkout -q fix-a
pam() { git -C "$gc" fetch -q && git -C "$gc" checkout -q -f --detach origin/master && git -C "$gc" merge -q --no-edit origin/fix-a &&
  (cd "$gc" && tools/proof-accept.sh check origin/master >"$p/pa.out" 2>&1); }
check "proof-accept: master moved off the replay's build inputs: accepted, the other paths noted" 0 bash -c "$(declare -f pam); p='$p' gc='$gc'; pam &&
  grep -qx 'out/prove/fix-a/${r##*/}' '$p/pa.out' && grep -q 'differs from the proven head .* in 1 path(s), none a replay build input' '$p/pa.out'"
sleep 1 && fgd
check "fastgate: master moved off the replay's inputs: the proof is accepted" 0 bash -c "grep -q 'FASTGATE DRY fix-a' '$p/fg.out' &&
  grep -q '^proof-accepted: ' '$fr/select.txt' && ! grep -q 'regress run --update -j' '$PROVE_REC'"
pg checkout -q master && mkdir -p "$p/w/src" && echo code >"$p/w/src/x.rs" && pg add src && pg commit -q -m code && pg push -q origin master && pg checkout -q fix-a
check "proof-accept: master moved a replay build input: falls back naming it" 2 bash -c "$(declare -f pam); p='$p' gc='$gc'; pam; r=\$?
  grep -q 'a replay build input differs from the proven head .*: src/x.rs' '$p/pa.out' && exit \$r"

. "$wt/tools/prove-rejudge-test.sh"

# baseline.sh harvest: a landing gate's verdicts and outputs count toward its commit's baseline; the rest is replayed
pg checkout -q master && echo c3 >"$p/w/src/x.rs" && pg commit -q -am c3 && c3=$(pg rev-parse HEAD) && pg checkout -q fix-a
gr=$p/w/out/fastgate/runs/20990101-000000-g && mkdir -p "$gr" && echo "$c3" >"$gr/head"
for e in e1 e2; do mkdir -p "$p/w/out/regress/$e/last-g-1" && echo "{}" >"$p/w/out/regress/$e/last-g-1/report.json" && echo "o$e" >"$p/w/out/regress/$e/last-g-1/ours.jsonl"
  echo "PASS    $e    3/9 differ, 1 payload≠, 2 state≠ [1s] out/regress/$e/last-g-1"; done >"$gr/regress.txt"
echo "ERROR   e3    replay timed out" >>"$gr/regress.txt"
: >"$PROVE_REC" && (cd "$p/w" && tools/baseline.sh harvest "$c3" && tools/baseline.sh get "$c3" >/dev/null 2>&1)
check "baseline: the gate's run counts (verdicts, counts, sums); only what it didn't judge is replayed" 0 bash -c "grep -qx 'regress master regress run --fresh -j 7 e3' '$PROVE_REC' &&
  [ \$(grep -c '^regress ' '$PROVE_REC') = 1 ] && grep -qxP 'e1\tPASS\t3/9\t1\t2' '$bl/$c3/table.tsv' && [ \$(wc -l <'$bl/$c3/table.tsv') = 3 ] &&
  grep -q \"^ours.jsonl \$(echo oe1 | sha256sum | cut -c1-64)\$\" '$bl/$c3/sums/e1.sums' && grep -q '^2 of 3 entries' '$bl/$c3/gate' && [ ! -e '$bl/.gate-$c3' ]"
# later <path>: a master commit changing that file, and its baseline built; its sha in $c
later() { pg checkout -q master && mkdir -p "$(dirname "$p/w/$1")" && echo later >>"$p/w/$1" && pg add -A && pg commit -q -m later && c=$(pg rev-parse HEAD) && pg checkout -q fix-a
  : >"$PROVE_REC"; (cd "$p/w" && tools/baseline.sh get "$c" >/dev/null 2>&1); }
later tools/x.sh
check "baseline: a commit the replays read nothing of copies its ancestor's: nothing replayed" 0 bash -c "! grep -q '^regress ' '$PROVE_REC' && grep -qx '$c3' '$bl/$c/from' && [ \"\$(cat '$bl/$c/commit')\" = $c ]"
for f in src/x.rs data/regress/e1.toml; do
  later "$f"
  check "baseline: a commit changing $f is replayed" 0 bash -c "grep -q '^regress ' '$PROVE_REC' && [ ! -e '$bl/$c/from' ]"
done
unset -f later
pg checkout -q master && echo c4 >"$p/w/src/x.rs" && pg commit -q -am c4 && c4=$(pg rev-parse HEAD) && pg checkout -q fix-a
gr=$p/w/out/fastgate/runs/20990101-000001-g && mkdir -p "$gr/sums" && echo "$c4" >"$gr/head" && printf 'sums %s\n' "$gr/sums" >"$gr/proof"
for e in e1 e2 e3; do echo "PASS    $e    0/1 differ, 0 payload≠, 0 state≠ [0.0s cached]"; echo "ours.jsonl $(printf '%064d' 7)" >"$gr/sums/$e.sums"; done >"$gr/regress.txt"
: >"$PROVE_REC" && (cd "$p/w" && tools/baseline.sh harvest "$c4" && tools/baseline.sh get "$c4" >/dev/null 2>&1)
check "baseline: an accepted proof's sums stand in for its cached lines: nothing replayed" 0 bash -c "! grep -q '^regress ' '$PROVE_REC' &&
  [ \$(wc -l <'$bl/$c4/table.tsv') = 3 ] && cmp -s '$gr/sums/e3.sums' '$bl/$c4/sums/e3.sums'"
unset -f pa fgd
