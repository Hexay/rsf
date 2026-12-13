#!/usr/bin/env bash
# Script tests for the wave tooling (docs-only, wave-hashes, ab-needed, wave-declared, replay-at, ab-bytes, out-prune, prepush --dry, lock order, gate classes) on a toy
# repo with stub porttags/locked.sh; no real build, lock or out/ touched (~10 s).
# usage: tools/wave-tools-test.sh <scratch dir>   (prints `ok|FAIL <case>`, exit 1 on any FAIL)
set -u
# ab-bytes refuses to start inside a gate hold
unset RSF_GATE_HELD AB_HELD
wt=$(cd "$(dirname "$0")/.." && pwd)
[ $# = 1 ] || { sed -n '4p' "$0" >&2; exit 2; }
mkdir -p "$1" || exit 2
d=$(cd "$1" && pwd)/toy
rm -rf "${d:?}" && mkdir -p "$d" || exit 2
# the toy's A/Bs cover every entry it has, which ab-bytes refuses agents; the refusal's own cases unset it
export AB_FULL_OK=1
bad=0
check() { # check <case> <want rc> <cmd…>
  local name=$1 want=$2 rc out; shift 2
  out=$("$@" 2>&1); rc=$?
  if [ "$rc" = "$want" ]; then echo "ok   $name"; else echo "FAIL $name: rc $rc want $want: ${out:0:200}"; bad=1; fi
}
# a script run directly needs its mode bit in git (bin-archive.sh at 100644 skipped every wave's archive): a shebang
# means 100755; sourced libs have none. Top level only: a subdir is a crate's, and a mode change there selects it
noexec() { git -C "$wt" ls-files -s ':(glob)tools/*.sh' | while read -r m _ _ f; do [ "$m" = 100755 ] || [ "$(head -c2 "$wt/$f")" != '#!' ] || echo "$f"; done | grep . && return 1; return 0; }
check "tools: every tools/*.sh with a shebang is 100755 in git" 0 noexec
g() { git -C "$d" "$@"; }
commit() { g add -A && g commit -q -m "$1" && g rev-parse HEAD; }

g init -q -b master && g config user.email t@t && g config user.name t
mkdir -p "$d/tools" "$d/crates/a/src" "$d/docs" "$d/research"
cp "$wt/tools/docs-only.sh" "$d/tools/"
echo 'pub fn f() {}' >"$d/crates/a/src/lib.rs"
echo x >"$d/docs/A.md"
c0=$(commit base)
do_() { (cd "$d" && tools/docs-only.sh "$@"); }

echo y >>"$d/docs/A.md"; echo r >"$d/research/n.md"; echo h >"$d/HANDOVER.md"
c1=$(commit docs)
check "docs-only: md, docs/, research/" 0 do_ "$c0" "$c1"
echo '{}' >"$d/docs/fig.json"
c2=$(commit docs-json)
check "docs-only: any file under docs/" 0 do_ "$c1" "$c2"
echo 'pub fn g() {}' >>"$d/crates/a/src/lib.rs"
c3=$(commit code)
check "not docs-only: a .rs" 1 do_ "$c2" "$c3"
check "not docs-only: docs + code range" 1 do_ "$c0" "$c3"
g mv crates/a/src/lib.rs docs/lib.rs
c4=$(commit rename)
check "not docs-only: rename code -> docs/" 1 do_ "$c3" "$c4"
g mv docs/lib.rs crates/a/src/lib.rs
echo 'pub const R: &str = include_str!("../README.md");' >>"$d/crates/a/src/lib.rs"
echo r >"$d/crates/a/README.md"
c5=$(commit include)
echo r2 >>"$d/crates/a/README.md"
c6=$(commit readme)
check "not docs-only: include_str!'d md" 1 do_ "$c5" "$c6"
check "not docs-only: empty diff" 1 do_ "$c6" "$c6"
check "docs-only --code: docs + code range lists only the code" 0 test "$(do_ --code "$c0" "$c3")" = crates/a/src/lib.rs
check "docs-only --code: include_str!'d md counts" 0 test "$(do_ --code "$c5" "$c6")" = crates/a/README.md
check "docs-only --code: docs-only diff lists nothing" 0 test -z "$(do_ --code "$c0" "$c1")"

# wave-hashes: two waves' run dirs of entries a (line shifts only), b (an output changed), c (coverage/report only)
cp "$wt/tools/wave-hashes.sh" "$d/tools/"
wh() { (cd "$d" && tools/wave-hashes.sh "$@"); }
run() { # run <entry> <pid> <randlog line> <det line> <ours> <coverage>
  local r=$d/out/regress/$1/last-x-$2
  mkdir -p "$r"
  echo "{\"at\":\"crates/rsf-server/src/a.rs:$3\",\"v\":1}" >"$r/randlog.jsonl"
  echo "{\"ev\":\"uid\",\"site\":\"crates/rsf-server/src/b.rs:$4\"}" >"$r/det-spawns.jsonl"
  echo "$5" >"$r/ours.jsonl"; echo "$6" >"$r/coverage.json"; echo "$2" >"$r/report.json"; echo log >"$r/server.log"
  echo "{\"fns\":[\"$2\"]}" >"$r/probe.fns.json"
  echo "PASS    $1   0/1 differ [1.0s] out/regress/$1/last-x-$2"
}
{ run a 1 10 20 o '[1]'; run b 1 10 20 o '[1]'; run c 1 10 20 o '[1]'; } >"$d/w1.txt"
{ run a 2 11 25 o '[1]'; run b 2 10 20 o2 '[1]'; run c 2 10 20 o '[2]'; echo "PASS    d   0/1 differ [1.0s cached]"; } >"$d/w2.txt"
echo "ERROR   b   timed out (see out/regress/b/last-x-3.log)" >"$d/w2-retry.txt"
wh store out/h1 w1.txt && wh store out/h2 w2.txt w2-retry.txt
check "hashes: one .sums per entry with a run dir" 0 test "$(ls "$d/out/h2" | tr '\n' ' ')" = "a.sums b.sums c.sums "
check "hashes: coverage.json, report.json and probe.fns.json not hashed" 1 grep -qE 'coverage|report|probe\.fns' "$d/out/h2/c.sums"
# sums stored before probe.fns.json was skipped still list it (b3946d452's): diff ignores it
cp -r "$d/out/h1" "$d/out/h1old" && echo "probe.fns.json 0000" >>"$d/out/h1old/a.sums"
check "hashes: an old stored probe.fns.json line is no change" 0 test "$(wh diff out/h1old out/h1)" = "bytes: 0 of 3 entries changed"
wh diff out/h1 out/h2 >"$d/diff.txt"
check "hashes: only b changed, in ours.jsonl" 0 test "$(cat "$d/diff.txt" | tr '\n' '|')" = "changed b: ours.jsonl|bytes: 1 of 3 entries changed|"
check "hashes: diff exits 1 on a change" 1 wh diff out/h1 out/h2
check "hashes: same dirs exit 0" 0 wh diff out/h1 out/h1
# randlog "at" is no byte: a draw site moving file (engine/mod.rs:128 → engine/init.rs:73) isn't a change; its values are
rl() { mkdir -p "$d/rl/$1" && printf '%s\n' "$2" >"$d/rl/$1/randlog.jsonl" && mkdir -p "$d/out/rl$1" && wh one "out/rl$1/x.sums" "rl/$1"; }
rl 1 '{"at":"crates/rsf-server/src/vehicle/engine/mod.rs:128","depth":0,"s0":[1,2,0,0],"site":"A.B"}'
rl 2 '{"at":"crates/rsf-server/src/vehicle/engine/init.rs:73","depth":0,"s0":[1,2,0,0],"site":"A.B"}'
rl 3 '{"at":"crates/rsf-server/src/vehicle/engine/init.rs:73","depth":0,"s0":[1,3,0,0],"site":"A.B"}'
rl 4 '{"at":"crates/rsf-server/src/vehicle/engine/init.rs:73","depth":0,"s0":[1,2,0,0],"site":"A.C"}'
check "hashes: randlog \"at\" moving file is no change" 0 wh diff out/rl1 out/rl2
check "hashes: a randlog value change is one" 0 test "$(wh diff out/rl2 out/rl3 | head -n 1)" = "changed x: randlog.jsonl@"
check "hashes: a randlog site change is one" 0 test "$(wh diff out/rl2 out/rl4 | head -n 1)" = "changed x: randlog.jsonl@"
# sums stored before randlog.jsonl@ existed: their line-stripped randlog.jsonl is compared, the new @ line not "added"
mkdir -p "$d/out/rl1old" && grep -v '^randlog.jsonl@' "$d/out/rl1/x.sums" >"$d/out/rl1old/x.sums"
check "hashes: old sums without randlog.jsonl@, same randlog: no change" 0 wh diff out/rl1old out/rl1
check "hashes: old sums without randlog.jsonl@, file moved: line-stripped compare" 0 test "$(wh diff out/rl1old out/rl2 | head -n 1)" = "changed x: randlog.jsonl"
run b 4 10 20 o '[1]' >"$d/w2-retry.txt"
wh store out/h3 w2.txt w2-retry.txt
check "hashes: a later log's run dir wins" 0 wh diff out/h1 out/h3
{ cat "$d/w1.txt"; echo "PASS    e   0/1 differ [1.0s] out/regress/e/last-x-9"; } >"$d/w4.txt"
check "hashes: a verdict whose run dir is gone fails store" 1 wh store out/h4 w4.txt
check "hashes: … naming it, the rest still stored" 0 test "$(wh store out/h5 w4.txt)|$(ls "$d/out/h5" | tr '\n' ' ')" = "gone e|a.sums b.sums c.sums "
mkdir -p "$d/out/wave-hashes/$c3"
check "hashes: prev finds the nearest first-parent ancestor" 0 test "$(wh prev "$c6")" = "out/wave-hashes/$c3"
check "hashes: prev without any" 1 wh prev "$c1"

# ab-needed over a stub porttags printing select -v's shape; entries e1 (covers A.Old), can (rng_canary, covers A.Can)
cp "$wt/tools/ab-needed.sh" "$d/tools/"
mkdir -p "$d/data/regress" "$d/out/regress/e1" "$d/out/regress/can"
touch "$d/data/regress/e1.toml" "$d/data/regress/can.toml"
echo '{"hits":["A.Old"]}' >"$d/out/regress/e1/coverage.json"; echo '{"hits":["A.Can"]}' >"$d/out/regress/can/coverage.json"
echo '/// port: A.Uninstr' >"$d/crates/a/src/old.rs"
cb=$(commit ab-base)
cat >"$d/pt" <<'EOF'
#!/usr/bin/env bash
[ "$2" != -v ] || [ "$3" = --targeted ] || { echo "stub: ab-needed must pass --targeted: $*" >&2; exit 9; }
case $STUB in all) echo "porttags select: ALL 2 entries (x changed)" >&2; set -- A.Old ;; *) set -- "$STUB" ;; esac
echo "  why line: x" >&2; echo "  tags: $1" >&2; echo "  can: rng_canary" >&2
case $1 in A.Old) echo "  e1: covers a changed fn" >&2 ;; esac
echo "porttags select: n of 2" >&2
EOF
chmod +x "$d/pt"
ab() { (cd "$d" && STUB=$1 PORTTAGS=$d/pt tools/ab-needed.sh "$cb" HEAD 2>/dev/null | tr '\n' ' '); }
abw() { (cd "$d" && STUB=$1 PORTTAGS=$d/pt tools/ab-needed.sh "$cb" HEAD 2>&1 >/dev/null); }
# ALL: the coverage picks + 10 tripwire, never every entry; with t01..t12 there are 14 entries
touch "$d"/data/regress/t{01,02,03,04,05,06,07,08,09,10,11,12}.toml
check "ab-needed: ALL = its coverage picks, then 10 tripwire (not all 14)" 0 bash -c "a='$(ab all)'; [[ \$a == 'e1 '* ]] && [ \$(wc -w <<<\"\$a\") = 11 ]"
check "ab-needed: ALL names the rule: the wave measures movers (WAVE MOVED)" 0 grep -q 'WAVE MOVED <branch>' <(abw all)
check "ab-needed: uncovered tag present at base = ALL: 10 tripwire, no picks" 0 test "$(ab A.Uninstr | wc -w)" = 10
mkdir -p "$d/out/merge-wave/20990101-000000" && echo '{"entries":2,"hits":["A.Old"]}' >"$d/out/merge-wave/20990101-000000/coverage.json"
git -C "$d" rev-list --max-parents=0 HEAD >"$d/out/merge-wave/20990101-000000/head"
check "ab-needed: uncovered tag instrumented after the last wave's coverage = ALL" 0 grep -q '^ab-needed: ALL: A.Uninstr is in the code' <(abw A.Uninstr)
rm -f "$d"/data/regress/t{01,02,03,04,05,06,07,08,09,10,11,12}.toml
check "ab-needed: covered tag" 0 test "$(ab A.Old)" = "e1 "
check "ab-needed: a canary covering a changed tag" 0 test "$(ab A.Can)" = "can "
check "ab-needed: new uncovered tag skips" 0 test "$(ab A.New)" = "skip: 1 changed tag(s), none in any entry's coverage (unwired or not replayed) "
echo "$cb" >"$d/out/merge-wave/20990101-000000/head"
check "ab-needed: uncovered tag already in the last wave's code = not replayed" 0 test "$(ab A.Uninstr)" = "skip: 1 changed tag(s), none in any entry's coverage (unwired or not replayed) "
rm -rf "${d:?}/out/merge-wave"
check "ab-needed: no tags skips" 0 test "$(ab '')" = "skip: the diff reaches no port fn the replay runs (tests, tooling, other binaries) "
check "ab-needed: skip exits 3" 3 env STUB=A.New PORTTAGS="$d/pt" bash -c "cd '$d' && tools/ab-needed.sh $cb HEAD"
touch "$d"/data/regress/t{1,2,3,4,5}.toml
trip() { (cd "$d" && STUB=A.Old PORTTAGS=$d/pt tools/ab-needed.sh --tripwire 2 "$cb" HEAD 2>/dev/null | tr '\n' ' '); }
t1=$(trip)
check "ab-needed --tripwire: the picks, then 2 others" 0 bash -c "[[ '$t1' == 'e1 '* ]] && [ \$(wc -w <<<'$t1') = 3 ] && [[ '$t1' != *' e1 '*' e1'* ]]"
check "ab-needed --tripwire: same head, same draw" 0 test "$(trip)" = "$t1"
cp "$wt/tools/sample-cap.py" "$d/tools/"
check "ab-needed --cap: a pick that fits is kept, the same tripwire after it" 0 test \
  "$(cd "$d" && STUB=A.Old PORTTAGS=$d/pt tools/ab-needed.sh --tripwire 2 --cap 600 /dev/null "$cb" HEAD 2>/dev/null | tr '\n' ' ')" = "$t1"
check "ab-needed --cap 0: the pick is capped, named" 0 bash -c \
  "cd '$d' && STUB=A.Old PORTTAGS='$d/pt' tools/ab-needed.sh --cap 0 /dev/null $cb HEAD 2>&1 >/dev/null | grep -q '^ab-needed: capped: e1 '"
check "ab-needed --draw: the tripwire's draw over the same entries" 0 test \
  "$(cd "$d" && ls data/regress/*.toml | sed 's#.*/##; s#\.toml$##' | grep -vx e1 | tools/ab-needed.sh --draw 2 HEAD | tr '\n' ' ')" = "${t1#e1 }"
rm -f "$d"/data/regress/t{1,2,3,4,5}.toml

# wave-declared: be declares e1 (AB-Entries), bs is AB-Skip, bl has no AB trailer (declares its accepts only);
# the stub select picks e1 for be, can for bs
for b in be bs bl; do
  g checkout -q -b "$b" "$cb"; echo "$b" >"$d/$b.txt"; g add "$b.txt"
  case $b in be) m=$'be\n\nAB-Entries: 3 selected, 1 changed: e1' ;; bs) m=$'bs\n\nAB-Skip: tooling' ;; *) m=bl ;; esac
  g commit -q -m "$m"
