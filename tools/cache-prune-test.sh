#!/usr/bin/env bash
# tools/cache-prune.sh on a toy work dir + cache (real `cargo metadata`, toy git worktrees); sourced by
# tools/wave-tools-test.sh (needs its $wt, $d, check). Nothing outside $d is read or deleted (~5 s).
k=$d-cacheprune
rm -rf "${k:?}" && mkdir -p "$k/work" "$k/cache" || exit 2
ws() { # ws <dir>: a cargo workspace committed there
  mkdir -p "$1/src" && printf '[package]\nname = "t"\nversion = "0.1.0"\nedition = "2021"\n[workspace]\n' >"$1/Cargo.toml" && : >"$1/src/lib.rs"
}
git init -q --bare -b master "$k/origin.git"
m=$k/work/main
git init -q -b master "$m" && git -C "$m" config user.email t@t && git -C "$m" config user.name t
ws "$m" && git -C "$m" add -A && git -C "$m" commit -q -m base && git -C "$m" remote add origin "$k/origin.git" && git -C "$m" push -q origin master
git -C "$m" fetch -q origin
for w in landed active gone rf-slot-a; do git -C "$m" worktree add -q -b "b-$w" "$k/work/$w" origin/master; done
for w in active gone; do echo x >"$k/work/$w/x" && git -C "$k/work/$w" add x && git -C "$k/work/$w" commit -q -m x; done
git -C "$k/work/active" push -q origin b-active && git -C "$m" fetch -q origin
kbd=${CARGO_BUILD_BUILD_DIR-}
export CARGO_BUILD_BUILD_DIR="$k/cache/{workspace-path-hash}"
bd() { (cd "$k/work/$1" && cargo metadata -q --offline --format-version 1 --no-deps | grep -o '"build_directory":"[^"]*"' | cut -d'"' -f4); }
# old <dir> <hours>: a build dir last touched that long ago
old() { mkdir -p "$1/sim/deps" && head -c 2048 /dev/zero >"$1/sim/deps/f" && find "$1" -maxdepth 2 -type d -exec touch -d "$2 hours ago" {} +; }
declare -A B=()
for w in main landed active gone rf-slot-a; do B[$w]=$(bd "$w"); old "${B[$w]}" 48; done
old "$k/cache/aa/0rphan0ld" 48; old "$k/cache/ab/0rphannew" 2; old "$k/cache/ac/0rphanheld" 48
(exec 9<"$k/cache/ac/0rphanheld/sim/deps/f"; exec sleep 30) & kh=$!
# the toy's disk free is pinned (the scratch disk's own may be under min-free)
cpr() { CACHE_PRUNE_AVAIL_MB=${CACHE_PRUNE_AVAIL_MB:-999999} CACHE_PRUNE_ROOT=$k/cache CACHE_PRUNE_WORK=$k/work "$wt/tools/cache-prune.sh" -v "$@" 2>&1; }
cpr >"$k/dry"
pl() { awk -v p="$1" '$1 == "pass" && $2 == p { print $7 }' "$2" | sort | paste -sd' '; }
check "cache-prune: pass 1 is the old orphan only (not one touched 2 h ago, not one a process holds)" 0 test "$(pl 1 "$k/dry")" = "$k/cache/aa/0rphan0ld"
check "cache-prune: pass 2 is the landed and the gone-from-origin worktrees' dirs" 0 \
  test "$(pl 2 "$k/dry")" = "$(printf '%s\n' "${B[landed]}" "${B[gone]}" | sort | paste -sd' ')"
check "cache-prune: no pass 3 while the disk has min-free" 0 test "$(pl 3 "$k/dry")" = ""
check "cache-prune: a dry run deletes nothing" 0 test -d "$k/cache/aa/0rphan0ld" -a -d "${B[landed]}"
CACHE_PRUNE_AVAIL_MB=0 cpr --min-free 1 >"$k/low"
check "cache-prune: under min-free, pass 3 takes the rest untouched 6 h: active, never the slot or main checkout" 0 \
  test "$(pl 3 "$k/low")" = "${B[active]}"
cpr --apply >"$k/apply"
check "cache-prune: --apply deletes the plan" 0 \
  bash -c "! test -e '$k/cache/aa/0rphan0ld' && ! test -e '${B[landed]}' && ! test -e '${B[gone]}' && test -d '${B[active]}' -a -d '${B[rf-slot-a]}' -a -d '${B[main]}' -a -d '$k/cache/ab/0rphannew' -a -d '$k/cache/ac/0rphanheld'"
check "cache-prune: ... and prints freed and remaining GB" 0 grep -qE '^freed [0-9]+ GB; remaining [0-9]+ GB$' "$k/apply"
kill "$kh" 2>/dev/null; wait "$kh" 2>/dev/null
if [ -n "$kbd" ]; then export CARGO_BUILD_BUILD_DIR=$kbd; else unset CARGO_BUILD_BUILD_DIR; fi
rm -rf "${k:?}"
