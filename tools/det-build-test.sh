# det-build.sh and its callers (sourced by wave-tools-test.sh: $wt, $d, check): the physx child of det entries.
# A stub cargo writes <target-dir or target>/sim/replay = "physx" with --features, else "plain"; DB_FAIL=1 fails the physx build.
db=$d/detb
rm -rf "${db:?}" "$d/rf-bisect" "$d/rf-bisect2" && mkdir -p "$db/tools" "$db/crates/a" "$db/data/regress" "$db/stub" || exit 2
cp "$wt/tools/det-build.sh" "$wt/tools/replay-at.sh" "$wt/tools/steam-lib.sh" "$wt/tools/rm-out.sh" "$db/tools/"
printf '#!/usr/bin/env bash\nshift\nexec "$@"\n' >"$db/tools/locked.sh"
cat >"$db/stub/cargo" <<'EOF'
#!/usr/bin/env bash
echo "cargo $*" >>"$DB_CALLS"
v=plain; [[ " $* " == *" --features rsf-server/physx "* ]] && { [ -n "${DB_FAIL:-}" ] && exit 101; v=physx; }
t=target; a=" $* "; [[ $a == *" --target-dir "* ]] && { t=${a#* --target-dir }; t=${t%% *}; }
mkdir -p "$t/sim" && printf '#!/bin/sh\necho %s\n' "$v" >"$t/sim/replay" && chmod +x "$t/sim/replay"
EOF
chmod +x "$db/tools/locked.sh" "$db/stub/cargo"
export DB_CALLS=$db/calls
dbr() { : >"$DB_CALLS"; (cd "$db" && env PATH="$db/stub:$PATH" "$@" tools/det-build.sh "$db" "$db/bin/replay"); }
mkdir -p "$db/bin"
echo 'from_mark = "a"' >"$db/data/regress/w.toml"
check "det-build: no det entries: builds nothing" 0 dbr
check "det-build: ... no cargo call, no child" 0 test ! -s "$DB_CALLS" -a ! -e "$db/bin/replay-physx"
printf '[replay.det]\nframes = 10\n' >"$db/data/regress/d.toml"
check "det-build: det entries: builds the child" 0 dbr
check "det-build: ... <bin>-physx is the physx build" 0 test "$("$db/bin/replay-physx")" = physx
check "det-build: ... one cargo call, the physx one into target/physx" 0 test "$(wc -l <"$DB_CALLS")$(grep -c -- '--target-dir .*/target/physx .*--features rsf-server/physx' "$DB_CALLS")" = 11
check "det-build: ... target/sim/replay untouched" 0 test ! -e "$db/target/sim/replay"
check "det-build: a failed physx build exits 1" 1 dbr DB_FAIL=1
check "det-build: ... leaves <bin>-physx.failed, no stale child" 0 test -s "$db/bin/replay-physx.failed" -a ! -e "$db/bin/replay-physx"
check "det-build: ... the plain binary isn't touched" 0 test ! -e "$db/target/sim/replay"
check "det-build: a later success clears .failed" 0 dbr
check "det-build: ... gone" 0 test ! -e "$db/bin/replay-physx.failed" -a -x "$db/bin/replay-physx"
# a checkout whose replay carries physx (tools/replay/Cargo.toml): the child is a copy of its target/sim/replay
mkdir -p "$db/tools/replay" "$db/target/sim"
echo 'rsf-server = { path = "../../crates/rsf-server", default-features = false, features = ["physx"] }' >"$db/tools/replay/Cargo.toml"
printf '#!/bin/sh\necho onebin\n' >"$db/target/sim/replay" && chmod +x "$db/target/sim/replay"
check "det-build: replay with physx: copies" 0 dbr
check "det-build: ... the child is target/sim/replay, no cargo call" 0 test "$("$db/bin/replay-physx")$(wc -c <"$DB_CALLS")" = onebin0
rm "$db/target/sim/replay"
check "det-build: ... no target/sim/replay fails" 1 dbr
check "det-build: ... leaves .failed, no child" 0 test -s "$db/bin/replay-physx.failed" -a ! -e "$db/bin/replay-physx"
rm -r "$db/tools/replay" "$db/target"
# replay-at: a commit with det entries archives replay-physx; an archive without one isn't reused for it
dg() { git -C "$db" "$@"; }
dg init -q -b master && dg config user.email t@t && dg config user.name t
rm -rf "${db:?}/bin" "$db/target" && mkdir -p "$db/out" && printf 'out\ntarget\nbin\nstub\ncalls\n' >"$db/.gitignore"
echo 'x' >"$db/crates/a/lib.rs"; rm "$db/data/regress/d.toml"
dg add -A && dg commit -q -m plain && s0=$(dg rev-parse HEAD)
dra() { (cd "$db" && env PATH="$db/stub:$PATH" tools/replay-at.sh "$1" 2>&1); }
dra "$s0" >/dev/null
check "replay-at: no det entries: no replay-physx" 0 test -x "$db/out/bin/$s0/replay" -a ! -e "$db/out/bin/$s0/replay-physx"
printf '[replay.det]\nframes = 10\n' >"$db/data/regress/d.toml"
dg add -A && dg commit -q -m det && s1=$(dg rev-parse HEAD)
dra "$s1" >/dev/null
check "replay-at: det entries: the ancestor's archive without replay-physx isn't reused" 0 test -x "$db/out/bin/$s1/replay"
check "replay-at: ... replay-physx archived beside it" 0 test "$("$db/out/bin/$s1/replay-physx")" = physx
check "replay-at: ... replay is the plain build" 0 test "$("$db/out/bin/$s1/replay")" = plain
: >"$DB_CALLS"; (cd "$db" && env PATH="$db/stub:$PATH" REPLAY_AT_FEATURES=rsf-server/physx tools/replay-at.sh "$s1" >/dev/null 2>&1)
check "replay-at: a physx key with det entries builds no det child (its replay is one)" 0 \
  test -x "$db/out/bin/$s1+rsf-server_physx/replay" -a ! -e "$db/out/bin/$s1+rsf-server_physx/replay-physx"
check "replay-at: ... one cargo call" 0 test "$(wc -l <"$DB_CALLS")" = 1
# the callers: after their replay build, outside its lock
check "det-build: merge-wave calls it" 0 grep -q '^tools/det-build.sh "$PWD" "$bin"' "$wt/tools/merge-wave.sh"
check "det-build: fixgate calls it" 0 grep -q 'tools/det-build.sh "$PWD" "$bin"' "$wt/tools/fixgate.sh"
check "det-build: ab-bytes pins <bin>-physx" 0 grep -q '"$pin/$s-physx"' "$wt/tools/ab-bytes.sh"
check "det-build: bin-archive archives replay-physx" 0 grep -q 'replay-physx' "$wt/tools/bin-archive.sh"