done
g checkout -q master
cp "$wt/tools/wave-declared.sh" "$d/tools/"
printf '#!/bin/sh\ncase $5 in be) echo e1 ;; bs) echo can ;; esac\n' >"$d/pt2"; chmod +x "$d/pt2"
printf 'changed e1: ours.jsonl\nchanged can: ours.jsonl\nbytes: 2 of 3 entries changed\n' >"$d/bytes.txt"
wd() { (cd "$d" && PORTTAGS=$d/pt2 tools/wave-declared.sh bytes.txt "$cb" "$@"); }
check "wave-declared: can moved, only bs's select picks it" 0 test "$(wd - be=be bs=bs | grep '^undeclared')" = "undeclared can bs "
check "wave-declared: undeclared exits 1" 1 wd - be=be bs=bs
check "wave-declared: a branch without an AB trailer declares none: its mover is undeclared" 0 test "$(wd - be=be bl=bl | grep '^undeclared')" = "undeclared can -"
printf 'bs\tnew\tx.bin\n' >"$d/inst.tsv"
check "wave-declared: an installing branch declares all" 0 wd inst.tsv be=be bs=bs
# bo: an Oracle-Proof branch (no agent A/B) declares what its select picks (the stub: can), and the log names it
g checkout -q -b bo "$cb"; echo bo >"$d/bo.txt"; g add bo.txt
g commit -q -m $'bo\n\nOracle-Proof: A.Can: 64 inputs, 0 mismatches (tools/mono-oracle can)'
g checkout -q master
printf '#!/bin/sh\ncase $5 in be) echo e1 ;; bs) echo can ;; bo) echo can ;; esac\n' >"$d/pt2"
check "wave-declared: an Oracle-Proof branch declares its select's picks" 0 wd - be=be bs=bs bo=bo
check "wave-declared: ... and lists what it moved" 0 test "$(wd - be=be bs=bs bo=bo | grep '^oracle-moved')" = "oracle-moved bo can"
# ba: AB-Skip, its select says ALL. A mover goes to the one pin whose select picks it, else to the ALL ones
g checkout -q -b ba "$cb"; echo ba >"$d/ba.txt"; g add ba.txt; g commit -q -m $'ba\n\nAB-Skip: wide'; g checkout -q master
printf '#!/bin/sh\ncase $5 in be) echo e1 ;; bs) echo can ;; ba) echo ALL ;; esac\n' >"$d/pt2"
check "wave-declared: a mover picked by one branch goes to it, not to a select-ALL one" 0 test "$(wd - be=be bs=bs ba=ba | grep '^undeclared')" = "undeclared can bs "
printf '#!/bin/sh\ncase $5 in be) echo e1 ;; ba) echo ALL ;; esac\n' >"$d/pt2"
check "wave-declared: ... and to the select-ALL ones when no branch picks it" 0 test "$(wd - be=be bs=bs ba=ba | grep '^undeclared')" = "undeclared can ALL ba "
# --moved: an undeclared mover lands; its branch gets a report (files, state≠ before→after) and one MOVED line
mkdir -p "$d/mw"
printf '%s\n' 'declared bs 0' 'declared be 1' 'declared ba 0' 'declared bb 0' 'undeclared e1 bs ' 'undeclared e2 bs be ' \
  'undeclared e3 ALL ba bb ' 'undeclared e4 ALL ba bb ' 'undeclared e5 - ' 'undeclared e6 bs ' >"$d/mw/declared.txt"
printf 'changed e1: ours.jsonl sends.jsonl\nchanged e2: ours.end.sav\nbytes: 2 of 9 entries changed\n' >"$d/mw/bytes.txt"
printf 'PASS    e1   0/1 differ, 0 unmapped, 0 kicked, 0 probes≠, 12 state≠, 0 causes [1.0s] out/regress/e1/last-x\n' >"$d/mw/regress.txt"
printf 'PASS    e1   0/1 differ, 0 unmapped, 0 kicked, 0 probes≠, 9 state≠, 0 causes [1.0s] out/regress/e1/last-y\n' >"$d/before.txt"
check "wave-declared --moved: one MOVED line per suspect branch, naming its report; ALL and unpicked movers reach every candidate" 0 \
  test "$(cd "$d" && tools/wave-declared.sh --moved mw before.txt e1 e2 e3 e4 e5 | paste -sd'|')" = \
  "WAVE MOVED ba: 3 entries (mw/moved-ba.txt)|WAVE MOVED bb: 3 entries (mw/moved-bb.txt)|WAVE MOVED be: 2 entries (mw/moved-be.txt)|WAVE MOVED bs: 3 entries (mw/moved-bs.txt)"
check "wave-declared --moved: the report lists entry, files moved, state≠ before→after and why" 0 \
  grep -qxF "e1  files: ours.jsonl sends.jsonl  state≠ 9→12  (its select picks it)" "$d/mw/moved-bs.txt"
