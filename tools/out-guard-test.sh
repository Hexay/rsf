#!/usr/bin/env bash
# tools/rm-out.sh refusals and tools/out-census.sh on a toy checkout + worktree; sourced by tools/wave-tools-test.sh
# (needs its $wt, $d, check). No real out/ touched.
o=$d-guard
rm -rf "${o:?}" "$o"-wt "$o"-link && mkdir -p "$o/tools" "$o/out/regress/e/last-w-1" "$o/out/area/x" || exit 2
cp "$wt/tools/rm-out.sh" "$wt/tools/out-census.sh" "$o/tools/"
git -C "$o" init -q -b master && git -C "$o" config user.email t@t && git -C "$o" config user.name t
echo /out >"$o/.gitignore" && git -C "$o" add -A && git -C "$o" commit -q -m base
git -C "$o" worktree add -q --detach "$o-wt" && ln -s "$o/out" "$o-wt/out"
: >"$o/out/regress/e/last-w-1.log"
ln -s "$o/out/regress/e" "$o-link"
ro() { "$o-wt/tools/rm-out.sh" "$@"; }
check "rm-out: the shared out refused (3)" 3 ro "$o-wt/out/."
check "rm-out: an ancestor of the shared out refused" 3 ro "$o"
check "rm-out: a direct child (through a worktree's out link) refused" 3 ro "$o-wt/out/area"
check "rm-out: a regress entry refused" 3 ro "$o/out/regress/e"
check "rm-out: a trailing slash through a symlink refused" 3 ro "$o-link/"
check "rm-out: a worktree's out link with a trailing slash refused" 3 ro "$o-wt/out/"
check "rm-out: nothing refused was deleted" 0 test -d "$o/out/area/x" -a -d "$o/out/regress/e/last-w-1"
check "rm-out: the refusal says why and how to override" 0 grep -q 'a direct child of the shared out; name it with --target' <(ro "$o/out/area" 2>&1)
check "rm-out: a run dir and its log go" 0 ro "$o-wt/out/regress/e/last-w-1" "$o-wt/out/regress/e/last-w-1.log"
check "rm-out: the run dir is gone, its entry stays" 0 test ! -e "$o/out/regress/e/last-w-1" -a -d "$o/out/regress/e"
check "rm-out: each delete is logged with its resolved path" 0 grep -q " $o/out/regress/e/last-w-1 " "$o/out/.deletes.log"
mkdir -p "$o/out/regress/e/last-w-2"
check "rm-out: one refused path doesn't stop the rest (3)" 3 ro "$o/out/area" "$o/out/regress/e/last-w-2"
check "rm-out: ... which were deleted" 0 test ! -e "$o/out/regress/e/last-w-2" -a -d "$o/out/area"
check "rm-out: a link itself goes, its target stays" 0 sh -c '"$3" "$1" && test ! -L "$1" -a -d "$2"' _ "$o-link" "$o/out/regress/e" "$o/tools/rm-out.sh"
check "rm-out: an explicit --target deletes a direct child" 0 ro --target "$o/out/area" "$o-wt/out/area"
check "rm-out: ... and it is gone" 0 test ! -e "$o/out/area"
mkdir -p "$o/out/area2"
rmsrc() { (. "$o/tools/rm-out.sh" && rm_out "$@"); }
check "rm-out: sourced rm_out refuses the same" 3 rmsrc "$o/out/area2"
# census: top-level names with birth times; a vanished dir and a new one land in changes.log
oc() { CENSUS_S=0 "$o/tools/out-census.sh" "$o/out"; }
oc; check "census: now.txt lists the top level" 0 grep -q '^area2 [0-9]' "$o/out/.census/now.txt"
rmdir "$o/out/area2"; mkdir "$o/out/fresh"; oc
check "census: a vanished dir is logged" 0 grep -qE ' - area2 [0-9]+$' "$o/out/.census/changes.log"
check "census: a new dir is logged" 0 grep -qE ' \+ fresh [0-9]+$' "$o/out/.census/changes.log"
check "census: within CENSUS_S nothing is rescanned" 0 sh -c 'rmdir "$1/fresh"; CENSUS_S=300 "$2" "$1"; grep -q "^fresh " "$1/.census/now.txt"' _ "$o/out" "$o/tools/out-census.sh"
