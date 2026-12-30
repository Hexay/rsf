#!/usr/bin/env bash
# Tests of the gate and build scripts under tools/ (and every *-test.sh sourced below) on toy repos with stub
# porttags, cargo and locked.sh; no real build, lock or out/ touched (~10 min).
# usage: tools/script-tests.sh <scratch dir>   (prints `ok|FAIL <case>`, exit 1 on any FAIL)
set -u
wt=$(cd "$(dirname "$0")/.." && pwd)
[ $# = 1 ] || { sed -n '4p' "$0" >&2; exit 2; }
mkdir -p "$1" || exit 2
d=$(cd "$1" && pwd)/toy
rm -rf "${d:?}" && mkdir -p "$d" || exit 2
# a toy without its own .git must not resolve to the checkout the scratch dir is in
export GIT_CEILING_DIRECTORIES=${d%/toy}
# a toy's disk-guard once dropped the real caches: its scratch dir was on a tmpfs with 11 GB free (2026-12-28)
export RSF_CARGO_CACHE=$d-cache
[ "$(df -P -BG "$d" | awk 'NR == 2 {print $4 + 0}')" -ge 20 ] || { echo "$d: needs 20 GB free for the disk guard's cases" >&2; exit 2; }
bad=0
check() { # check <case> <want rc> <cmd…>
  local name=$1 want=$2 rc out; shift 2
  out=$("$@" 2>&1); rc=$?
  if [ "$rc" = "$want" ]; then echo "ok   $name"; else echo "FAIL $name: rc $rc want $want: ${out:0:200}"; bad=1; fi
}
# a script run directly needs its mode bit in git (bin-archive.sh at 100644 once skipped every archive): a shebang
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
check "ab-needed: ALL says the nightly runs the rest" 0 grep -q 'the nightly runs the rest' <(abw all)
check "ab-needed: uncovered tag present at base = ALL: 10 tripwire, no picks" 0 test "$(ab A.Uninstr | wc -w)" = 10
mkdir -p "$d/out/nightly/20990101-000000" && echo '{"entries":2,"hits":["A.Old"]}' >"$d/out/nightly/20990101-000000/coverage.json"
git -C "$d" rev-list --max-parents=0 HEAD >"$d/out/nightly/20990101-000000/head"
check "ab-needed: uncovered tag instrumented after the last nightly's coverage = ALL" 0 grep -q '^ab-needed: ALL: A.Uninstr is in the code' <(abw A.Uninstr)
rm -f "$d"/data/regress/t{01,02,03,04,05,06,07,08,09,10,11,12}.toml
check "ab-needed: covered tag" 0 test "$(ab A.Old)" = "e1 "
check "ab-needed: a canary covering a changed tag" 0 test "$(ab A.Can)" = "can "
check "ab-needed: new uncovered tag skips" 0 test "$(ab A.New)" = "skip: 1 changed tag(s), none in any entry's coverage (unwired or not replayed) "
echo "$cb" >"$d/out/nightly/20990101-000000/head"
check "ab-needed: uncovered tag already in the last nightly's code = not replayed" 0 test "$(ab A.Uninstr)" = "skip: 1 changed tag(s), none in any entry's coverage (unwired or not replayed) "
rm -rf "${d:?}/out/nightly"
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
# a scratch dir inside a checkout: the real cargo names that checkout's build dir, which can hold the lib
printf '#!/bin/sh\nexit 1\n' >"$fr/cargo"; chmod +x "$fr/cargo"
echo 'pub fn k() {}' >>"$d/crates/a/src/lib.rs"; r=$(commit r4)
check "replay-at: links libsteam but the build has none: fails" 1 rax PATH="$fr:$PATH" RA_SLEEP=0
check "replay-at: ... and leaves no out/bin/<sha> dir" 0 test ! -e "$d/out/bin/$r"
check "replay-at: links libsteam: the lib is archived beside it" 0 rax PATH="$fr:$PATH" RA_SLEEP=0 RA_SO=1
check "replay-at: ... lib present" 0 test -e "$d/out/bin/$r/libsteam_api.so"
# bin-prune: past --keep the oldest go, except a recent landed tip, one a live process names, one hardlinked
cp "$wt/tools/bin-prune.sh" "$wt/tools/rm-out.sh" "$d/tools/"
rm -rf "${d:?}/out/bin"
fr=$d/out/fastgate/runs
for i in $(seq 10 29); do mkdir -p "$d/out/bin/c$i"; echo x >"$d/out/bin/c$i/replay"; echo "{\"archived\":$i}" >"$d/out/bin/c$i/build.json"; done
mkdir -p "$fr/20261203-000000" "$fr/20261202-000000"
echo c11 >"$fr/20261203-000000/head"; echo c10 >"$fr/20261202-000000/head"
ln "$d/out/bin/c13/replay" "$d/pin13"
bash -c 'sleep 60; :' _ "out/bin/c12/replay" & sp=$!
(cd "$d" && tools/bin-prune.sh --keep 15 --heads 1) >"$d/bp.txt" 2>&1
kill "$sp" 2>/dev/null
check "bin-prune: oldest unreferenced go, newest --keep stay" 0 test "$(ls "$d/out/bin" | tr '\n' ' ')" = "c11 c12 c13 c15 c16 c17 c18 c19 c20 c21 c22 c23 c24 c25 c26 c27 c28 c29 "
check "bin-prune: kept a landed tip, a process's argv, a hardlink; a tip past --heads not" 0 test \
  "$(grep -c '^kept c11: one of the last 1 landed tips\|^kept c12: named\|^kept c13: hardlinked' "$d/bp.txt")$(grep -c '^prune c1[04]$' "$d/bp.txt")" = 32
check "bin-prune: deletes logged by rm-out.sh" 0 grep -q "out/bin/c14 " "$d/out/.deletes.log"
# grace: past --keep, one replay-at just handed out (.used) or one just archived stays; an old one goes
echo "{\"archived\":$(date +%s)}" >"$d/out/bin/c15/build.json"
touch "$d/out/bin/c16/.used"; touch -d '3 hours ago' "$d/out/bin/c17/.used"
# botfarm archive's fractional seconds (2914c2548 was pruned on one, 2026-12-03)
echo "{\"archived\":$(date +%s).590311}" >"$d/out/bin/c18/build.json"
(cd "$d" && tools/bin-prune.sh --keep 0 --heads 0 --dry) >"$d/bp.txt" 2>&1
check "bin-prune: archived or handed out within --grace: kept" 0 test "$(grep -c '^kept c1[568]: archived or handed out' "$d/bp.txt")" = 3
check "bin-prune: handed out 3 h ago: pruned" 0 grep -qx 'prune c17' "$d/bp.txt"
check "bin-prune: a fractional stamp parses (no arithmetic error)" 1 grep -q 'arithmetic\|syntax error' "$d/bp.txt"
echo '{"archived":"soon"}' >"$d/out/bin/c19/build.json"
(cd "$d" && tools/bin-prune.sh --keep 0 --heads 0 --dry) >"$d/bp.txt" 2>&1
check "bin-prune: an unparsable stamp keeps the archive" 0 grep -q '^kept c19: ' "$d/bp.txt"
echo '{"archived":19}' >"$d/out/bin/c19/build.json"
# bin-archive: its exit says whether out/bin/<commit> exists; a failing prune is not swallowed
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
# the gate's ratchet commit (data/regress only) on top of the built merge: out/bin/<ratchet> links to the merge's archive,
# bin-prune keeps that archive as the landed tip's and drops the link once the archive is gone
rm -rf "${d:?}/out/bin" "$fr"
printf '#!/bin/sh\necho "{\\"commit\\":\\"$COMMIT\\",\\"dirty\\":false}"\n' >"$d/rep" && chmod +x "$d/rep"
echo m >"$d/crates/a/src/built.rs"; bm=$(commit built-merge)
mkdir -p "$d/data/regress" && echo 'max_x = 1' >"$d/data/regress/rt.toml"; bh=$(commit ratchet)
(cd "$d" && COMMIT=$bm tools/bin-archive.sh rep) >/dev/null 2>&1
check "bin-archive: a ratchet HEAD links to the merge's archive" 0 test "$(readlink "$d/out/bin/$bh")" = "$bm"
check "bin-archive: ... and out/bin/<ratchet>/replay is the archive" 0 cmp -s "$d/out/bin/$bh/replay" "$d/out/bin/$bm/replay"
check "replay-at: the ratchet sha resolves through the link" 0 test "$(ra "$bh")" = "out/bin/$bh/replay"
mkdir -p "$fr/20261208-000000" && echo "$bh" >"$fr/20261208-000000/head"
echo '{"archived":1}' >"$d/out/bin/$bm/build.json"; rm -f "$d/out/bin/$bm/.used"
(cd "$d" && tools/bin-prune.sh --keep 0 --heads 1 --dry) >"$d/bp.txt" 2>&1
check "bin-prune: a ratchet head's linked archive is kept as a landed tip" 0 grep -q "^kept $bm: one of the last 1 landed tips" "$d/bp.txt"
check "bin-prune: the link itself is not an archive entry" 1 grep -q "$bh" "$d/bp.txt"
rm -rf "${d:?}/out/bin/$bm"
(cd "$d" && tools/bin-prune.sh --keep 0 --heads 1) >"$d/bp.txt" 2>&1
check "bin-prune: a dangling head link is removed" 0 test ! -L "$d/out/bin/$bh"
echo n >>"$d/crates/a/src/built.rs"; bc=$(commit code-on-top)
(cd "$d" && COMMIT=$bh tools/bin-archive.sh rep) >/dev/null 2>&1
check "bin-archive: no link when HEAD's binary inputs differ" 0 test ! -e "$d/out/bin/$bc"
g rm -q data/regress/rt.toml crates/a/src/built.rs && commit bin-cleanup >/dev/null
rm -rf "${d:?}/out/bin" "$fr" "$d/pin13" "$d/rep"

for t in ab-bytes landing; do check "tools: $t-test.sh parses" 0 bash -n "$wt/tools/$t-test.sh"; done
. "$wt/tools/ab-bytes-test.sh"
. "$wt/tools/landing-test.sh"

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
check "prepush: a code push needs no trailer" 0 bash -c "cd '$p' && CARGO_NET_OFFLINE=true tools/prepush.sh --dry >/dev/null 2>&1"
{ printf 'two\n\n'; yes 'a long merge message line, past the 64 KB pipe buffer' | head -n 4000; } >"$p.msg"
gp commit -q --amend -F "$p.msg"
gp commit -q --allow-empty -m $'skip\n\nVector-Skip: A.B: toy'
check "prepush: a trailer on the tip of a >64 KB log passes (no SIGPIPE under pipefail)" 0 bash -c "cd '$p' && for i in 1 2 3 4 5; do CARGO_NET_OFFLINE=true tools/prepush.sh --dry >/dev/null 2>&1 || exit 1; done"
gp reset -q --hard HEAD~1
gp commit -q --amend -m $'two'
pp() { (cd "$p" && CARGO_NET_OFFLINE=true tools/prepush.sh --dry 2>/dev/null | grep '^packages:'); }
check "prepush: two crates touched, one non-gate: both plus dependents, and porttags" 0 test "$(pp)" = "packages: porttags rsf-farm rsf-physics rsf-server rsf-unity "
gp reset -q --hard origin/master && echo r >"$p/crates/rsf-farm/README.md" && gp add -A && gp commit -q -m readme
check "prepush: a crate's .md only checks nothing" 0 test "$(pp)" = "packages: none "
# porttags' tests read other crates' sources and data/ as files (wave 37: a replay-only push skipped them)
gp reset -q --hard origin/master && mkdir -p "$p/data" && echo x >"$p/data/replay-unread.txt" && gp add -A && gp commit -q -m $'data'
check "prepush: a data/-only change runs porttags' tests" 0 test "$(pp)" = "packages: porttags "
gp reset -q --hard origin/master && echo 'pub fn g() {}' >>"$p/crates/rsf-farm/src/lib.rs" && gp add -A && gp commit -q -m $'farm'
check "prepush: a crate porttags doesn't depend on still runs porttags' tests" 0 test "$(pp)" = "packages: porttags rsf-farm "
gp reset -q --hard origin/master
# the cargo stage runs inside one build hold on the touched set (a comment once swallowed the locked.sh line)
printf '#!/usr/bin/env bash\necho "$1|$PKGS|$RBUILD_PREFER|$RBUILD_REMOTE_AHEAD|$LOCK_REMOTE_OK|$LOCK_PUSH|$*" >"$PP_LOG"; echo "nobins=$FIXGATE_NO_BINS" >"$PP_LOG.nb"\n' >"$p/tools/locked.sh"
mkdir -p "$p/target/sim" && printf '#!/bin/sh\necho "%s/target/sim/porttags"\n' "$p" >"$p/tools/porttags-build.sh"
printf '#!/bin/sh\n[ "$1" = "$PT_FAIL" ] && { echo "lacks #[hit]"; exit 1; }\nexit 0\n' >"$p/target/sim/porttags"
chmod +x "$p/tools/locked.sh" "$p/tools/porttags-build.sh" "$p/target/sim/porttags"
cp "$wt/tools/clampcheck.py" "$p/tools/"
echo 'pub fn h() {}' >>"$p/crates/rsf-farm/src/lib.rs" && gp add -A && gp commit -q -m $'farm'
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
gp add tools Cargo.lock && gp commit -q -m $'stubs' && rm -rf "${p:?}/out/prepush-pass"
check "prepush: (toy) the cached paths are clean" 0 test -z "$(gp status --porcelain -- crates tools data Cargo.lock Cargo.toml)"
ppc
check "prepush: a clean tree's PASS leaves its marker" 0 test "$(ls "$p/out/prepush-pass" | wc -l)$([ -e "$p.lk" ] && echo held)" = 1held
gp commit -q --allow-empty -m $'handover'
ppc
check "prepush: a message-only commit skips the cargo hold" 0 bash -c "[ ! -e '$p.lk' ] && grep -q 'already passed' '$p.pp' && tail -n 1 '$p.pp' | grep -qx 'prepush PASS'"
check "prepush: ... and still runs the cheap checks" 0 grep -q '^porttags lint + pins + tests ok' "$p.pp"
mkdir -p "$p/data" && echo y >>"$p/data/replay-unread.txt" && gp add -A data && gp commit -q -m $'data'
ppc
check "prepush: a data-only commit runs the hold (tests read data/ as files)" 0 test -e "$p.lk"
ppc
PREPUSH_FRESH=1 ppc
check "prepush: PREPUSH_FRESH=1 runs it anyway" 0 test -e "$p.lk"
echo 'pub fn m() {}' >>"$p/crates/rsf-farm/src/lib.rs"
ppc
check "prepush: a dirty tree runs the hold" 0 test -e "$p.lk"
check "prepush: ... and leaves no marker" 0 test "$(ls "$p/out/prepush-pass" | wc -l)" = 2
gp add -A crates && gp commit -q -m $'farm m'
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
check "fixgate --cargo: (gate) with rsf-server, no physx,steam clippy" 1 grep -q 'features physx,steam' "$p.fg"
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
check "fixgate --cargo: clippy level 2 (gate) force-warns floatcast's lint, as prepush does" 0 grep -q -- '-D warnings --force-warn clippy::cast_possible_truncation' "$p.fg"
check "fixgate --cargo: ... and floatcast reads that clippy log" 0 grep -q '^floatcast: 0 unmarked' "$p/out/fg/floatcast.txt"
check "fixgate --cargo: clippy level 2 (gate) keeps it after the tests" 0 bash -c "head -n 1 '$p.fg' | grep -q '^build ' && tail -n 1 '$p.fg' | grep -q '^clippy '"
rm -f "$p.fgl"; (cd "$p" && PREPUSH_LOG=$p.fgl PREPUSH_REQ=$(($(date +%s) - 5)) FG_REC=$p.fg PKGS='-p rsf-farm ' CARGO_NET_OFFLINE=true tools/fixgate.sh --cargo out/fg 1 >/dev/null 2>&1)
check "fixgate --cargo: PREPUSH_LOG gets lock-wait, then each stage, clippy first" 0 \
  bash -c "awk '{ print \$3 }' '$p.fgl' | head -n 4 | tr '\n' ' ' | grep -qx 'lock-wait clippy floatcast build ' && awk '\$3 == \"lock-wait\" { exit !(\$5 >= 5) }' '$p.fgl'"
fg ''
check "fixgate --cargo: the default (gate) set runs no physx,steam clippy" 1 grep -q 'features physx,steam' "$p.fg"
check "fixgate: its own (gate) run defaults to clippy level 2" 0 grep -qx 'regress=1 clippy=2' "$p/tools/fixgate.sh"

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
# gate priority: a live .merge-pending mark grants agents one local build slot, or WAVE_PENDING_SLOTS; the gate itself
# (LOCK_PRIO) always gets one
bl() { (cd "$m" && REMOTE_SLOTS=0 LOCK_REPORT_S=3600 tools/locked.sh build true); }
mkdir -p "$m/out/regress" && : >"$m/out/regress/.merge-pending.$$"
check "locked.sh build: a pending gate grants an agent one slot" 0 timeout 30 bash -c "$(declare -f bl); m=$m; bl"
check "locked.sh build: ... with WAVE_PENDING_SLOTS=0 none (124)" 124 timeout 3 env WAVE_PENDING_SLOTS=0 bash -c "$(declare -f bl); m=$m; bl"
check "locked.sh build: ... the gate's own request still gets one" 0 timeout 30 env WAVE_PENDING_SLOTS=0 LOCK_PRIO=1 bash -c "$(declare -f bl); m=$m; bl"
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
export DF_MARK=$m/out/area/old-runs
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
dg_30() { dg 20 20 30 && test ! -e "$DF_MARK"; }
check "disk guard: a 30G threshold prunes at 20G" 0 dg_30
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
check "disk guard: locked.sh calls it with 15" 0 grep -q '/tools/disk-guard.sh" 15 || exit' "$wt/tools/locked.sh"

# a syntax error ends a sourced file early with no FAIL line (gate-class-test.sh, 2026-12-04)
for t in out-guard remote-build lock-order gate-class mem-admit trailers ship prove fastgate slot-lane det-build det-repin cache-prune replay-inputs; do check "tools: $t-test.sh parses" 0 bash -n "$wt/tools/$t-test.sh"; done
. "$wt/tools/out-guard-test.sh"
. "$wt/tools/remote-build-test.sh"
. "$wt/tools/lock-order-test.sh"
. "$wt/tools/gate-class-test.sh"
. "$wt/tools/mem-admit-test.sh"
. "$wt/tools/trailers-test.sh"
. "$wt/tools/ship-test.sh"
. "$wt/tools/prove-test.sh"
. "$wt/tools/fastgate-test.sh"
. "$wt/tools/slot-lane-test.sh"
. "$wt/tools/det-build-test.sh"
. "$wt/tools/det-repin-test.sh"
. "$wt/tools/cache-prune-test.sh"
. "$wt/tools/replay-inputs-test.sh"
check "truth-install: tools/truth-install-test.sh" 0 "$wt/tools/truth-install-test.sh"
exit $bad