check "wave-declared --moved: ... unknowns as ?" 0 grep -qxF "e5  files: ?  state≠ ?→?  (no branch's select picks it)" "$d/mw/moved-be.txt"
check "wave-declared --moved: an unconfirmed entry is in no report" 0 bash -c "! grep -q '^e6 ' '$d'/mw/moved-*.txt"
rm -rf "${d:?}/mw" "$d/before.txt"
# held: a det prefix shrink and a state≠ past its ceiling are regress FAILs (outcome.rs judge tests); the wave's
# failing + blame_regress hold the branch on them
(
  eval "$(awk '/^failing\(\) / { print; next } /^blame_regress\(\) \{/,/^}$/' "$wt/tools/merge-wave.sh")"
  printf '%s\n' 'PASS    e1   0/1 differ [1.0s] out/regress/e1/last-x' 'FAIL    det-x   det prefix 39/100, 5 state≠, 0 causes — prefix 39<40' \
    'FAIL    e2   0/1 differ, 10 state≠, 0 causes — state≠ 10>9' >"$d/held.txt"
  mapfile -t fails < <(failing "$d/held.txt"); merged=(bq) report=r
  blame_regress >"$d/held.out"
)
check "wave: a shrinking det prefix is held (WAVE FAIL)" 0 grep -q '^WAVE FAIL bq regress: det-x' "$d/held.out"
check "wave: a state≠ past its ceiling is held (WAVE FAIL)" 0 grep -q '^WAVE FAIL bq regress: .* e2' "$d/held.out"
rm -f "$d/held.txt" "$d/held.out"
check "merge-wave: det movers skip the --fresh rerun" 0 grep -q 'replay\\.det.*moved+=("\$e"); else rer+=("\$e")' "$wt/tools/merge-wave.sh"
check "merge-wave: an undeclared mover lands as WAVE MOVED, never a WAVE FAIL hold" 0 bash -c "grep -q 'WAVE MOVED' '$wt/tools/merge-wave.sh' && ! grep -q \"WAVE FAIL .* bytes: moved\" '$wt/tools/merge-wave.sh'"
# undeclared(): past WAVE_RERUN_ALL movers only wave-rerun-sample.sh's sample reruns; stub locked/hashes/declared
u=$d/uw
mkdir -p "$u/tools" "$u/data/regress" "$u/out/merge-wave/old/declared-hashes" "$u/out/merge-wave/old/hashes" "$u/out/merge-wave/w1/hashes"
cp "$wt/tools/wave-rerun-sample.sh" "$u/tools/"
printf '#!/bin/sh\nshift 7; echo "$*" >locked.args; for e; do echo "PASS $e"; done\n' >"$u/tools/locked.sh"
printf '#!/bin/sh\n[ "$1" = store ] || exit 0; mkdir -p "$2"; for e in $(cut -d" " -f2 "$3"); do if [ "$e" = "${FLIP:-}" ]; then echo b >"$2/$e.sums"; else echo a >"$2/$e.sums"; fi; done\n' >"$u/tools/wave-hashes.sh"
printf '#!/bin/sh\n[ "$1" = --moved ] || { cat und.txt; exit 1; }; shift 3; echo "$*" >moved.args\n' >"$u/tools/wave-declared.sh"
printf '#!/bin/sh\nrm -rf "$@"\n' >"$u/tools/rm-out.sh"
chmod +x "$u"/tools/*.sh
echo '[replay.det]' >"$u/data/regress/det1.toml"
for i in $(seq -w 1 50); do echo "undeclared n$i -"; echo a >"$u/out/merge-wave/w1/hashes/n$i.sums"; done >"$u/und.txt"
echo 'undeclared det1 -' >>"$u/und.txt"
echo x >"$u/out/merge-wave/old/declared-hashes/n37.sums"; echo y >"$u/out/merge-wave/old/hashes/n37.sums"
uw() { # uw <wave id> [env…]: undeclared() on the toy's 51 movers; prints its stamps
  (cd "$u" && rm -f locked.args moved.args && env "${@:2}" bash -c "$(awk '/^undeclared\(\) \{/,/^}$/' "$wt/tools/merge-wave.sh")
    stamp() { echo \"\$*\"; }; log=out/merge-wave/$1 base=b man=- bin=r jobs=1 prev=p merged=(); declare -A ref_of=(); undeclared")
}
uw w1 >"$u/s1"
check "merge-wave rerun: 50 movers over 40 rerun a sample of 30 (20 flakiest + 10 seeded)" 0 test "$(wc -w <"$u/locked.args")" = 30
check "merge-wave rerun: ... the flakiest by past reruns is in it" 0 grep -qw n37 "$u/locked.args"
check "merge-wave rerun: ... and the stamp names the sample" 0 grep -qF "undeclared: 50 movers, over 40: the rerun samples 30 (tools/wave-rerun-sample.sh), the rest count as repeating: $(cat "$u/locked.args")" "$u/s1"
check "merge-wave rerun: ... the det and unsampled movers are all blamed" 0 test "$(wc -w <"$u/moved.args")" = 51
check "merge-wave rerun: the sample is reproducible from the wave id" 0 test "$(cat "$u/locked.args")" = "$(uw w1 >/dev/null; cat "$u/locked.args")"
check "merge-wave rerun: ... and another wave draws another" 1 test "$(cat "$u/locked.args")" = "$(cp -r "$u/out/merge-wave/w1" "$u/out/merge-wave/w2"; uw w2 >/dev/null; cat "$u/locked.args")"
uw w1 FLIP=n37 >"$u/s2"
check "merge-wave rerun: a sampled entry that doesn't repeat is not blamed" 0 bash -c "grep -qx 'undeclared n37: its rerun didn.t repeat the bytes; not blamed' '$u/s2' && test \"\$(wc -w <'$u/moved.args')\" = 50 && ! grep -qw n37 '$u/moved.args'"
uw w1 WAVE_RERUN_ALL=60 >"$u/s3"
check "merge-wave rerun: at or under WAVE_RERUN_ALL every mover reruns, unstamped" 0 bash -c "test \"\$(wc -w <'$u/locked.args')\" = 50 && ! grep -q 'rerun samples' '$u/s3'"
rm -rf "${u:?}"

# replay-at: a stub locked.sh "builds" for 3 s, stamping start/end; worktrees land beside the toy (../rf-bisect*)
cp "$wt/tools/replay-at.sh" "$wt/tools/steam-lib.sh" "$wt/tools/rm-out.sh" "$d/tools/"
cat >"$d/tools/locked.sh" <<'EOF'
#!/usr/bin/env bash
echo "start $(date +%s.%N) $PWD" >>"$STAMPS"; [ -n "${RA_FAIL:-}" ] && exit 1
sleep "${RA_SLEEP:-3}"; mkdir -p target/sim; echo bin >target/sim/replay; chmod +x target/sim/replay
[ -n "${RA_SO:-}" ] && echo so >target/sim/libsteam_api.so
echo "end $(date +%s.%N)" >>"$STAMPS"
EOF
chmod +x "$d/tools/locked.sh"
echo 'pub fn h() {}' >>"$d/crates/a/src/lib.rs"; r1=$(commit r1)
echo 'pub fn i() {}' >>"$d/crates/a/src/lib.rs"; r2=$(commit r2)
rm -rf "${d:?}/out/bin" "$d/../rf-bisect" "$d/../rf-bisect2"; g worktree prune
export STAMPS=$d/stamps; : >"$STAMPS"
ra() { (cd "$d" && tools/replay-at.sh "$1"); }
ra "$r1" >"$d/ra1" & p1=$!; ra "$r2" >"$d/ra2" & p2=$!; ra "$r1" >"$d/ra3" & p3=$!
wait $p1 $p2 $p3
check "replay-at: two shas build concurrently in two slots" 0 test "$(awk '$1 == "start" { print $3 }' "$STAMPS" | sort -u | wc -l)" = 2
check "replay-at: same sha builds once" 0 test "$(grep -c '^start' "$STAMPS")" = 2
check "replay-at: every caller gets the archive" 0 test "$(cat "$d/ra1" "$d/ra2" "$d/ra3" | sort -u | wc -l)" = 2
check "replay-at: overlap (2nd start before 1st end)" 0 awk '$1 == "start" { s[++n] = $2 } $1 == "end" && !e { e = $2 } END { exit !(s[2] < e) }' "$STAMPS"
: >"$STAMPS"; rm -f "$d/out/bin/$r2/.used"; ra "$r2" >/dev/null
check "replay-at: archived sha builds nothing" 0 test ! -s "$STAMPS"
check "replay-at: handing out an archive stamps its .used (bin-prune's grace)" 0 test -e "$d/out/bin/$r2/.used"
rax() { env "$@" bash -c "$(declare -f ra); d=\$1; ra \$2 >/dev/null" _ "$d" "$r"; }
echo 'pub fn j() {}' >>"$d/crates/a/src/lib.rs"; r=$(commit r3)
check "replay-at: a failed build fails" 1 rax RA_FAIL=1
check "replay-at: ... and leaves no out/bin/<sha> dir" 0 test ! -e "$d/out/bin/$r"
check "replay-at: a binary that doesn't link libsteam archives without the lib" 0 rax RA_SLEEP=0
check "replay-at: ... no lib copied" 0 test -x "$d/out/bin/$r/replay" -a ! -e "$d/out/bin/$r/libsteam_api.so"
fr=$d-readelf; mkdir -p "$fr"; printf '#!/bin/sh\necho " 0x1 (NEEDED) Shared library: [libsteam_api.so]"\n' >"$fr/readelf"; chmod +x "$fr/readelf"
echo 'pub fn k() {}' >>"$d/crates/a/src/lib.rs"; r=$(commit r4)
check "replay-at: links libsteam but the build has none: fails" 1 rax PATH="$fr:$PATH" RA_SLEEP=0
check "replay-at: ... and leaves no out/bin/<sha> dir" 0 test ! -e "$d/out/bin/$r"
check "replay-at: links libsteam: the lib is archived beside it" 0 rax PATH="$fr:$PATH" RA_SLEEP=0 RA_SO=1
check "replay-at: ... lib present" 0 test -e "$d/out/bin/$r/libsteam_api.so"
# bin-prune: past --keep the oldest go, except a recent wave's head, one a live process names, one hardlinked
cp "$wt/tools/bin-prune.sh" "$wt/tools/rm-out.sh" "$d/tools/"
rm -rf "${d:?}/out/bin" "$d/out/merge-wave"
for i in $(seq 10 29); do mkdir -p "$d/out/bin/c$i"; echo x >"$d/out/bin/c$i/replay"; echo "{\"archived\":$i}" >"$d/out/bin/c$i/build.json"; done
mkdir -p "$d/out/merge-wave/20261203-000000" "$d/out/merge-wave/20261202-000000"
echo c11 >"$d/out/merge-wave/20261203-000000/head"; echo c10 >"$d/out/merge-wave/20261202-000000/head"
ln "$d/out/bin/c13/replay" "$d/pin13"
bash -c 'sleep 60; :' _ "out/bin/c12/replay" & sp=$!
(cd "$d" && tools/bin-prune.sh --keep 15 --waves 1) >"$d/bp.txt" 2>&1
kill "$sp" 2>/dev/null
check "bin-prune: oldest unreferenced go, newest --keep stay" 0 test "$(ls "$d/out/bin" | tr '\n' ' ')" = "c11 c12 c13 c15 c16 c17 c18 c19 c20 c21 c22 c23 c24 c25 c26 c27 c28 c29 "
check "bin-prune: kept a wave head, a process's argv, a hardlink; past --waves not" 0 test \
  "$(grep -c '^kept c11: a head\|^kept c12: named\|^kept c13: hardlinked' "$d/bp.txt")$(grep -c '^prune c1[04]$' "$d/bp.txt")" = 32
check "bin-prune: deletes logged by rm-out.sh" 0 grep -q "out/bin/c14 " "$d/out/.deletes.log"
# grace: past --keep, one replay-at just handed out (.used) or one just archived stays; an old one goes
echo "{\"archived\":$(date +%s)}" >"$d/out/bin/c15/build.json"
touch "$d/out/bin/c16/.used"; touch -d '3 hours ago' "$d/out/bin/c17/.used"
# botfarm archive's fractional seconds (a wave pruned 2914c2548 on one, 2026-12-03)
echo "{\"archived\":$(date +%s).590311}" >"$d/out/bin/c18/build.json"
(cd "$d" && tools/bin-prune.sh --keep 0 --waves 0 --dry) >"$d/bp.txt" 2>&1
check "bin-prune: archived or handed out within --grace: kept" 0 test "$(grep -c '^kept c1[568]: archived or handed out' "$d/bp.txt")" = 3
check "bin-prune: handed out 3 h ago: pruned" 0 grep -qx 'prune c17' "$d/bp.txt"
check "bin-prune: a fractional stamp parses (no arithmetic error)" 1 grep -q 'arithmetic\|syntax error' "$d/bp.txt"
echo '{"archived":"soon"}' >"$d/out/bin/c19/build.json"
(cd "$d" && tools/bin-prune.sh --keep 0 --waves 0 --dry) >"$d/bp.txt" 2>&1
check "bin-prune: an unparsable stamp keeps the archive" 0 grep -q '^kept c19: ' "$d/bp.txt"
echo '{"archived":19}' >"$d/out/bin/c19/build.json"
# bin-archive: its exit says whether out/bin/<commit> exists; a failing prune is not swallowed (merge-wave stops on it)
cp "$wt/tools/bin-archive.sh" "$d/tools/"
printf '#!/bin/sh\necho "{\\"commit\\":\\"c99\\",\\"dirty\\":$DIRTY}"\n' >"$d/rep" && chmod +x "$d/rep"
ba() { (cd "$d" && DIRTY=${1:-false} tools/bin-archive.sh rep); }
check "bin-archive: a dirty build is not archived (2)" 2 ba true
check "bin-archive: a clean build is archived (0)" 0 ba
check "bin-archive: ... as out/bin/<commit>/replay" 0 test -x "$d/out/bin/c99/replay"
printf '#!/bin/sh\necho rebuilt\n' >"$d/out/bin/c99/replay"
check "bin-archive: a different replay-at rebuild of the commit is replaced" 0 bash -c "$(declare -f ba); d=$d; ba && cmp -s '$d/rep' '$d/out/bin/c99/replay'"
mv "$d/tools/bin-prune.sh" "$d/bin-prune.sh" && printf '#!/bin/sh\nexit 1\n' >"$d/tools/bin-prune.sh" && chmod +x "$d/tools/bin-prune.sh"
check "bin-archive: a failing prune exits 3" 3 ba
mv "$d/bin-prune.sh" "$d/tools/bin-prune.sh"
# a wave's ratchet commit (data/regress only) on top of the built merge: out/bin/<ratchet> links to the merge's archive,
# bin-prune keeps that archive as the wave's head and drops the link once the archive is gone
rm -rf "${d:?}/out/bin" "$d/out/merge-wave"
printf '#!/bin/sh\necho "{\\"commit\\":\\"$COMMIT\\",\\"dirty\\":false}"\n' >"$d/rep" && chmod +x "$d/rep"
echo m >"$d/crates/a/src/built.rs"; bm=$(commit built-merge)
mkdir -p "$d/data/regress" && echo 'max_x = 1' >"$d/data/regress/rt.toml"; bh=$(commit ratchet)
(cd "$d" && COMMIT=$bm tools/bin-archive.sh rep) >/dev/null 2>&1
check "bin-archive: a ratchet HEAD links to the merge's archive" 0 test "$(readlink "$d/out/bin/$bh")" = "$bm"
check "bin-archive: ... and out/bin/<ratchet>/replay is the archive" 0 cmp -s "$d/out/bin/$bh/replay" "$d/out/bin/$bm/replay"
check "replay-at: the ratchet sha resolves through the link" 0 test "$(ra "$bh")" = "out/bin/$bh/replay"
mkdir -p "$d/out/merge-wave/20261208-000000" && echo "$bh" >"$d/out/merge-wave/20261208-000000/head"
echo '{"archived":1}' >"$d/out/bin/$bm/build.json"; rm -f "$d/out/bin/$bm/.used"
(cd "$d" && tools/bin-prune.sh --keep 0 --waves 1 --dry) >"$d/bp.txt" 2>&1
check "bin-prune: a ratchet head's linked archive is kept as a wave head" 0 grep -q "^kept $bm: a head" "$d/bp.txt"
check "bin-prune: the link itself is not an archive entry" 1 grep -q "$bh" "$d/bp.txt"
rm -rf "${d:?}/out/bin/$bm"
(cd "$d" && tools/bin-prune.sh --keep 0 --waves 1) >"$d/bp.txt" 2>&1
check "bin-prune: a dangling head link is removed" 0 test ! -L "$d/out/bin/$bh"
echo n >>"$d/crates/a/src/built.rs"; bc=$(commit code-on-top)
(cd "$d" && COMMIT=$bh tools/bin-archive.sh rep) >/dev/null 2>&1
check "bin-archive: no link when HEAD's binary inputs differ" 0 test ! -e "$d/out/bin/$bc"
# bin-archive-physx: replay-at's physx build (stubbed) at replay's own commit lands as the sibling out/bin/<sha>/replay-physx
cp "$wt/tools/bin-archive-physx.sh" "$d/tools/" && mv "$d/tools/replay-at.sh" "$d/replay-at.sh"
stub() { printf '#!/bin/sh\necho "{\\"commit\\":\\"%s\\",\\"dirty\\":false}"\n' "$2" >"$1" && chmod +x "$1"; }
printf '#!/bin/sh\n[ "$REPLAY_AT_FEATURES" = rsf-server/physx ] && [ -z "$PXFAIL" ] || exit 1\nk=out/bin/$1+rsf-server_physx; mkdir -p $k && printf "#!/bin/sh\\necho {\\\\\\"commit\\\\\\":\\\\\\"$1\\\\\\"}\\n" >$k/replay && chmod +x $k/replay && echo $k/replay\n' >"$d/tools/replay-at.sh" && chmod +x "$d/tools/replay-at.sh"
bp() { (cd "$d" && PXFAIL=${2:-} tools/bin-archive-physx.sh "$1") >/dev/null 2>&1; }
pxc() { "$d/out/bin/$bh/replay-physx" --build-info | jq -r .commit; }
check "bin-archive-physx: no out/bin/<sha> yet fails" 1 bp nosuch
rm -rf "${d:?}/out/bin/$bh" && mkdir -p "$d/out/bin/$bh" && stub "$d/out/bin/$bh/replay" merged
check "bin-archive-physx: archives (0)" 0 bp "$bh"
check "bin-archive-physx: ... built at replay's commit, not <sha>'s (a wave's ratchet head)" 0 test "$(pxc)" = merged
check "bin-archive-physx: a child already at replay's commit is kept, no build" 0 bp "$bh" 1
stub "$d/out/bin/$bh/replay-physx" "$bh"
check "bin-archive-physx: a child at another commit is rebuilt" 0 bp "$bh"
check "bin-archive-physx: ... at replay's commit" 0 test "$(pxc)" = merged
rm "$d/out/bin/$bh/replay-physx"
check "bin-archive-physx: a failed physx build fails" 1 bp "$bh" 1
check "bin-archive-physx: ... and leaves no sibling" 0 test ! -e "$d/out/bin/$bh/replay-physx"
mv "$d/replay-at.sh" "$d/tools/replay-at.sh"
# traced-at: the newest master's vectors-traced whose file equals HEAD's (HEAD = code-on-top, built.rs changed)
cp "$wt/tools/traced-at.sh" "$wt/tools/step-filter.py" "$d/tools/"
g update-ref refs/remotes/origin/master "$bh"
for m in "$bm" "$bh"; do rm -rf "${d:?}/out/bin/$m"; mkdir -p "$d/out/bin/$m" && printf '#!/bin/sh\n' >"$d/out/bin/$m/vectors-traced" && chmod +x "$d/out/bin/$m/vectors-traced"; done
u=$(comm -23 <(g ls-files | sort) <(g diff --name-only "$bm" HEAD | sort) | head -n 1)
check "traced-at: an unchanged file takes the newest master's archive" 0 test "$(cd "$d" && tools/traced-at.sh "$u")" = "$d/out/bin/$bh/vectors-traced"
check "traced-at: a file HEAD changed has none (stepdiff builds)" 1 bash -c "cd '$d' && tools/traced-at.sh crates/a/src/built.rs"
rm -rf "${d:?}/out/bin/$bh"
check "traced-at: a master without one is skipped" 0 test "$(cd "$d" && tools/traced-at.sh "$u")" = "$d/out/bin/$bm/vectors-traced"
g update-ref -d refs/remotes/origin/master
# step-filter: a '*' build's callee steps dropped, the fn's own (its body's lines in its file) kept
printf '%s\n' '/// port: T.F' '#[hit]' 'fn f(x: f32) -> f32 {' '    let a = g(x); // }' '    let s = "}";' '    a' '}' 'fn g(x: f32) -> f32 {' '    let b = x;' '    b' '}' >"$d/sf.rs"
echo '{"f":"T.F","src":"s","outcome":"Ok","steps":[{"file":"sf.rs","line":9,"name":"b","hex":"00"},{"file":"sf.rs","line":4,"name":"a","hex":"00"},{"file":"o.rs","line":5,"name":"q","hex":"00"},{"file":"sf.rs","line":6,"name":"ret","hex":"00"}]}' >"$d/sf.jsonl"
(cd "$d" && python3 -I tools/step-filter.py sf.jsonl sf.rs T.F)
check "step-filter: keeps the fn's own steps, in order" 0 test "$(jq -r '[.steps[] | "\(.line)\(.name)"] | join(" ")' "$d/sf.jsonl")" = "4a 6ret"
check "step-filter: a fn with no port line exits 1" 1 bash -c "cd '$d' && python3 -I tools/step-filter.py sf.jsonl sf.rs T.G 2>/dev/null"
rm -f "$d/sf.rs" "$d/sf.jsonl"; rm -rf "${d:?}/out/bin"
g rm -q data/regress/rt.toml crates/a/src/built.rs && commit bin-cleanup >/dev/null
rm -rf "${d:?}/out/bin" "$d/out/merge-wave" "$d/pin13" "$d/rep"

# ab-bytes run-dir policy: stub replays; entry s same, x DIFF (B's ours differs), e ERROR on B
cp "$wt/tools/ab-bytes.sh" "$wt/tools/rm-out.sh" "$wt/tools/slice-gb.sh" "$d/tools/"
cat >"$d/rep" <<'EOF'
#!/usr/bin/env bash
case "$1 $2" in
  "regress run") shift 2; while [ "${1#-}" != "$1" ]; do case $1 in -j|--keep) shift 2 ;; *) shift ;; esac; done
    for e in "$@"; do
      r=out/regress/$e/last-t-$$; mkdir -p "$r"; echo log >"$r.log"
      if [ -n "${REP_TOML:-}" ] && [ ! -f "data/regress/$e.toml" ]; then echo "ERROR   $e   no toml (see $r.log)"; rm -rf "$r"; continue; fi
      if [ "$SIDE$e" = be ]; then echo "ERROR   $e   panicked (see $r.log)"; rm -rf "$r"; continue; fi
      v=o; [ "$SIDE$e" = bx ] && v=o2; echo "$v" >"$r/ours.jsonl"
      case $SIDE$e in al | am) echo '{"site":"f.rs:1"}' ;; bl) echo '{"site":"f.rs:2"}' ;; bm) echo '{"site":"f.rs:9"}' ;; *) false ;; esac >"$r/det-spawns.jsonl" || rm "$r/det-spawns.jsonl"
      [ "$e" = c ] && echo "{\"hits\":[\"A\"$([ "$SIDE" = b ] && echo ',"B"')]}" >"$r/coverage.json"
      l=PASS; [ "$SIDE$e" = bf ] && l=FAIL; echo "$l    $e   0/1 differ [1.0s] $r"
    done; echo "regress: done" ;;
  "statediff --ab") echo "  statediff: stub" ;;
  --build-info*) echo "{\"commit\":\"c0$SIDE\",\"dirty\":false,\"lto\":\"${REP_LTO:-thin}\"}" ;;
  "regress key") shift 2; for e in "$@"; do echo "$e k$SIDE$e${RSF_LTO:-}"; done ;;
esac
EOF
printf '#!/usr/bin/env bash\nSIDE=a exec %q "$@"\n' "$d/rep" >"$d/repA"; printf '#!/usr/bin/env bash\nSIDE=b exec %q "$@"\n' "$d/rep" >"$d/repB"
chmod +x "$d/rep" "$d/repA" "$d/repB"
abr() { (cd "$d" && AB_HELD=1 AB_CACHE=0 tools/ab-bytes.sh "$@" >/dev/null 2>&1); }
abr --out "$d/ab1" "$d/repA" "$d/repB" s x e
k=$d/ab1
check "ab-bytes: summary verdicts" 0 test "$(sort "$k/summary.txt" | tr '\n' ' ')" = "DIFF x ERROR e same s "
check "ab-bytes: DIFF/ERROR kept, same not" 0 test -d "$k/a/x" -a -d "$k/b/x" -a -d "$k/a/e" -a -f "$k/b/e.log" -a ! -e "$k/a/s" -a -f "$k/x.diff" -a -f "$k/e.diff" -a ! -e "$k/s.diff"
check "ab-bytes: report.txt holds the output" 0 grep -q '^ab-bytes: 1 DIFF, 1 ERROR of 3' "$k/report.txt"
check "ab-bytes: same entry's run dirs deleted" 0 test -z "$(ls -d "$d"/out/regress/s/last-* 2>/dev/null)"
check "ab-bytes: exit 1 on DIFF" 1 abr --out "$d/ab2" "$d/repA" "$d/repB" x
# det-spawns sites through a stub `porttags fn-at` (lines 1 and 2 in fn g, 9 in fn h); coverage.json is no DIFF
printf '#!/bin/sh\n[ "$1" = fn-at ] || exit 2\nwhile read -r s; do case $s in *:9) echo "$s f.rs::h" ;; *) echo "$s f.rs::g" ;; esac; done\n' >"$d/pt"
chmod +x "$d/pt"
PORTTAGS=$d/pt abr --out "$d/ab8" "$d/repA" "$d/repB" l m c
check "ab-bytes: a det-spawns line shift in the same fn is same" 0 grep -qx 'same l' "$d/ab8/summary.txt"
check "ab-bytes: a det-spawns site moving to another fn is DIFF" 0 grep -qx 'DIFF m' "$d/ab8/summary.txt"
check "ab-bytes: a coverage-only change is same, with its delta" 0 test "$(grep -x 'same c' "$d/ab8/summary.txt")$(grep -c '^  coverage +1 -0 fns' "$d/ab8/report.txt")" = "same c1"
PORTTAGS=/nonexistent abr --out "$d/ab9" "$d/repA" "$d/repB" l
check "ab-bytes: no porttags: a det-spawns line shift stays DIFF" 0 grep -qx 'DIFF l' "$d/ab9/summary.txt"
abr --keep-runs --out "$d/ab3" "$d/repA" "$d/repB" s
check "ab-bytes: --keep-runs keeps a same entry" 0 test -d "$d/ab3/a/s" -a -d "$d/ab3/b/s"
# ab-bytes --seed: a wave's regress log seeds repA's cached A outputs (the stub keys k<side><entry>)
(cd "$d" && "$d/repA" regress run s x >"$d/seed.log" && tools/ab-bytes.sh --seed "$d/repA" "$d/seed.log" >"$d/seed.out" 2>&1)
check "ab-bytes --seed: both run dirs stored" 0 grep -q '^ab-bytes --seed: 2 of 2 ' "$d/seed.out"
check "ab-bytes --seed: no gate lock taken" 0 test ! -e "$d/out/regress/.gate.lock"
(cd "$d" && AB_HELD=1 tools/ab-bytes.sh --out "$d/ab4" "$d/repA" "$d/repB" s >/dev/null 2>&1)
check "ab-bytes: a seeded A is not replayed" 0 test "$(cat "$d/ab4/summary.txt")" = "cached s"
# the cache hit uses the judge's equivalences: a det-spawns line shift in the same fn and a coverage-only change hit
(cd "$d" && "$d/repA" regress run l m c >"$d/seed2.log" && PORTTAGS=$d/pt tools/ab-bytes.sh --seed "$d/repA" "$d/seed2.log" >/dev/null 2>&1)
(cd "$d" && PORTTAGS=$d/pt AB_HELD=1 tools/ab-bytes.sh --out "$d/ab10" "$d/repA" "$d/repB" l m c >/dev/null 2>&1)
check "ab-bytes: seeded A hits through a det-spawns line shift and a coverage change, not a fn move" 0 \
  test "$(sort "$d/ab10/summary.txt" | tr '\n' ' ')" = "DIFF m cached c cached l "
# --base: A = the merge base's wave archive (repA, seeded above); only a seeded wave tip with every entry hitting serves
mb=$(g rev-parse HEAD) && g update-ref refs/remotes/origin/master "$mb" && mkdir -p "$d/out/bin/$mb" && cp "$d/repA" "$d/out/bin/$mb/replay"
abase() { (cd "$d" && AB_HELD=1 tools/ab-bytes.sh --base "$@" 2>&1); }
check "ab-bytes --base: a merge base that is no wave tip is refused" 0 bash -c "$(declare -f abase); d='$d'; abase --out '$d/ab11' '$d/repB' s | grep -q 'not a seeded wave tip'"
mkdir -p "$d/out/merge-wave/t1" && echo "$mb" >"$d/out/merge-wave/t1/head"
check "ab-bytes --base: ... nor an unseeded one" 2 bash -c "$(declare -f abase); d='$d'; abase --out '$d/ab11' '$d/repB' s >/dev/null"
echo 'ab-bytes --seed: 5 of 5 run dirs stored' >"$d/out/merge-wave/t1/ab-seed.txt"
abase --out "$d/ab12" "$d/repB" s >/dev/null
check "ab-bytes --base: a seeded wave tip is A, from its cache (no A replay)" 0 test "$(cat "$d/ab12/summary.txt" 2>/dev/null)" = "cached s"
check "ab-bytes --base: an entry its wave didn't seed is refused" 0 bash -c "$(declare -f abase); d='$d'; abase --out '$d/ab13' '$d/repB' s e | grep -q '1 of 2 entries miss wave t1'"
check "ab-bytes --base: ... naming the cause" 0 bash -c "$(declare -f abase); d='$d'; abase --out '$d/ab13' '$d/repB' s e | grep -q \"seed (e.g. e): no bake or branch input changed\""
mkdir -p "$d/out/truth" && touch "$d/out/truth/new.bin"
check "ab-bytes --base: ... a bake newer than the seed named" 0 bash -c "$(declare -f abase); d='$d'; abase --out '$d/ab13' '$d/repB' s e | grep -q 'bakes changed after the seed (e.g. out/truth/new.bin)'"
rm -rf "${d:?}/out/truth"
touch "$d/data/regress/f.toml"
abase --out "$d/ab14" "$d/repB" s f >"$d/ab14.out"
check "ab-bytes --base: an entry the branch re-pins replays A, named" 0 bash -c "grep -qx 'ab-bytes --base: A = wave t1.s ${mb:0:9}, replayed for 1 entries this branch re-pins: f' '$d/ab14.out' && grep -qx 'cached s' '$d/ab14/summary.txt' && ! grep -qx 'cached f' '$d/ab14/summary.txt'"
rm -f "$d/data/regress/f.toml" && mkdir -p "$d/data/det" && echo 1 >"$d/data/det/q.convars"
check "ab-bytes --base: a branch data/ change replays A for all, naming the file" 0 bash -c "$(declare -f abase); d='$d'; abase --out '$d/ab15' '$d/repB' s e | grep -q \"replayed for 1 of 2: this branch changes data/det/q.convars (every key hashes data/)\""
echo 'data/det/' >"$d/data/replay-unread.txt"
check "ab-bytes --base: ... unless replay-unread.txt lists it" 0 bash -c "$(declare -f abase); d='$d'; abase --out '$d/ab16' '$d/repB' s e | grep -q 'this branch changes data/replay-unread.txt (every'"
rm -rf "${d:?}/data/det" "$d/data/replay-unread.txt"
# a non-wave commit on master since t1: t1 serves when nothing a replay reads changed between
# on a side branch, committing only its own paths: the index holds other cases' staged files
g checkout -q -b nonwave && echo n >"$d/NOTES.md" && g add NOTES.md && g commit -q -m notes -- NOTES.md && g update-ref refs/remotes/origin/master HEAD
abase --out "$d/ab17" "$d/repB" s >"$d/ab17.out"
check "ab-bytes --base: a merge base past the last wave tip takes that tip when only docs moved between" 0 \
  bash -c "grep -q 'is no wave tip; A = ${mb:0:9}, the newest seeded wave tip below it' '$d/ab17.out' && grep -qx 'cached s' '$d/ab17/summary.txt'"
mkdir -p "$d/data/x" && echo y >"$d/data/x/y.txt" && g add data/x/y.txt && g commit -q -m datax -- data/x/y.txt && g update-ref refs/remotes/origin/master HEAD
check "ab-bytes --base: ... refused naming the paths when crates/, tools/replay or data/ moved between" 0 \
  bash -c "$(declare -f abase); d='$d'; abase --out '$d/ab18' '$d/repB' s | grep -q 'differs from the newest below it, ${mb:0:9} (wave t1), in: data/x/y.txt'"
g checkout -q - && g branch -q -D nonwave && rm -f "$d/ab17.out"
rm -rf "${d:?}/out/merge-wave" "$d/out/bin/$mb" && g update-ref -d refs/remotes/origin/master
abno() { (cd "$d" && AB_FULL_OK= FULL_AGAIN=${FA:-} tools/ab-bytes.sh "$d/repA" "$d/repB" $(ls data/regress | sed 's/\.toml$//') 2>&1 >/dev/null); echo "rc=$?"; }
check "ab-bytes: an agent full A/B is refused (2), naming the targeted set" 0 bash -c "o=\$($(declare -f abno); d='$d'; abno); grep -q 'no agent full A/Bs' <<<\"\$o\" && grep -qx rc=2 <<<\"\$o\""
check "ab-bytes: ... FULL_AGAIN=1 doesn't pass it (fix-car-sim's second, physx full, 2026-12-09)" 0 bash -c "o=\$($(declare -f abno); d='$d'; FA=1 abno); grep -q 'no agent full A/Bs' <<<\"\$o\" && grep -qx rc=2 <<<\"\$o\""
check "ab-bytes: ... nor a direct AB_HELD=1 call" 2 bash -c "cd '$d' && AB_HELD=1 AB_FULL_OK= tools/ab-bytes.sh '$d/repA' '$d/repB' \$(ls data/regress | sed 's/\.toml\$//') >/dev/null 2>&1"
check "remote-gate: forwards AB_FULL_OK to the host's ab-bytes" 0 test "$(grep -c 'AB_FULL_OK=\${AB_FULL_OK:-}' "$wt/tools/remote-gate.sh")" = 2
printf '#!/usr/bin/env bash\nREP_LTO=off SIDE=b exec %q "$@"\n' "$d/rep" >"$d/repBoff" && chmod +x "$d/repBoff"
check "ab-bytes: a 13+-entry A/B takes the agent's own lto=off B (no thin B build)" 1 \
  bash -c "cd '$d' && tools/ab-bytes.sh '$d/repA' '$d/repBoff' e{1..13} 2>&1 | grep -q 'lto=off'"
printf '#!/usr/bin/env bash\nREP_LTO=off SIDE=a exec %q "$@"\n' "$d/rep" >"$d/repAoff" && chmod +x "$d/repAoff"
check "ab-bytes: a full A/B with an lto=off A is refused (it never hits the wave's seed)" 2 \
  bash -c "cd '$d' && tools/ab-bytes.sh '$d/repAoff' '$d/repB' e{1..13} 2>/dev/null"
mkdir -p "$d/out/bin/c0a" && printf '#!/bin/sh\n' >"$d/out/bin/c0a/replay" && chmod +x "$d/out/bin/c0a/replay"
abfull() { (cd "$d" && tools/ab-bytes.sh "$d/repA" "$d/repB" e{1..13} 2>&1 >/dev/null | grep -c 'is not the archive of its commit'); }
check "ab-bytes: a full A/B whose A differs from its commit's archive is refused" 0 test "$(abfull)" = 1
cp "$d/repA" "$d/out/bin/c0a/replay"
check "ab-bytes: … and A = the archive passes that check" 0 test "$(abfull)" = 0
rm -rf "${d:?}/out/bin"
(cd "$d" && AB_HELD=1 tools/ab-bytes.sh --out "$d/ab5" "$d/repA" "$d/repA" x >/dev/null 2>&1)
check "ab-bytes: a control on a seeded A replays once and passes" 0 test "$(cat "$d/ab5/summary.txt")" = "cached x" -a -f "$d/out/ab-cache/x/kax.ctl"
# a wave seeds under RSF_LTO=thin (merge-wave.sh's build env); an agent's A/B without it still hits
(cd "$d" && "$d/repA" regress run y >"$d/seed2.log" && RSF_LTO=thin tools/ab-bytes.sh --seed "$d/repA" "$d/seed2.log" >/dev/null 2>&1)
(cd "$d" && AB_HELD=1 tools/ab-bytes.sh --out "$d/ab11" "$d/repA" "$d/repB" y >/dev/null 2>&1)
check "ab-bytes: a seed taken under RSF_LTO hits an A/B without it" 0 test "$(cat "$d/ab11/summary.txt")" = "cached y"
# coverage selection (ab-covsel.sh): the hit list is cached by content; a queue-time pick whose A key still matches
# replays neither side, a stale one replays
check "ab-bytes: a stored A keeps its coverage" 0 test -s "$d/out/ab-cache/c/$(awk '$1 == "coverage.json" { print $2 }' "$d/out/ab-cache/c/kac.sums").cov.gz"
cp "$wt/tools/ab-covsel.sh" "$d/tools/"
printf 's kas\nx kold\n' >"$d/covsel.txt"
(cd "$d" && AB_HELD=1 AB_COVSEL_FILE=$d/covsel.txt tools/ab-bytes.sh --out "$d/ab12" "$d/repA" "$d/repB" s x >/dev/null 2>&1)
check "ab-covsel: a matching pick is unreached, a stale one replays" 0 test "$(sort "$d/ab12/summary.txt" | tr '\n' ' ')" = "DIFF x unreached s "
check "ab-covsel: the trailer still counts every entry" 0 grep -q 'AB-Entries: 2 selected' "$d/ab12/report.txt"
check "tools: ab-split-test.sh parses" 0 bash -n "$wt/tools/ab-split-test.sh"
. "$wt/tools/ab-split-test.sh"
check "tools: ab-amiss-test.sh parses" 0 bash -n "$wt/tools/ab-amiss-test.sh"
. "$wt/tools/ab-amiss-test.sh"
check "tools: ab-sumdiff-test.sh parses" 0 bash -n "$wt/tools/ab-sumdiff-test.sh"
. "$wt/tools/ab-sumdiff-test.sh"
check "tools: ab-timeout-test.sh parses" 0 bash -n "$wt/tools/ab-timeout-test.sh"
. "$wt/tools/ab-timeout-test.sh"
check "tools: wave-daemon-test.sh parses" 0 bash -n "$wt/tools/wave-daemon-test.sh"
. "$wt/tools/wave-daemon-test.sh"
check "ab-covsel: binaries not from an ancestor pair select nothing" 0 bash -c "cd '$d' && tools/ab-covsel.sh '$d/cs.txt' '$d/repA' '$d/repB' s x 2>/dev/null && test ! -s '$d/cs.txt'"
# remote slot: a 74 (never started there) keeps the queue-time pins for locked.sh's local rerun; a run there drops them
# (the stub fetches a summary line unless RG_EMPTY: rf-wallrt's remote runs came back rc 1 with none)
printf '#!/bin/sh\n[ -n "$RG_EMPTY" ] || echo "same x" >"$AB_OUT/summary.txt"\nexit $RG_RC\n' >"$d/tools/remote-gate.sh" && chmod +x "$d/tools/remote-gate.sh"
abremote() { rm -rf "$d/abrg" && mkdir -p "$d/abrg/bin" && cp "$d/repA" "$d/abrg/bin/a" && cp "$d/repB" "$d/abrg/bin/b" &&
  (cd "$d" && RG_RC=$1 AB_HELD=1 AB_REMOTE=1 AB_FULL_REC=out/ab-full/rg@$1 tools/ab-bytes.sh --out "$d/abrg" "$d/abrg/bin/a" "$d/abrg/bin/b" x >"$d/abrg.out" 2>&1); }
check "ab-bytes remote: 74 passes through" 74 abremote 74
check "ab-bytes remote: ... and keeps <out>/bin for the local rerun" 0 test -x "$d/abrg/bin/a" -a -x "$d/abrg/bin/b"
check "ab-bytes remote: a finished remote run drops the pins" 0 bash -c "$(declare -f abremote); d='$d'; abremote 0 && test ! -e '$d/abrg/bin'"
check "ab-bytes remote: rc 1 with no results (rf-wallrt) fails, rc 2" 2 env RG_EMPTY=1 bash -c "$(declare -f abremote); d='$d'; abremote 1"
check "ab-bytes remote: ... with no trailer" 1 grep -q 'AB-Entries' "$d/abrg.out" "$d/abrg/report.txt"
check "ab-bytes remote: ... and no full A/B record" 0 test ! -e "$d/out/ab-full/rg@1"
# a side whose regress prints nothing for its entries: no verdict, no trailer, no record
printf '#!/usr/bin/env bash\ncase "$1 $2" in "regress run") echo "regress: nothing ran" ;; *) SIDE=b exec %q "$@" ;; esac\n' "$d/rep" >"$d/repBempty"
chmod +x "$d/repBempty"
abempty() { (cd "$d" && AB_HELD=1 AB_CACHE=0 AB_FULL_REC=out/ab-full/empty@1 tools/ab-bytes.sh --out "$d/abempty" "$d/repA" "$d/repBempty" s x >/dev/null 2>&1); }
check "ab-bytes: an empty regress output fails, rc 2" 2 abempty
check "ab-bytes: ... with no trailer" 1 grep -q 'AB-Entries' "$d/abempty/report.txt"
check "ab-bytes: ... and no full A/B record" 0 test ! -e "$d/out/ab-full/empty@1"
rm -f "$d/tools/remote-gate.sh"
# remote-gate's sync (stub ssh/rsync on PATH): a vanished file (rsync 24) is not a failed sync; ab-cache dot-temps excluded
rg=$d-rgate; mkdir -p "$rg"
printf '#!/bin/sh\ncase "$*" in *remote-gate-host.sh*start*) echo nostart; exit 1 ;; esac\nexit 0\n' >"$rg/ssh"
printf '#!/bin/sh\necho "$*" >>"%s/rsync.args"\nexit ${RSYNC_RC:-0}\n' "$rg" >"$rg/rsync"
chmod +x "$rg/ssh" "$rg/rsync"; cp "$wt/tools/remote-gate.sh" "$d/tools/"; mkdir -p "$d/out/ab-cache/x"
rgs() { : >"$rg/rsync.args"; (cd "$d" && PATH=$rg:$PATH RSYNC_RC=$1 AB_CACHE=0 AB_OUT=$d/abrg2 tools/remote-gate.sh "$d/repA" "$d/repB" x >/dev/null 2>&1); tail -n 1 "$d/out/.locks.log"; }
check "remote-gate: rsync 24 (a file vanished) gets past the sync" 0 bash -c "$(declare -f rgs); rg='$rg' d='$d'; rgs 24 | grep -q 'rgate-down .* start: nostart'"
check "remote-gate: another rsync failure is a failed sync" 0 bash -c "$(declare -f rgs); rg='$rg' d='$d'; rgs 23 | grep -q 'rgate-down .* sync failed'"
rgs 0 >/dev/null
check "remote-gate: the ab-cache sync excludes dot-temps" 0 grep -qF -- '--exclude=.* --stats x ' "$rg/rsync.args"
check "remote-gate: no det child beside a binary, none uploaded" 0 bash -c "! grep -q 'replay-physx' '$rg/rsync.args'"
cp "$d/repB" "$d/repB-physx"; rgs 0 >/dev/null
check "remote-gate: a det child beside a binary goes up beside its replay" 0 grep -qE -- "$d/repB-physx buildbox:rsf-gate/bin/[0-9a-f]+/replay-physx\$" "$rg/rsync.args"
rm -f "$d/tools/remote-gate.sh" "$d/repB-physx"
(cd "$d" && AB_HELD=1 tools/ab-bytes.sh --out "$d/ab6" "$d/repA" "$d/repB" x >/dev/null 2>&1)
check "ab-bytes: B differing from a seeded A is DIFF from the sums, A not replayed (REGRESS.md, 2026-12-09)" 0 test "$(cat "$d/ab6/summary.txt")" = "DIFF x" -a ! -e "$d/ab6/a/x" -a -d "$d/ab6/b/x"
# queue-time pins: a stub gate deletes A (out/bin's pruner) before running the queued compare
mv "$d/tools/locked.sh" "$d/locked.sh.ra"
printf '#!/bin/sh\nshift\nrm -f $GONE\nexec "$@"\n' >"$d/tools/locked.sh"; chmod +x "$d/tools/locked.sh"
cp "$d/repA" "$d/qA"; cp "$d/repB" "$d/qB"; touch "$d/data/regress/x.toml"
# the stub gate also retires x (a master merge while queued); the stub replay errors on an entry without a toml
(cd "$d" && GONE="$d/qA $d/data/regress/x.toml" REP_TOML=1 AB_CACHE=0 tools/ab-bytes.sh --out "$d/ab10" "$d/qA" "$d/qB" x >/dev/null 2>&1)
check "ab-bytes: an A deleted and an entry retired while queued still run (pinned at queue time)" 0 test "$(cat "$d/ab10/summary.txt")" = "DIFF x"
check "ab-bytes: ... and the pins go with the compare" 0 test ! -e "$d/ab10/bin" -a ! -e "$d/ab10/tree" -a ! -e "$d/qA"
check "ab-bytes: an entry with no toml at queue time is refused (2)" 2 bash -c "cd '$d' && tools/ab-bytes.sh --out '$d/ab12' '$d/repA' '$d/repB' nosuch"
check "ab-bytes: … every bad name listed, nothing pinned, even under --preflight" 0 test \
  "$(cd "$d" && tools/ab-bytes.sh --preflight --out "$d/ab13" "$d/repA" "$d/repB" e1 6 nosuch 2>&1 >/dev/null)|$(ls "$d/ab13" 2>/dev/null)" = "ab-bytes: no data/regress/<name>.toml for: 6 nosuch|"
check "ab-bytes: started inside someone's gate hold, refused (2)" 2 bash -c "cd '$d' && RSF_GATE_HELD=1 tools/ab-bytes.sh --out '$d/ab14' '$d/repA' '$d/repB' e1"
# one det A/B on the box: a det entry queues detab before the gate (hand runs too, not only ship --det)
printf '#!/bin/sh\necho "$1${LOCK_NO_LANE2:+/nl2}" >>"$LK_REC"\nshift\nexec "$@"\n' >"$d/tools/locked.sh"
printf '[replay.det]\nframes = 1\n' >"$d/data/regress/dx.toml"; echo 'from_mark = "a"' >"$d/data/regress/px.toml"
for s in A B; do cp "$d/rep$s" "$d/q$s"; cp "$d/rep$s" "$d/q$s-physx"; done
lk() { rm -f "$d/lk.rec"; (cd "$d" && LK_REC=$d/lk.rec AB_CACHE=0 tools/ab-bytes.sh --out "$d/$1" "$d/qA" "$d/qB" "${@:2}" >/dev/null 2>&1); paste -sd' ' "$d/lk.rec"; }
check "ab-bytes: an A/B with a det entry holds detab, then queues for the gate, off lane2" 0 test "$(lk ab21 dx px)" = "detab/nl2 gate/nl2"
check "ab-bytes: ... one with none queues for the gate alone" 0 test "$(lk ab22 px)" = "gate"
printf 'anon 36000000000\n' >"$d/mem.stat"
check "ab-bytes: a det A/B's -j fits the slice's headroom (36 of 40 GB: 1)" 0 \
  env WAVE_MEM_STAT="$d/mem.stat" bash -c "$(declare -f lk); d='$d'; lk ab23 dx px >/dev/null; grep -qx 'ab-bytes: b at -j 1, not 7: user slice 36 GB of 40, det replays up to 2700 MB' '$d/ab23/report.txt'"
printf 'anon 10000000000\n' >"$d/mem.stat"
check "ab-bytes: ... with room for 7, no cap line" 0 \
  env WAVE_MEM_STAT="$d/mem.stat" bash -c "$(declare -f lk); d='$d'; lk ab24 dx px >/dev/null; ! grep -q 'not 7' '$d/ab24/report.txt'"
check "ab-bytes: ... a non-det A/B is never capped" 0 \
  env WAVE_MEM_STAT="$d/mem.stat" AB_MEM_GB=1 bash -c "$(declare -f lk); d='$d'; lk ab25 px >/dev/null; ! grep -q 'not 7' '$d/ab25/report.txt'"
# the caller's own cgroup chain (fake /sys/fs/cgroup): min(max, high) minus anon, the tightest level winning
cp "$wt/tools/cgroup-headroom-mb.sh" "$d/tools/"
cg() { # cg <path> <max> <high> <anon bytes>
  mkdir -p "$d/cg$1" && echo "$2" >"$d/cg$1/memory.max" && echo "$3" >"$d/cg$1/memory.high" && echo "anon $4" >"$d/cg$1/memory.stat"
}
hr() { (cd "$d" && CGROUP_ROOT=$d/cg CGROUP_SELF=/s/a tools/cgroup-headroom-mb.sh); }
G1=1073741824
cg /s max max $((30 * G1)); cg /s/a $((8 * G1)) max $((2 * G1))
check "cgroup-headroom: the scope's memory.max minus its anon, in MB" 0 test "$(hr)" = 6144
check "ab-bytes: a det A/B's -j fits its own cgroup when that's tighter than the slice" 0 \
  env WAVE_MEM_STAT="$d/mem.stat" CGROUP_ROOT="$d/cg" CGROUP_SELF=/s/a bash -c "$(declare -f lk); d='$d'; lk ab26 dx px >/dev/null; grep -qx 'ab-bytes: b at -j 2, not 7: own cgroup 6144 MB free, det replays up to 2700 MB' '$d/ab26/report.txt'"
cg /s/a $((8 * G1)) $((4 * G1)) $((2 * G1))
check "cgroup-headroom: ... memory.high below max wins" 0 test "$(hr)" = 2048
cg /s $((33 * G1)) max $((30 * G1)); cg /s/a max max $((2 * G1))
check "cgroup-headroom: ... a tighter ancestor wins" 0 test "$(hr)" = 3072
cg /s max max $((30 * G1))
check "cgroup-headroom: ... \"max\" everywhere is no limit: prints nothing" 0 test -z "$(hr)"
check "ab-bytes: ... no cgroup limit leaves the slice's cap alone" 0 \
  env WAVE_MEM_STAT="$d/mem.stat" CGROUP_ROOT="$d/cg" CGROUP_SELF=/s/a bash -c "$(declare -f lk); d='$d'; lk ab27 dx px >/dev/null; ! grep -q 'not 7' '$d/ab27/report.txt'"
rm -rf "$d/cg" "$d/tools/cgroup-headroom-mb.sh"
rm -f "$d/data/regress/dx.toml" "$d/data/regress/px.toml" "$d"/q[AB] "$d"/q[AB]-physx "$d/lk.rec" "$d/mem.stat"
mv "$d/locked.sh.ra" "$d/tools/locked.sh"
abr --out "$d/ab7" "$d/repA" "$d/repB" s f e
check "ab-bytes: names each side's non-PASS regress entries" 0 grep -qx 'ab-bytes: regress non-PASS 2: b FAIL f, b ERROR e (all: .*/ab7/{a,b}.regress.txt)' "$d/ab7/report.txt"
check "ab-bytes: keeps each side's regress verdicts after settling" 0 \
  sh -c 'grep -q "^FAIL  *f " "$1/b.regress.txt" && grep -q "^PASS  *f " "$1/a.regress.txt" && test ! -e "$1/a/f"' _ "$d/ab7"

