#!/usr/bin/env bash
# Script tests for the wave tooling (tools/docs-only.sh, wave-hashes.sh) on a toy repo; no build, lock or out/ touched.
# usage: tools/wave-tools-test.sh <scratch dir>   (prints `ok|FAIL <case>`, exit 1 on any FAIL)
set -u
wt=$(cd "$(dirname "$0")/.." && pwd)
[ $# = 1 ] || { sed -n '3p' "$0" >&2; exit 2; }
mkdir -p "$1" || exit 2
d=$(cd "$1" && pwd)/toy
rm -rf "${d:?}" && mkdir -p "$d" || exit 2
bad=0
check() { # check <case> <want rc> <cmd…>
  local name=$1 want=$2 rc out; shift 2
  out=$("$@" 2>&1); rc=$?
  if [ "$rc" = "$want" ]; then echo "ok   $name"; else echo "FAIL $name: rc $rc want $want: ${out:0:200}"; bad=1; fi
}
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

# wave-hashes: two waves' run dirs of entries a (line shifts only), b (an output changed), c (coverage/report only)
cp "$wt/tools/wave-hashes.sh" "$d/tools/"
wh() { (cd "$d" && tools/wave-hashes.sh "$@"); }
run() { # run <entry> <pid> <randlog line> <det line> <ours> <coverage>
  local r=$d/out/regress/$1/last-x-$2
  mkdir -p "$r"
  echo "{\"at\":\"crates/rsf-server/src/a.rs:$3\",\"v\":1}" >"$r/randlog.jsonl"
  echo "{\"ev\":\"uid\",\"site\":\"crates/rsf-server/src/b.rs:$4\"}" >"$r/det-spawns.jsonl"
  echo "$5" >"$r/ours.jsonl"; echo "$6" >"$r/coverage.json"; echo "$2" >"$r/report.json"; echo log >"$r/server.log"
  echo "PASS    $1   0/1 differ [1.0s] out/regress/$1/last-x-$2"
}
{ run a 1 10 20 o '[1]'; run b 1 10 20 o '[1]'; run c 1 10 20 o '[1]'; } >"$d/w1.txt"
{ run a 2 11 25 o '[1]'; run b 2 10 20 o2 '[1]'; run c 2 10 20 o '[2]'; echo "PASS    d   0/1 differ [1.0s cached]"; } >"$d/w2.txt"
echo "ERROR   b   timed out (see out/regress/b/last-x-3.log)" >"$d/w2-retry.txt"
wh store out/h1 w1.txt && wh store out/h2 w2.txt w2-retry.txt
check "hashes: one .sums per entry with a run dir" 0 test "$(ls "$d/out/h2" | tr '\n' ' ')" = "a.sums b.sums c.sums "
check "hashes: coverage.json and report.json not hashed" 1 grep -qE 'coverage|report' "$d/out/h2/c.sums"
wh diff out/h1 out/h2 >"$d/diff.txt"
check "hashes: only b changed, in ours.jsonl" 0 test "$(cat "$d/diff.txt" | tr '\n' '|')" = "changed b: ours.jsonl|bytes: 1 of 3 entries changed|"
check "hashes: diff exits 1 on a change" 1 wh diff out/h1 out/h2
check "hashes: same dirs exit 0" 0 wh diff out/h1 out/h1
run b 4 10 20 o '[1]' >"$d/w2-retry.txt"
wh store out/h3 w2.txt w2-retry.txt
check "hashes: a later log's run dir wins" 0 wh diff out/h1 out/h3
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
case $STUB in all) echo "porttags select: ALL 2 entries (x changed)" >&2; echo ALL; exit ;; esac
echo "  why line: x" >&2; echo "  tags: $STUB" >&2; echo "  can: rng_canary" >&2
case $STUB in A.Old) echo "  e1: covers a changed fn" >&2 ;; esac
echo "porttags select: n of 2" >&2
EOF
chmod +x "$d/pt"
ab() { (cd "$d" && STUB=$1 PORTTAGS=$d/pt tools/ab-needed.sh "$cb" HEAD 2>/dev/null | tr '\n' ' '); }
check "ab-needed: ALL lists every entry" 0 test "$(ab all)" = "can e1 "
check "ab-needed: covered tag" 0 test "$(ab A.Old)" = "e1 "
check "ab-needed: a canary covering a changed tag" 0 test "$(ab A.Can)" = "can "
check "ab-needed: new uncovered tag skips" 0 test "$(ab A.New)" = "skip: 1 changed tag(s), none in any entry's coverage (unwired or not replayed) "
check "ab-needed: uncovered tag present at base = ALL" 0 test "$(ab A.Uninstr)" = "can e1 "
check "ab-needed: no tags skips" 0 test "$(ab '')" = "skip: the diff reaches no port fn the replay runs (tests, tooling, other binaries) "
check "ab-needed: skip exits 3" 3 env STUB=A.New PORTTAGS="$d/pt" bash -c "cd '$d' && tools/ab-needed.sh $cb HEAD"

exit $bad
