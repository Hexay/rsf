#!/usr/bin/env bash
# Script tests for the wave tooling (tools/docs-only.sh, …) on a toy repo; no build, lock or out/ touched.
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

exit $bad