# wave-cargo: the gate is pending from the build on while tests + clippy run (a stub fixgate records whether it was);
# a failed test/clippy stage removes it at once, a failed build never sets it
cp "$wt/tools/wave-cargo.sh" "$wt/tools/slice-gb.sh" "$d/tools/"
printf '#!/bin/sh\n[ -n "$WC_BUILD_FAIL" ] && exit 1\n: >"$FIXGATE_BUILT"; sleep 3\n[ -e "$WC_PENDING" ] && echo pending >>"$WC_REC"\nexit ${WC_RC:-0}\n' >"$d/tools/fixgate.sh"
chmod +x "$d/tools/fixgate.sh"
wc_run() { : >"$d/wc.rec"; rm -f "$d/wc.pending"; (cd "$d" && env WC_PENDING="$d/wc.pending" WC_REC="$d/wc.rec" "$@" tools/wave-cargo.sh "$d/wc.log" "$d/wc.pending" >"$d/wc.out"); }
check "wave-cargo: tests pass: exit 0" 0 wc_run
check "wave-cargo: ... pending while tests ran, and kept for the regress" 0 test "$(cat "$d/wc.rec")$(test -e "$d/wc.pending" && echo kept)$(grep -c '^built in ' "$d/wc.out")" = "pendingkept1"
check "wave-cargo: a test/clippy failure fails" 1 wc_run WC_RC=1
check "wave-cargo: ... the pending gate it had is released at once" 0 test "$(cat "$d/wc.rec")$(test -e "$d/wc.pending" && echo kept)" = "pending"
check "wave-cargo: a build failure fails" 1 wc_run WC_BUILD_FAIL=1
check "wave-cargo: ... and never queued the gate" 0 test "$(cat "$d/wc.rec")$(test -e "$d/wc.pending" && echo kept)$(cat "$d/wc.out")" = ""
# the .merge-building mark (1 agent slot) goes once built while the user slice's anon is under WAVE_RELEASE_GB
printf '#!/bin/sh\n[ -n "$WC_BUILD_FAIL" ] && exit 1\n: >"$FIXGATE_BUILT"; sleep 3\n[ -e "$WC_BUILDING" ] && echo building >>"$WC_REC"\nexit ${WC_RC:-0}\n' >"$d/tools/fixgate.sh"
wcb() { # wcb <anon bytes|-> [env…]: the run's rc, what the stub saw, whether the mark is left, the slots note
  : >"$d/wc.rec"; rm -f "$d/wc.pending"; : >"$d/wc.building"
  [ "$1" = - ] && rm -f "$d/wc.stat" || echo "anon $1" >"$d/wc.stat"
  (cd "$d" && env WC_BUILDING="$d/wc.building" WC_REC="$d/wc.rec" WAVE_MEM_STAT="$d/wc.stat" "${@:2}" \
    tools/wave-cargo.sh "$d/wc.log" "$d/wc.pending" "$d/wc.building" >"$d/wc.out"); local rc=$?
  echo "rc=$rc saw=$(cat "$d/wc.rec") left=$(test -e "$d/wc.building" && echo y) $(sed 's/.*; //' "$d/wc.out")"
}
check "wave-cargo: 25 GB: the mark goes once built" 0 \
  test "$(wcb 25000000000)" = "rc=0 saw= left= agents get the pending build slots (user slice 25 GB)"
check "wave-cargo: 41 GB: the 1-slot mark stays" 0 \
  test "$(wcb 41000000000)" = "rc=0 saw=building left=y agents keep 1 build slot (user slice 41 GB, cap 40)"
check "wave-cargo: WAVE_RELEASE_GB raises the cap" 0 \
  test "$(wcb 41000000000 WAVE_RELEASE_GB=45)" = "rc=0 saw= left= agents get the pending build slots (user slice 41 GB)"
check "wave-cargo: unreadable memory keeps the mark" 0 \
  test "$(wcb -)" = "rc=0 saw=building left=y agents keep 1 build slot (user slice unreadable GB, cap 40)"
check "wave-cargo: a test/clippy failure restores the dropped mark, drops pending" 0 \
  test "$(wcb 25000000000 WC_RC=1)$(test -e "$d/wc.pending" && echo p)" = "rc=1 saw= left=y agents get the pending build slots (user slice 25 GB)"
check "wave-cargo: a build failure leaves the mark alone" 0 test "$(wcb 25000000000 WC_BUILD_FAIL=1)" = "rc=1 saw= left=y "
rm -f "$d/tools/fixgate.sh"

# out-prune: an old runs dir goes, a young one and a held one stay
mkdir -p "$d/out/area/ab-old-runs/x" "$d/out/area/ab-new-runs" "$d/out/area/ab-held-runs" "$d/out/regress/q-runs"
echo z >"$d/out/area/ab-old-runs/x/f"
for p in ab-old-runs ab-held-runs; do find "$d/out/area/$p" -exec touch -d '2 days ago' {} +; done
touch -d '2 days ago' "$d/out/regress/q-runs"
# killed below; 30 s ran out under load (a /proc scan took 15 s at load 50) and the held dir was pruned
(cd "$d/out/area/ab-held-runs" && exec sleep 600) & hp=$!
op() { (cd "$d" && tools/out-prune.sh "$@" 2>&1); }
cp "$wt/tools/out-prune.sh" "$d/tools/"
op >"$d/prune.txt"
check "out-prune: lists the old dir only" 0 test "$(grep -c 'ab-old-runs' "$d/prune.txt")$(grep -c 'ab-new-runs\|q-runs' "$d/prune.txt")" = 10
check "out-prune: held dir reported" 0 grep -q '^held .*ab-held-runs' "$d/prune.txt"
check "out-prune: dry run deletes nothing" 0 test -d "$d/out/area/ab-old-runs"
op --apply >/dev/null
check "out-prune: --apply deletes it" 0 test ! -e "$d/out/area/ab-old-runs" -a -d "$d/out/area/ab-held-runs" -a -d "$d/out/area/ab-new-runs"
kill "$hp" 2>/dev/null

# prepush --dry's package set on its own toy workspace: rsf-unity (non-gate) <- rsf-physics <- rsf-server; rsf-farm alone
p=$d-prepush
rm -rf "${p:?}" "$p.git" && mkdir -p "$p/tools" || exit 2
gp() { git -C "$p" "$@"; }
gp init -q -b master && gp config user.email t@t && gp config user.name t
cp "$wt/tools/prepush.sh" "$wt/tools/docs-only.sh" "$p/tools/"
printf '[workspace]\nresolver = "3"\nmembers = ["crates/*", "tools/porttags"]\n\n[profile.sim]\ninherits = "dev"\n' >"$p/Cargo.toml"
mkdir -p "$p/tools/porttags/src" &&
  printf 'fn main() {}\n#[test]\nfn unread() { assert!(std::env::var("PT_TEST_FAIL").unwrap_or_default().is_empty()); }\n' >"$p/tools/porttags/src/main.rs"
printf '[package]\nname = "porttags"\nversion = "0.1.0"\nedition = "2024"\n' >"$p/tools/porttags/Cargo.toml"
crate() { # crate <name> [dep]
  mkdir -p "$p/crates/$1/src" && echo 'pub fn f() {}' >"$p/crates/$1/src/lib.rs"
  printf '[package]\nname = "%s"\nversion = "0.1.0"\nedition = "2024"\n\n[dependencies]\n' "$1" >"$p/crates/$1/Cargo.toml"
  [ -z "${2:-}" ] || printf '%s = { path = "../%s" }\n' "$2" "$2" >>"$p/crates/$1/Cargo.toml"
}
crate rsf-unity; crate rsf-physics rsf-unity; crate rsf-server rsf-physics; crate rsf-farm
echo /target >"$p/.gitignore"; echo /out >>"$p/.gitignore"
gp add -A && gp commit -q -m base
git clone -q --bare "$p" "$p.git" && gp remote add origin "$p.git" && gp fetch -q origin
echo 'pub fn g() {}' >>"$p/crates/rsf-unity/src/lib.rs"; echo 'pub fn g() {}' >>"$p/crates/rsf-farm/src/lib.rs"
gp add -A && gp commit -q -m two
check "prepush: a code push needs no AB trailer (the wave judges bytes)" 0 bash -c "cd '$p' && CARGO_NET_OFFLINE=true tools/prepush.sh --dry >/dev/null 2>&1"
{ printf 'two\n\n'; yes 'a long merge message line, past the 64 KB pipe buffer' | head -n 4000; } >"$p.msg"
gp commit -q --amend -F "$p.msg"
gp commit -q --allow-empty -m $'skip\n\nAB-Skip: toy'
check "prepush: a trailer on the tip of a >64 KB log passes (no SIGPIPE under pipefail)" 0 bash -c "cd '$p' && for i in 1 2 3 4 5; do CARGO_NET_OFFLINE=true tools/prepush.sh --dry >/dev/null 2>&1 || exit 1; done"
gp reset -q --hard HEAD~1
gp commit -q --amend -m $'two\n\nAB-Skip: toy'
pp() { (cd "$p" && CARGO_NET_OFFLINE=true tools/prepush.sh --dry 2>/dev/null | grep '^packages:'); }
check "prepush: two crates touched, one non-gate: both plus dependents, and porttags" 0 test "$(pp)" = "packages: porttags rsf-farm rsf-physics rsf-server rsf-unity "
gp reset -q --hard origin/master && echo r >"$p/crates/rsf-farm/README.md" && gp add -A && gp commit -q -m readme
check "prepush: a crate's .md only checks nothing" 0 test "$(pp)" = "packages: none "
# porttags' tests read other crates' sources and data/ as files (wave 37: a replay-only push skipped them)
gp reset -q --hard origin/master && mkdir -p "$p/data" && echo x >"$p/data/replay-unread.txt" && gp add -A && gp commit -q -m $'data\n\nAB-Skip: toy'
check "prepush: a data/-only change runs porttags' tests" 0 test "$(pp)" = "packages: porttags "
gp reset -q --hard origin/master && echo 'pub fn g() {}' >>"$p/crates/rsf-farm/src/lib.rs" && gp add -A && gp commit -q -m $'farm\n\nAB-Skip: toy'
check "prepush: a crate porttags doesn't depend on still runs porttags' tests" 0 test "$(pp)" = "packages: porttags rsf-farm "
gp reset -q --hard origin/master
# the cargo stage runs inside one build hold on the touched set (a comment once swallowed the locked.sh line)
printf '#!/usr/bin/env bash\necho "$1|$PKGS|$RBUILD_PREFER|$RBUILD_REMOTE_AHEAD|$LOCK_REMOTE_OK|$LOCK_PUSH|$*" >"$PP_LOG"; echo "nobins=$FIXGATE_NO_BINS" >"$PP_LOG.nb"\n' >"$p/tools/locked.sh"
mkdir -p "$p/target/sim" && printf '#!/bin/sh\necho "%s/target/sim/porttags"\n' "$p" >"$p/tools/porttags-build.sh"
printf '#!/bin/sh\n[ "$1" = "$PT_FAIL" ] && { echo "lacks #[hit]"; exit 1; }\nexit 0\n' >"$p/target/sim/porttags"
chmod +x "$p/tools/locked.sh" "$p/tools/porttags-build.sh" "$p/target/sim/porttags"
cp "$wt/tools/clampcheck.py" "$p/tools/"
echo 'pub fn h() {}' >>"$p/crates/rsf-farm/src/lib.rs" && gp add -A && gp commit -q -m $'farm\n\nAB-Entries: 3 selected, 1 changed: e1'
# porttags lint/pins fail in seconds, before any lock wait (2026-12-09: a missing #[hit] failed after ~66 min)
for c in lint pins test; do
  rm -f "$p.lk"
  (cd "$p" && PT_FAIL=$c PT_TEST_FAIL=$([ $c = test ] && echo 1) PP_LOG=$p.lk CARGO_NET_OFFLINE=true tools/prepush.sh >"$p.pp" 2>&1)
  echo "rc=$?" >>"$p.pp"
  check "prepush: a porttags $c failure exits 1 before any lock request" 0 bash -c "grep -qx 'porttags $c FAIL' '$p.pp' && grep -qx rc=1 '$p.pp' && [ ! -e '$p.lk' ]"
done
echo 'pub fn k(x: i32, n: i32) -> i32 { x.clamp(0, n) }' >>"$p/crates/rsf-farm/src/lib.rs"
rm -f "$p.lk"; (cd "$p" && PP_LOG=$p.lk CARGO_NET_OFFLINE=true tools/prepush.sh >"$p.pp" 2>&1); echo "rc=$?" >>"$p.pp"
check "prepush: an unmarked .clamp( fails clampcheck before any lock request" 0 bash -c "grep -qx 'clampcheck FAIL' '$p.pp' && grep -q 'rsf-farm/src/lib.rs' '$p.pp' && grep -qx rc=1 '$p.pp' && [ ! -e '$p.lk' ]"
check "prepush: a FAIL still ends on the stage summary, the failed stage with its rc" 0 grep -qE '^prepush stages: trailers=[0-9]+s clampcheck=[0-9]+s\(rc 1\)$' "$p.pp"
gp checkout -q -- crates/rsf-farm/src/lib.rs
rm -f "$p/out/.prepush.log"
(cd "$p" && PP_LOG=$p.lk CARGO_NET_OFFLINE=true tools/prepush.sh >"$p.pp" 2>&1)
check "prepush: lint, pins and porttags' tests pass first, then PASS after the cargo stage" 0 bash -c "grep -q '^porttags lint + pins + tests ok' '$p.pp' && tail -n 1 '$p.pp' | grep -qx 'prepush PASS'"
check "prepush: out/.prepush.log gets <time> <worktree> <stage> <rc> <secs> per stage, in order" 0 \
  test "$(awk '{ print $3 "=" $4 }' "$p/out/.prepush.log" | tr '\n' ' ')" = "trailers=0 clampcheck=0 porttags-build=0 lint=0 pins=0 porttags-test=0 cargo=0 "
check "prepush: one stage-summary line just before PASS, this run's stages only" 0 bash -c \
  "tail -n 2 '$p.pp' | head -n 1 | grep -qE '^prepush stages: trailers=[0-9]+s clampcheck=[0-9]+s porttags-build=[0-9]+s lint=[0-9]+s pins=[0-9]+s porttags-test=[0-9]+s cargo=[0-9]+s$'"
(cd "$p" && CARGO_NET_OFFLINE=true tools/prepush.sh --dry >/dev/null 2>&1)
check "prepush: --dry logs no stages" 0 test "$(wc -l <"$p/out/.prepush.log")" = 7
check "prepush: cargo stage = one locked.sh build hold over the touched set, local first (remote with 2+ ahead), push class" 0 \
  grep -qx 'build|-p porttags -p rsf-farm ||2|1|1|build nice -n 10 tools/fixgate.sh --cargo out/prepush-[^ ]* 1' "$p.lk"
# one build per tree: a PASS keys out/prepush-pass on the trees the cargo stage reads + the package set
ppc() { rm -f "$p.lk"; (cd "$p" && PP_LOG=$p.lk CARGO_NET_OFFLINE=true tools/prepush.sh "$@" >"$p.pp" 2>&1); }
gp add tools Cargo.lock && gp commit -q -m $'stubs\n\nAB-Skip: toy' && rm -rf "${p:?}/out/prepush-pass"
check "prepush: (toy) the cached paths are clean" 0 test -z "$(gp status --porcelain -- crates tools data Cargo.lock Cargo.toml)"
ppc
check "prepush: a clean tree's PASS leaves its marker" 0 test "$(ls "$p/out/prepush-pass" | wc -l)$([ -e "$p.lk" ] && echo held)" = 1held
gp commit -q --allow-empty -m $'handover\n\nAB-Entries: 3 selected, 1 changed: e1'
ppc
check "prepush: a trailer-only commit skips the cargo hold" 0 bash -c "[ ! -e '$p.lk' ] && grep -q 'already passed' '$p.pp' && tail -n 1 '$p.pp' | grep -qx 'prepush PASS'"
check "prepush: ... and still runs the cheap checks" 0 grep -q '^porttags lint + pins + tests ok' "$p.pp"
mkdir -p "$p/data" && echo y >>"$p/data/replay-unread.txt" && gp add -A data && gp commit -q -m $'data\n\nAB-Entries: 3 selected, 1 changed: e1'
ppc
check "prepush: a data-only commit runs the hold (tests read data/ as files)" 0 test -e "$p.lk"
ppc
PREPUSH_FRESH=1 ppc
check "prepush: PREPUSH_FRESH=1 runs it anyway" 0 test -e "$p.lk"
echo 'pub fn m() {}' >>"$p/crates/rsf-farm/src/lib.rs"
ppc
check "prepush: a dirty tree runs the hold" 0 test -e "$p.lk"
check "prepush: ... and leaves no marker" 0 test "$(ls "$p/out/prepush-pass" | wc -l)" = 2
gp add -A crates && gp commit -q -m $'farm m\n\nAB-Entries: 3 selected, 1 changed: e1'
ppc
check "prepush: a code commit runs the hold" 0 test -e "$p.lk"
# only replay_inputs.py's exit 3 skips the replay and botfarm build (stub; the real one: replay-inputs-test.sh)
nb() { echo "import sys; sys.exit($1)" >"$p/tools/replay_inputs.py"; ppc "${@:2}"; cat "$p.lk.nb"; rm -f "$p/tools/replay_inputs.py"; }
check "prepush: no replay input changed: its build is skipped" 0 test "$(nb 3)" = nobins=1
check "prepush: ... not when one changed" 0 test "$(nb 0)" = nobins=
check "prepush: ... nor when the check itself fails" 0 test "$(nb 1)" = nobins=
check "prepush: ... nor under --all" 0 test "$(nb 3 --all)" = nobins=
# fixgate --cargo never lints rsf-server's opt-in features: the nightly does (stub rcargo + porttags)
cp "$wt/tools/fixgate.sh" "$wt/tools/floatcast.sh" "$wt/tools/floatcast.py" "$p/tools/"
printf '#!/bin/sh\necho "$*" >>"$FG_REC"\n' >"$p/tools/rcargo.sh"
mkdir -p "$p/target/sim" "$p/out/fg" && printf '#!/bin/sh\n' >"$p/target/sim/porttags"
chmod +x "$p/tools/rcargo.sh" "$p/target/sim/porttags"
fg() { rm -f "$p.fg"; (cd "$p" && FG_REC=$p.fg PKGS="$1" CARGO_NET_OFFLINE=true tools/fixgate.sh --cargo out/fg "${2:-2}" >/dev/null 2>&1); }
check "fixgate --cargo: rsf-farm alone passes" 0 fg '-p rsf-farm '
check "fixgate --cargo: rsf-farm alone still runs clippy" 0 grep -q '^clippy .*-p rsf-farm --all-targets' "$p.fg"
check "fixgate --cargo: rsf-farm alone: tests without rsf-server/physx" 1 grep -q '^test .*rsf-server/physx' "$p.fg"
fg '-p rsf-farm -p rsf-server '
check "fixgate --cargo: (wave) with rsf-server, no physx,steam clippy" 1 grep -q 'features physx,steam' "$p.fg"
check "fixgate --cargo: with rsf-server, test-build and test take replay's physx (one rsf-server lib unit)" 0 \
  test "$(grep -c '^test .*--no-default-features -p porttags -p rsf-farm -p rsf-server --features rsf-server/physx' "$p.fg")" = 2
fg '-p rsf-farm -p rsf-server ' 1
check "fixgate --cargo: clippy level 1 (prepush): one clippy, then the build" 0 \
  bash -c "sed -n 1p '$p.fg' | grep -q '^clippy ' && sed -n 2p '$p.fg' | grep -q '^build '"
# the nightly's pass: ok, and a failure with its first error (stub locked.sh)
mkdir -p "$p.cf/tools" && cp "$wt/tools/clippy-features.sh" "$p.cf/tools/"
printf '#!/bin/sh\necho "$*" >"$CF_REC"\n[ -z "$CF_ERR" ] || { echo "warning: w"; echo "error: $CF_ERR"; echo "  --> a.rs:1"; exit 101; }\n' >"$p.cf/tools/locked.sh"
chmod +x "$p.cf/tools/locked.sh"
cf() { (cd "$p.cf" && CF_REC=$p.cf/rec CF_ERR="$1" tools/clippy-features.sh log); }
check "clippy-features: ok" 0 cf ''
check "clippy-features: lints physx,steam with -D warnings under a build slot" 0 \
  grep -qx 'build nice -n 10 cargo clippy .*-p rsf-server --features physx,steam --all-targets -- -D warnings' "$p.cf/rec"
check "clippy-features: a failure exits 1" 1 cf 'unused x'
check "clippy-features: ... and names the exit code and first error" 0 test "$(cf 'unused x')" = "FAIL 101 error: unused x --> a.rs:1 "
rm -rf "$p.cf"
check "fixgate --cargo: the build stage builds replay and botfarm" 0 grep -qx 'build -q -j 4 --profile sim -p replay -p botfarm -p porttags' "$p.fg"
FIXGATE_NO_BINS=1 fg '-p porttags ' 1
check "fixgate --cargo: FIXGATE_NO_BINS=1 builds porttags alone" 0 grep -qx 'build -q -j 4 --profile sim -p porttags' "$p.fg"
fg '-p rsf-farm -p rsf-server ' 1
check "fixgate --cargo: clippy level 1 (prepush) still runs clippy" 0 grep -q '^clippy .*-p rsf-server --all-targets' "$p.fg"
check "fixgate --cargo: clippy level 1 (prepush) runs clippy first, plain once" 0 bash -c "head -n 1 '$p.fg' | grep -q '^clippy .*-D warnings' && test \$(grep -v features '$p.fg' | grep -c -- '-D warnings') = 1"
check "fixgate --cargo: clippy level 1 force-warns floatcast's lint in that one run (no second clippy pass)" 0 \
  bash -c "head -n 1 '$p.fg' | grep -q -- '-D warnings --force-warn clippy::cast_possible_truncation' && test \$(grep -c cast_possible_truncation '$p.fg') = 1"
check "fixgate --cargo: ... floatcast reads that clippy log" 0 grep -q '^floatcast: 0 unmarked' "$p/out/fg/floatcast.txt"
# floatcast.py reads cargo's rendered warnings (a buildbox clippy can't take --message-format=json)
printf 'let a = x as i32;\n// as-ok: clamped\nlet b = y as i32;\n' >"$p/fc.rs.txt"
mkdir -p "$p/crates/rsf-farm/src" && cp "$p/fc.rs.txt" "$p/crates/rsf-farm/src/fc.rs"
printf '%s\n' 'warning: casting `f32` to `i32` may truncate the value' '  --> crates/rsf-farm/src/fc.rs:1:9' '' \
  $'\e[1mwarning\e[0m: casting `f64` to `i32` may truncate the value' '  --> crates/rsf-farm/src/fc.rs:3:9' \
  'warning: casting `i64` to `i32` may truncate the value' '  --> crates/rsf-farm/src/fc.rs:1:9' >"$p/fc.out"
check "floatcast.py: the unmarked f32 cast in rendered output, not the as-ok one or an int cast" 0 \
  test "$(cd "$p" && python3 -I tools/floatcast.py . fc.out --list | head -n 1)" = 'crates/rsf-farm/src/fc.rs:1:9: f32 as i32: let a = x as i32;'
# lib targets only: the folded run is --all-targets, so test code's hits are dropped by where they sit
rm -f "$p/crates/rsf-farm/src/fc.rs"
fct=$p/crates/fct
mkdir -p "$fct/tests" "$fct/src"
cat >"$fct/src/lib.rs" <<'EOF'
/// a doc line naming #[cfg(test)] marks nothing
pub fn sig(v: [f32; 2]) -> i32 { v[0] as i32 }
#[cfg(test)]
mod tests {
    fn h() { if true { let s = "}{"; let c = '}'; } }
    // } a comment brace
    fn t(x: f32) -> i32 { x as i32 }
}
pub fn after(x: f32) -> i32 { x as i32 }
#[cfg(test)]
fn one(v: [f64; 2]) -> u8 { v[0] as u8 }
#[cfg(test)]
mod tm;
#[cfg(test)]
#[path = "pt_tests.rs"]
mod pt;
EOF
echo 'pub fn z(x: f32) -> i64 { x as i64 }' >"$fct/src/tm.rs"
echo 'pub fn w(x: f32) -> i64 { x as i64 }' >"$fct/src/pt_tests.rs"
# a sibling (not the parent module) declaring its tests by #[path], its warning first (sphere_quick.rs, 2026-12-11)
printf 'pub fn q() {}\n#[cfg(test)]\n#[path = "sq_tests.rs"]\nmod tests;\n' >"$fct/src/sq.rs"
echo 'pub fn v(x: f32) -> i64 { x as i64 }' >"$fct/src/sq_tests.rs"
echo 'fn y(x: f32) -> i32 { x as i32 }' >"$fct/tests/it.rs"
fcw() { for s in "$@"; do printf 'warning: casting `f32` to `i32` may truncate the value\n  --> crates/fct/%s\n' "$s"; done; }
fcw src/sq_tests.rs:1:27 src/lib.rs:2:34 src/lib.rs:7:27 src/lib.rs:9:31 src/lib.rs:11:29 src/tm.rs:1:27 src/pt_tests.rs:1:27 tests/it.rs:1:23 >"$p/fc.out"
check "floatcast.py: library casts kept; a #[cfg(test)] mod (nested block, braces in a string, char and comment), a #[cfg(test)] fn, its \`mod x;\` file (#[path] too) and tests/ dropped" 0 \
  test "$(cd "$p" && python3 -I tools/floatcast.py . fc.out --list | grep '^crates/' | cut -d: -f1,2 | paste -sd' ')" = 'crates/fct/src/lib.rs:2 crates/fct/src/lib.rs:9'
rm -rf "$p/fc.rs.txt" "$p/fc.out" "$fct"
# real clippy: the force-warned cast stays a warning under -D warnings; any other lint still fails the run
fw=$d-fw
rm -rf "${fw:?}" && mkdir -p "$fw/src" && printf '[package]\nname = "fw"\nversion = "0.1.0"\nedition = "2021"\n[workspace]\n' >"$fw/Cargo.toml"
fwc() { printf '%s\n' "$@" >"$fw/src/lib.rs"; (cd "$fw" && cargo clippy -q --offline --all-targets -- -D warnings --force-warn clippy::cast_possible_truncation >"$fw/out.txt" 2>&1); }
check "clippy --force-warn: a cast alone passes, as a warning" 0 bash -c "$(declare -f fwc); fw='$fw'; fwc 'pub fn f(x: f32) -> i32 { x as i32 }' && grep -q '^warning: casting .f32. to .i32.' '$fw/out.txt'"
check "clippy --force-warn: another lint still fails under -D warnings" 101 bash -c "$(declare -f fwc); fw='$fw'; fwc 'pub fn f(x: f32) -> i32 { x as i32 }' 'pub fn g() -> usize { vec![1].iter().count() }'"
rm -rf "$fw"
fg '-p rsf-farm ' 2
check "fixgate --cargo: clippy level 2 (wave) force-warns floatcast's lint, as prepush does" 0 grep -q -- '-D warnings --force-warn clippy::cast_possible_truncation' "$p.fg"
check "fixgate --cargo: ... and floatcast reads that clippy log" 0 grep -q '^floatcast: 0 unmarked' "$p/out/fg/floatcast.txt"
(
  eval "$(awk '/^blame_gate\(\) \{/,/^}$/' "$wt/tools/merge-wave.sh")"
  git() { echo crates/a/src/x.rs; }
  mkdir -p "$p.bg/g" && log=$p.bg merged=(bf) base=b
  declare -A ref_of=([bf]=r)
  printf 'clippy ok 0 1s\nfloatcast FAIL 1 1s\ngate x → %s\n' "$p.bg/g" >"$p.bg/build.txt"
  printf 'crates/a/src/x.rs:3:9: f32 as i32: let a = x as i32;\nfloatcast: 1 unmarked float->int `as`\n' >"$p.bg/g/floatcast.txt"
  blame_gate >"$p.bg/out"
)
check "wave: a floatcast FAIL blames the branch whose diff holds the cast's file" 0 grep -q '^WAVE FAIL bf floatcast: crates/a/src/x.rs' "$p.bg/out"
rm -rf "$p.bg"
check "fixgate --cargo: clippy level 2 (wave) keeps it after the tests" 0 bash -c "head -n 1 '$p.fg' | grep -q '^build ' && tail -n 1 '$p.fg' | grep -q '^clippy '"
rm -f "$p.fgl"; (cd "$p" && PREPUSH_LOG=$p.fgl PREPUSH_REQ=$(($(date +%s) - 5)) FG_REC=$p.fg PKGS='-p rsf-farm ' CARGO_NET_OFFLINE=true tools/fixgate.sh --cargo out/fg 1 >/dev/null 2>&1)
check "fixgate --cargo: PREPUSH_LOG gets lock-wait, then each stage, clippy first" 0 \
  bash -c "awk '{ print \$3 }' '$p.fgl' | head -n 4 | tr '\n' ' ' | grep -qx 'lock-wait clippy floatcast build ' && awk '\$3 == \"lock-wait\" { exit !(\$5 >= 5) }' '$p.fgl'"
fg ''
check "fixgate --cargo: the default (wave) set runs no physx,steam clippy" 1 grep -q 'features physx,steam' "$p.fg"
check "fixgate: its own (wave) run defaults to clippy level 2" 0 grep -qx 'regress=1 clippy=2' "$p/tools/fixgate.sh"

# locked.sh lock dir: a worktree's locks resolve to the main checkout's out; a private out/ is refused
m=$d-lock
rm -rf "${m:?}" "$m"-w? && mkdir -p "$m/tools" "$m/out" || exit 2
cp "$wt/tools/locked.sh" "$wt/tools/lock-lib.sh" "$wt/tools/build-admit.sh" "$wt/tools/lock-class.sh" "$wt/tools/disk-guard.sh" "$wt/tools/out-prune.sh" "$wt/tools/rm-out.sh" "$wt/tools/out-census.sh" "$m/tools/"
cp "$wt/tools/out-check.sh" "$wt/tools/worktree-add.sh" "$wt/tools/rustc-wrap.sh" "$m/tools/"
git -C "$m" init -q -b master && git -C "$m" config user.email t@t && git -C "$m" config user.name t
git -C "$m" add tools && git -C "$m" commit -q -m base
for w in p n; do git -C "$m" worktree add -q --detach "$m-w$w"; done
check "worktree-add: adds the worktree with the shared out symlink" 0 \
  sh -c '"$1/tools/worktree-add.sh" "$1-ws" --detach >/dev/null 2>&1 && test "$(readlink "$1-ws/out")" = "$1/out"' _ "$m"
# --slot: one reused worktree per agent next to the main checkout; a clean one switches, anything else is refused
o=$d-slot
rm -rf "${o:?}" && mkdir -p "$o/main/tools" "$o/main/out" || exit 2
git init -q --bare -b master "$o/origin.git"
git -C "$o/main" init -q -b master && git -C "$o/main" config user.email t@t && git -C "$o/main" config user.name t
cp "$wt/tools/worktree-add.sh" "$o/main/tools/" && printf 'out\ntarget/\n' >"$o/main/.gitignore"
git -C "$o/main" add -A && git -C "$o/main" commit -q -m base && git -C "$o/main" remote add origin "$o/origin.git" && git -C "$o/main" push -q origin master
s=$o/rf-slot-a
ws() { "$o/main/tools/worktree-add.sh" --slot a "$@"; }
obd=${CARGO_BUILD_BUILD_DIR-}
mkdir -p "$o/cache/h1" && head -c 4096 /dev/zero >"$o/cache/h1/f" && export CARGO_BUILD_BUILD_DIR="$o/cache/{workspace-path-hash}"
check "worktree-add --slot: a new slot, on the branch, with the shared out" 0 \
  bash -c "ws() { '$o/main/tools/worktree-add.sh' --slot a \"\$@\"; }; ws -b f1 | grep -qxF '$s: new slot, on f1 from origin/master (out -> $o/main/out)' && test \"\$(readlink '$s/out')\" = '$o/main/out'"
mkdir -p "$s/target" && echo warm >"$s/target/x"
ws -b f2 >"$o/f2.out" 2>&1
check "worktree-add --slot: a clean slot switches and prints the branch it left" 0 test "$(head -n 1 "$o/f2.out")" = "$s: switched from f1 to f2 (origin/master) (out -> $o/main/out)"
check "worktree-add --slot: ... then the cargo build-dir cache's size and its disk's use" 0 grep -qE "^cargo build-dir cache $o/cache: [0-9.]+[KMG]? \([0-9]+% of its disk used, [0-9.]+[KMGT]? free\)$" "$o/f2.out"
check "worktree-add --slot: ... keeping target/ and the out symlink" 0 test "$(cat "$s/target/x")" = warm -a "$(readlink "$s/out")" = "$o/main/out"
echo y >"$s/new.txt"
check "worktree-add --slot: an untracked file is refused" 2 ws -b f3
check "worktree-add --slot: ... in one line, naming it dirty, and nothing changed" 0 \
  test "$(ws -b f3 2>&1 | grep -c 'uncommitted or untracked changes.*nothing changed')" = 1 -a "$(git -C "$s" branch --show-current)" = f2
git -C "$s" add new.txt && git -C "$s" commit -q -m new
check "worktree-add --slot: a commit on no origin branch is refused" 2 ws -b f3
check "worktree-add --slot: ... naming the branch and count" 0 test "$(ws -b f3 2>&1 | grep -c 'on f2 with 1 commit(s) on no origin branch')" = 1
git -C "$s" push -q origin f2
check "worktree-add --slot: ... and switches once it is pushed" 0 test "$(ws -b f3 2>&1 | head -n 1)" = "$s: switched from f2 to f3 (origin/master) (out -> $o/main/out)"
(cd "$s" && exec sleep 30) & sp=$!
check "worktree-add --slot: a live process in the slot is refused, by pid" 0 test "$(ws -b f4 2>&1 | grep -c "has a live process in it (pid $sp;")" = 1
kill "$sp"; wait "$sp" 2>/dev/null
check "worktree-add --slot: the caller's own shell in the slot doesn't count" 0 bash -c "cd '$s' && '$o/main/tools/worktree-add.sh' --slot a -b f4 >/dev/null"
touch "$(git -C "$s" rev-parse --absolute-git-dir)/MERGE_HEAD"
check "worktree-add --slot: mid merge is refused" 0 test "$(ws -b f5 2>&1 | grep -c 'is mid merge or rebase')" = 1
rm -f "$(git -C "$s" rev-parse --absolute-git-dir)/MERGE_HEAD"
check "worktree-add --slot: -b is required" 2 ws f5
rm -rf "${o:?}"
if [ -n "$obd" ]; then export CARGO_BUILD_BUILD_DIR=$obd; else unset CARGO_BUILD_BUILD_DIR; fi
mkdir "$m-wp/out"
lk() { (cd "$1" && LOCK_REPORT_S=3600 tools/locked.sh vanilla true); }
check "locked.sh: a private out/ is refused" 2 lk "$m-wp"
check "locked.sh: the refusal is one line naming worktree-add.sh and the shared out" 0 \
  test "$(lk "$m-wp" 2>&1 | grep -c "is not the shared out symlink.*tools/worktree-add.sh.*ln -s $m/out")" = 1
rw() { (cd "$1" && env -u RSF_RUSTC_SLOT LOCK_REPORT_S=3600 tools/rustc-wrap.sh true --crate-name rsf_server); }
check "rustc-wrap: a private out/ is refused (2)" 2 rw "$m-wp"
check "rustc-wrap: one line, its own, for a private out/" 0 test "$(rw "$m-wp" 2>&1 | grep -c '^rustc-wrap.sh: .*not the shared out symlink')" = 1 -a "$(rw "$m-wp" 2>&1 | wc -l)" = 1
check "locked.sh: a symlinked out locks in the main out" 0 lk "$m-ws"
check "locked.sh: a worktree without out locks in the main out" 0 lk "$m-wn"
check "locked.sh: both holds logged in the main out" 0 test "$(grep -c '^vanilla ' "$m/out/.locks.log")" = 2 -a ! -e "$m-wn/out" -a ! -e "$m-wp/out/.vanilla.lock"
check "locked.sh: the main checkout itself" 0 lk "$m"
check "locked.sh: takes the out/ census in the main out" 0 grep -qE '^\.vanilla\.lock [0-9]+$' "$m/out/.census/now.txt"
check "locked.sh: each hold also logs a got line naming its pids and slot" 0 \
  test "$(grep -cE '^got vanilla [0-9]+ locker=[0-9]+ [0-9]+ flock=[0-9]+ pid=[0-9]+ slot=vanilla [^ ]+ true$' "$m/out/.locks.log")" = 3
check "locked.sh: a missing out says so in one line" 0 test "$(lk "$m-wn" 2>&1 | grep -c "out is missing.*tools/worktree-add.sh")" = 1
touch "$m/out/.vanilla.lock.999999999.got" "$m/out/.vanilla.lock.$$.got"
check "locked.sh: a dead pid's .got stamp is dropped, a live one's kept" 0 \
  sh -c 'cd "$1" && LOCK_REPORT_S=3600 tools/locked.sh vanilla true && test ! -e out/.vanilla.lock.999999999.got -a -e "out/.vanilla.lock.$2.got"' _ "$m" "$$"
rm -f "$m/out/.vanilla.lock.$$.got"
reporters() { local p n=0; for p in /proc/[0-9]*; do case $(readlink "$p/cwd" 2>/dev/null) in "$m"*)
  [ "$(tr '\0' ' ' <"$p/cmdline" 2>/dev/null)" = "sleep 3600 " ] && n=$((n + 1)) ;; esac; done; [ $n = 0 ]; }
gone() { local i; for i in 1 2 3 4 5 6 7 8 9 10; do "$@" && return 0; sleep 0.2; done; return 1; }
check "locked.sh: no reporter sleep outlives its call (an orphan keeps the cwd)" 0 gone reporters
held() { (cd "$m" && env -u RSF_GATE_HELD LOCK_CLASS=full LOCK_REPORT_S=3600 tools/locked.sh "$1" sh -c 'test "$RSF_GATE_HELD" = 1'); }
check "locked.sh gate: its command sees RSF_GATE_HELD (replay takes no filtered slot)" 0 held gate
check "locked.sh vanilla: no RSF_GATE_HELD" 1 held vanilla
# thin: 2 slots (rsf_server thin rustcs, tools/rustc-wrap.sh); a third waits, and thin under heavy is refused
th() { (cd "$m" && LOCK_REPORT_S=3600 tools/locked.sh thin "$@"); }
# holders keep their slot until released and checks start once they hold: no fixed sleep outlasts a loaded box
hold="until [ -e '$m/hold.release' ]; do sleep 0.05; done"
holding() { local i; for i in $(seq 1200); do [ "$(ls "$m"/out/.$1*.lock.*.got 2>/dev/null | wc -l)" -ge "$2" ] && return 0; sleep 0.05; done; return 1; }
release() { touch "$m/hold.release"; wait; rm -f "$m/hold.release"; }
th sh -c "$hold" & th sh -c "$hold" &
check "locked.sh thin: 2 holders hold" 0 holding thin 2
check "locked.sh thin: a third holder waits (124)" 124 timeout 1.5 bash -c "$(declare -f th); m=$m; th true"
release
check "locked.sh thin: requested under heavy is refused (78)" 78 env RSF_HELD_LOCKS=heavy bash -c "$(declare -f th); m=$m; th true"
# gate priority: a live .merge-pending mark grants agents no local build slot; the gate itself (LOCK_PRIO) still gets one
bl() { (cd "$m" && REMOTE_SLOTS=0 LOCK_REPORT_S=3600 tools/locked.sh build true); }
mkdir -p "$m/out/regress" && : >"$m/out/regress/.merge-pending.$$"
check "locked.sh build: a pending gate grants an agent no slot (124)" 124 timeout 3 bash -c "$(declare -f bl); m=$m; bl"
check "locked.sh build: ... the gate's own request gets one" 0 timeout 30 env LOCK_PRIO=1 bash -c "$(declare -f bl); m=$m; bl"
check "locked.sh build: ... WAVE_PENDING_SLOTS=1 restores one" 0 timeout 30 env WAVE_PENDING_SLOTS=1 bash -c "$(declare -f bl); m=$m; bl"
rm -f "$m/out/regress/.merge-pending.$$"
# admission: new slots wait while the build queue's live waiters fill the slots
mkdir -p "$m/out/.locks.queue/build" && for i in 1 2 3 4; do : >"$m/out/.locks.queue/build/2.$i.$$"; done
check "build-admit: 4 waiting, 5 slots: admitted" 0 env BUILD_SLOTS=4 REMOTE_SLOTS=1 "$m/tools/build-admit.sh"
: >"$m/out/.locks.queue/build/2.5.$$"
check "build-admit: 5 waiting, 5 slots: full (3)" 3 env BUILD_SLOTS=4 REMOTE_SLOTS=1 "$m/tools/build-admit.sh"
check "build-admit: ADMIT_FORCE=1 admits" 0 env ADMIT_FORCE=1 "$m/tools/build-admit.sh"
rm -f "$m/out/.locks.queue/build"/2.*."$$"
# HEAVY_SLOTS=3: heavy admits 2 with a thin rustc in (rustc-wrap.sh holds heavy 3 shared); the fake rustc ignores the rsf_server args
export HEAVY_SLOTS=3
cp "$wt/tools/rustc-wrap.sh" "$m/tools/"
tw() { (cd "$m" && RSF_RUSTC_SLOT=thin LOCK_REPORT_S=3600 tools/rustc-wrap.sh sh -c "$1" --crate-name rsf_server); }
hv() { (cd "$m" && LOCK_REPORT_S=3600 tools/locked.sh heavy "$@"); }
check "rustc-wrap thin: heavy 3 is held while it runs" 1 tw 'flock -n out/.heavy3.lock true'
check "rustc-wrap thin: its rustc runs in heavy 1 or 2" 0 tw 'flock -n out/.heavy.lock true && flock -n out/.heavyb.lock true && exit 1; exit 0'
# the thin rustc first, so heavy 3 is its shared hold before the holder picks a slot
tw "$hold" &
check "locked.sh heavy: a thin rustc holds heavy 1 or 2" 0 holding heavy 1
hv sh -c "$hold" &
check "locked.sh heavy: a thin rustc + 1 holder hold" 0 holding heavy 2
check "locked.sh heavy: a thin rustc + 1 holder: a third waits (124)" 124 timeout 1.5 bash -c "$(declare -f hv); m=$m; hv true"
release
hv sh -c "$hold" & hv sh -c "$hold" &
check "locked.sh heavy: 2 holders hold" 0 holding heavy 2
check "locked.sh heavy: no thin rustc: a third holder runs" 0 timeout 60 bash -c "$(declare -f hv); m=$m; hv true"
release
# default 2 slots: an rsf_server check takes one like a codegen rustc, never a thin slot
unset HEAVY_SLOTS
ck() { (cd "$m" && RSF_RUSTC_SLOT=held LOCK_REPORT_S=3600 tools/rustc-wrap.sh sh -c "$1" --crate-name rsf_server --emit=dep-info,metadata); }
ck 'sleep 3' & sleep 0.5
check "rustc-wrap check: a second check runs beside it" 0 timeout 1.5 bash -c "$(declare -f ck); m=$m; ck true"
wait
ck 'sleep 3' & hv sleep 3 & sleep 0.5
check "rustc-wrap check: 1 holder + a check: a second check waits (124)" 124 timeout 1.5 bash -c "$(declare -f ck); m=$m; ck true"
wait
(cd "$m" && flock out/.thin.lock sleep 3) & (cd "$m" && flock out/.thin2.lock sleep 3) & sleep 0.5
check "rustc-wrap check: RSF_LTO=thin with both thin slots held still runs" 0 timeout 1.5 env RSF_LTO=thin bash -c "$(declare -f ck); m=$m; ck true"
wait
(cd "$m" && flock out/.heavy.lock sleep 3) & (cd "$m" && flock out/.heavyb.lock sleep 3) & sleep 0.5
check "rustc-wrap check: both heavy slots held: it waits (124)" 124 timeout 1.5 bash -c "$(declare -f ck); m=$m; ck true"
wait
# the bin target (src/main.rs) needs no heavy slot; the library never passes for it
(cd "$m" && flock out/.heavy.lock sleep 14) & (cd "$m" && flock out/.heavyb.lock sleep 14) & sleep 0.5
bt() { (cd "$m" && RSF_RUSTC_SLOT=held LOCK_REPORT_S=3600 timeout 1.5 tools/rustc-wrap.sh true --crate-name rsf_server --edition=2024 "$@"); }
p=crates/rsf-server/src
check "rustc-wrap bin: runs with both heavy slots held" 0 bt $p/main.rs --crate-type bin --emit=dep-info,link
check "rustc-wrap bin: with RSF_LTO=thin it waits (124)" 124 env RSF_LTO=thin bash -c "$(declare -f bt); m=$m; bt $p/main.rs --crate-type bin --emit=dep-info,link"
check "rustc-wrap bin: ... its --test harness" 0 bt $p/main.rs --emit=dep-info,link --test
check "rustc-wrap bin: ... its check" 0 bt $p/main.rs --crate-type bin --emit=dep-info,metadata
check "rustc-wrap bin: the library waits (124)" 124 bt $p/lib.rs --crate-type lib --emit=dep-info,metadata,link
check "rustc-wrap bin: the library's --test harness waits (124)" 124 bt $p/lib.rs --emit=dep-info,link --test
check "rustc-wrap bin: crate type lib waits whatever its root file (124)" 124 bt $p/main.rs --crate-type lib --emit=dep-info,link
check "rustc-wrap bin: a library naming main.rs in a flag waits (124)" 124 bt $p/lib.rs --crate-type lib --cfg /src/main.rs --crate-type bin
wait

# remote routing: a cargo command goes to buildbox (stub remote-build.sh) unless it brings its own --message-format
printf '#!/usr/bin/env bash\n[ "$1" = --probe ] && exit 0\necho REMOTE\n' >"$m/tools/remote-build.sh"
fb0=$d-bin0; mkdir -p "$fb0"; printf '#!/bin/sh\necho LOCAL\n' >"$fb0/cargo"
chmod +x "$m/tools/remote-build.sh" "$fb0/cargo"
rr() { (cd "$m" && PATH=$fb0:$PATH RBUILD_PREFER=remote-only LOCK_REPORT_S=3600 tools/locked.sh build cargo check "$@" 2>/dev/null); }
check "locked.sh: plain cargo check goes remote" 0 test "$(rr -p x)" = REMOTE
check "locked.sh: cargo with its own --message-format stays local" 0 test "$(rr -p x --message-format json)" = LOCAL
# RBUILD_REMOTE_AHEAD=2 (prepush): with the one local slot held, the remote slot only once 2 local waiters are ahead
lb() { (cd "$m" && env BUILD_SLOTS=1 LOCK_REPORT_S=3600 "$@" 2>/dev/null); }
slot() { lb LOCK_REMOTE_OK=1 "$@" timeout 4 tools/locked.sh build sh -c 'echo "remote=${RBUILD_SLOT:-0}"'; }
lb tools/locked.sh build sleep 10 & sleep 0.5
check "locked.sh: no guard, local slot held: takes the remote slot" 0 test "$(slot)" = remote=1
check "locked.sh: RBUILD_REMOTE_AHEAD=2, 0 ahead: waits for the local slot" 124 slot RBUILD_REMOTE_AHEAD=2
lb tools/locked.sh build true & lb tools/locked.sh build true & sleep 1
check "locked.sh: RBUILD_REMOTE_AHEAD=2, 2 local waiters ahead: takes the remote slot" 0 test "$(slot RBUILD_REMOTE_AHEAD=2)" = remote=1
wait
rm -f "$m/tools/remote-build.sh" "$m/out/.rbuild.state"

# disk guard: a fake df reports $DF_FREE GB, or $DF_AFTER once out-prune deleted the old runs dir
fb=$d-bin; mkdir -p "$fb"
printf '#!/bin/sh\nv=$DF_AFTER; [ -e "$DF_MARK" ] && v=$DF_FREE\nprintf "F 1G-blocks Used Available Capacity Mounted\\nfake 100 0 %%s 0%%%% /\\n" "$v"\n' >"$fb/df"
chmod +x "$fb/df"
export DF_MARK=$m/out/area/old-runs RSF_CARGO_CACHE=$d-cache
rm -rf "${RSF_CARGO_CACHE:?}"; mkdir -p "$RSF_CARGO_CACHE"
old() { mkdir -p "$DF_MARK" && touch -d '2 days ago' "$DF_MARK"; }
dg() { # dg <free> <after> <lock|guard threshold> → locked.sh <lock> true, or disk-guard.sh <threshold>
  local f=$1 a=$2 w=$3; shift 3
  case $w in [0-9]*) set -- tools/disk-guard.sh "$w" ;; *) set -- env LOCK_CLASS=full LOCK_REPORT_S=3600 tools/locked.sh "$w" true ;; esac
  (cd "$m" && PATH=$fb:$PATH DF_FREE=$f DF_AFTER=$a "$@")
}
old; check "disk guard: 50G free, gate runs, nothing pruned" 0 dg 50 50 gate
check "disk guard: 50G free leaves the old runs dir" 0 test -d "$DF_MARK"
check "disk guard: 12G < 15G, build prunes then runs" 0 dg 12 12 build
check "disk guard: the prune deleted the old runs dir" 0 test ! -e "$DF_MARK"
old; check "disk guard: 5G after the prune, gate refused (73)" 73 dg 5 5 gate
old; check "disk guard: the refusal says how to override" 0 grep -q 'REFUSED: 5G free < 10G.*RSF_DISK_OK=1' <(dg 5 5 gate 2>&1)
dg_ok() { RSF_DISK_OK=1 dg 5 5 heavy; }
old; check "disk guard: RSF_DISK_OK=1 runs anyway" 0 dg_ok
dg_freed() { old; dg 5 40 gate; }
check "disk guard: 5G, then 40G once pruned, runs" 0 dg_freed
old; check "disk guard: vanilla is not guarded" 0 dg 5 5 vanilla
check "disk guard: vanilla pruned nothing" 0 test -d "$DF_MARK"
dg_wave() { dg 20 20 30 && test ! -e "$DF_MARK"; }
check "disk guard: merge-wave's 30G threshold prunes at 20G" 0 dg_wave
# step 1: incremental dirs of caches nobody holds go first; enough freed, out-prune doesn't run
c=$RSF_CARGO_CACHE
mkdir -p "$c/ab/h1/sim/incremental/x" "$c/ab/h1/sim/deps" "$c/ab/h2/debug/build/incremental" "$c/cd/h3/sim/incremental"
(cd "$c/cd/h3/sim" && exec sleep 600) & hp=$!
old; DF_MARK=$c/ab/h1/sim/incremental
check "disk guard: 5G, 40G once incremental dirs go, runs" 0 dg 5 40 build
check "disk guard: free caches' incremental and build/incremental dropped" 0 test ! -e "$c/ab/h1/sim/incremental" -a ! -e "$c/ab/h2/debug/build/incremental"
check "disk guard: the rest of a cache stays" 0 test -d "$c/ab/h1/sim/deps"
check "disk guard: a cache a live process holds keeps its incremental" 0 test -d "$c/cd/h3/sim/incremental"
check "disk guard: enough freed by step 1, out-prune not run" 0 test -d "$m/out/area/old-runs"
kill "$hp" 2>/dev/null
DF_MARK=$m/out/area/old-runs
check "disk guard: merge-wave calls it with 30" 0 grep -qx 'tools/disk-guard.sh 30 || exit' "$wt/tools/merge-wave.sh"

# a syntax error ends a sourced file early with no FAIL line (gate-class-test.sh, 2026-12-04)
for t in out-guard remote-build lock-order gate-class mem-admit trailers slot-lane det-build cache-prune replay-inputs; do check "tools: $t-test.sh parses" 0 bash -n "$wt/tools/$t-test.sh"; done
. "$wt/tools/out-guard-test.sh"
. "$wt/tools/remote-build-test.sh"
. "$wt/tools/remote-share-test.sh"
. "$wt/tools/ab-shard-test.sh"
. "$wt/tools/lock-order-test.sh"
. "$wt/tools/gate-class-test.sh"
. "$wt/tools/mem-admit-test.sh"
. "$wt/tools/trailers-test.sh"
. "$wt/tools/ship-test.sh"
. "$wt/tools/fastgate-test.sh"
. "$wt/tools/slot-lane-test.sh"
. "$wt/tools/det-build-test.sh"
. "$wt/tools/det-repin-test.sh"
. "$wt/tools/merge-wave-test.sh"
. "$wt/tools/cache-prune-test.sh"
. "$wt/tools/replay-inputs-test.sh"
. "$wt/tools/det-boot-test.sh"
check "truth-install: tools/truth-install-test.sh" 0 "$wt/tools/truth-install-test.sh"
exit $bad
