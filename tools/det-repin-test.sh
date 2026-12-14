# tools/det-repin.sh on a toy origin + root with stub worktree-add/locked/cargo/det-build/ship and a stub replay whose
# pin-det writes the toml and whose regress run prints the summary. Sourced by tools/script-tests.sh ($d, $wt, check).
r=$d-repin
rm -rf "${r:?}" && mkdir -p "$r/stub" || exit 2
git init -q --bare "$r/origin.git" && git clone -q "$r/origin.git" "$r/root" 2>/dev/null
rg_() { git -C "$r/root" "$@"; }
rg_ config user.email t@t && rg_ config user.name t
mkdir -p "$r/root/tools" "$r/root/data/regress" && cp "$wt/tools/det-repin.sh" "$r/root/tools/"
printf 'out\ntarget\nrepin-build.txt\nrepin-fillcheck.txt\n' >"$r/root/.gitignore"
cat >"$r/root/tools/worktree-add.sh" <<'EOF'
#!/bin/sh
p=$1; shift; git worktree add -q "$p" "$@" && ln -s "$(pwd)/out" "$p/out"
EOF
printf '#!/bin/sh\nshift\nexec "$@"\n' >"$r/root/tools/locked.sh"
printf '#!/bin/sh\nexit 0\n' >"$r/root/tools/det-build.sh"
cat >"$r/root/tools/ship.sh" <<'EOF'
#!/bin/sh
[ "$1" = --dry ] && { echo "t SHIP-DRY x"; exit 0; }
[ -n "$SHIP_FAIL" ] && { echo "t SHIP-STOP x prepush"; exit 1; }
echo "t SHIP x pushed"
EOF
cat >"$r/stub/cargo" <<'EOF'
#!/bin/sh
mkdir -p target/sim && cat >target/sim/replay <<'R'
#!/bin/bash
case "$1 $2" in
  "regress pin-det") [ "$4" = "$PIN_FAIL" ] && exit 1
    printf '[replay.det]\nframes = 1\nmap = "w.map"\narea = "%s"\n# from %s\n' "${10}" "$3" >data/regress/$4.toml; echo "pinned $4" ;;
  "regress run") shift 2; n=$#; f=${REG_FAIL:-0} e=0
    # REG_ERR=<entry>: errors on the first run (REG_ERR_ALWAYS: every run); REG_FAIL=<n>: n FAIL lines
    for x in "$@"; do [ "$x" = "${REG_ERR:-}" ] && { [ -e err.once ] && [ -z "${REG_ERR_ALWAYS:-}" ] || { echo "ERROR   $x timed out"; e=1; touch err.once; }; }; done
    for ((i = 0; i < f; i++)); do echo "FAIL    x"; done
    echo "regress: $((n - f - e)) pass, $f fail, 0 missing/changed, $e error of $n in 1s" ;;
esac
R
chmod +x target/sim/replay
EOF
printf '#!/bin/sh\n[ -n "$FILL_FAIL" ] && { echo "c: 2 outcome-changing, 0 drift"; exit 1; }\necho "c: 0 outcome-changing, 0 drift"\n' >"$r/root/tools/fillcheck-all.sh"
chmod +x "$r/root/tools/"*.sh "$r/stub/cargo"
for e in det-a det-q-b; do printf '[replay.det]\nframes = 1\nmap = "w.map"\narea = "x"\n' >"$r/root/data/regress/$e.toml"; done
echo 'from_mark = "m"' >"$r/root/data/regress/win.toml"
rg_ add -A && rg_ commit -q -m base && rg_ push -q origin HEAD:master 2>/dev/null
rg_ branch -q fix-one && rg_ checkout -q fix-one && echo one >"$r/root/one.txt" && rg_ add -A && rg_ commit -q -m one && s1=$(rg_ rev-parse HEAD)
rg_ checkout -q master && rg_ checkout -q -b fix-clash && echo clash >"$r/root/data/regress/det-a.toml" && rg_ add -A && rg_ commit -q -m c && sc=$(rg_ rev-parse HEAD)
rg_ checkout -q master && rg_ checkout -q -b fix-two && echo two >"$r/root/data/regress/det-a.toml" && rg_ add -A && rg_ commit -q -m t && s2=$(rg_ rev-parse HEAD)
rg_ checkout -q master
O=$r/root/out
mkdir -p "$O/regress/det-a" "$O/regress/det-q-b" "$O/det/b1/a/a" "$O/det/b2/a/q-b" "$O/det/b2/a/a" "$O/det/world-q" "$O/physics/9/" "$r/stage/9"
for p in "$O/regress/det-a" "$O/det/b1/a/a"; do echo A >"$p/det.jsonl"; done
echo stale >"$O/det/b2/a/a/det.jsonl"
for p in "$O/regress/det-q-b" "$O/det/b2/a/q-b"; do echo B >"$p/det.jsonl"; echo i >"$p/det-input.bin"; done
touch "$O/det/world-q/w.sav" "$O/physics/9/lib.bin" && echo side >"$r/stage/9/lib.ppth"
printf '# t\nfix-one %s\tnote\nppth %s\n' "$s1" "$r/stage/9/lib.ppth" >"$r/list"
dr() { (cd "$r/root" && env PATH="$r/stub:$PATH" REPIN_WT_DIR="$r" REPIN_TAG="$1" "${@:2}" tools/det-repin.sh "$r/list" ${DRY:-}); }
out=$(dr t1 2>&1)
check "det-repin: merges, pins every det entry, ships" 0 grep -q '^REPIN t1 .*fix-repin-t1 .*: 2 entries' <<<"$out"
check "det-repin: ... each entry's recording is the one matching its store" 0 \
  test "$(grep -c "from $O/det/b1/a/a" "$r/rf-repin-t1/data/regress/det-a.toml")$(grep -c "from $O/det/b2/a/q-b" "$r/rf-repin-t1/data/regress/det-q-b.toml")" = 11
check "det-repin: ... the listed branch is merged, the pins committed" 0 test -f "$r/rf-repin-t1/one.txt" -a -z "$(git -C "$r/rf-repin-t1" status --porcelain)"
check "det-repin: ... entries.txt lists the det entries only" 0 test "$(tr '\n' ' ' <"$O/det/repin-t1/entries.txt")" = "det-a det-q-b "
check "det-repin: ... private physics: the shared build dir plus the listed file" 0 test -f "$O/det/repin-t1/physics/9/lib.bin" -a -f "$O/det/repin-t1/physics/9/lib.ppth" -a ! -e "$O/physics/9/lib.ppth"
check "det-repin: ... the stage's out/physics is it, regress private, the rest shared" 0 \
  test "$(readlink "$O/det/repin-t1/out/physics")" = "$O/det/repin-t1/physics" -a ! -L "$O/det/repin-t1/out/regress" -a -L "$O/det/repin-t1/out/det"
check "det-repin: ... the install line names the stage, the sidecar and its destination" 0 grep -qF "tools/regress-install.sh apply $O/det/repin-t1 \$(cat $O/det/repin-t1/entries.txt); copy $r/stage/9/lib.ppth $O/physics/9 (" <<<"$out"
check "det-repin: an existing tag is refused" 1 dr t1
printf 'fix-two %s\nfix-clash %s\n' "$s2" "$sc" >"$r/list"
out=$(dr t2 2>&1)
check "det-repin: a conflicting merge stops, naming it" 0 grep -q "^REPIN-STOP t2 .*merging fix-clash $sc conflicts" <<<"$out"
check "det-repin: ... the merge is aborted" 0 test -z "$(git -C "$r/rf-repin-t2" status --porcelain)"
printf 'fix-one %s\n' "$s1" >"$r/list"
echo C >"$O/regress/det-a/det.jsonl"
check "det-repin: an entry without a matching recording stops before building" 0 grep -q '^REPIN-STOP t3 .*no recording or world for: det-a' <<<"$(dr t3 2>&1)"
check "det-repin: ... no binary built" 0 test ! -e "$r/rf-repin-t3/target"
printf 'fix-one %s\nrecord det-a %s\n' "$s1" "$O/det/b2/a/a" >"$r/list"
check "det-repin: a record line gives that entry's source" 0 grep -q '^REPIN t4 ' <<<"$(dr t4 2>&1)"
check "det-repin: ... used" 0 grep -q "from $O/det/b2/a/a" "$r/rf-repin-t4/data/regress/det-a.toml"
printf 'fix-one %s\nrecord det-a %s\nnew det-q-n %s nn w.map\n' "$s1" "$O/det/b2/a/a" "$O/det/b2/a/q-b" >"$r/list"
out=$(dr t9 2>&1)
check "det-repin: a new line pins an entry not on the branch" 0 grep -q '^REPIN t9 .*: 3 entries' <<<"$out"
check "det-repin: ... with its area and source, listed" 0 test "$(grep -c "area = \"nn\"\|from $O/det/b2/a/q-b" "$r/rf-repin-t9/data/regress/det-q-n.toml")$(grep -c det-q-n "$O/det/repin-t9/entries.txt")" = 21
printf 'record det-a %s\nnew det-a %s x w.map\n' "$O/det/b2/a/a" "$O/det/b2/a/a" >"$r/list"
check "det-repin: a new line for an entry already on the branch stops" 0 grep -q '^REPIN-STOP t10 .*new det-a: already on the branch' <<<"$(dr t10 2>&1)"
printf 'fix-one %s\nrecord det-a %s\n' "$s1" "$O/det/b2/a/a" >"$r/list"
check "det-repin: a failed pin-det stops before regress" 0 grep -q '^REPIN-STOP t5 .*pin-det failed: det-q-b' <<<"$(dr t5 PIN_FAIL=det-q-b 2>&1)"
check "det-repin: a failing local regress stops before ship, no entries.txt" 0 grep -q '^REPIN-STOP t6 .*local regress: regress: 1 pass, 1 fail' <<<"$(dr t6 REG_FAIL=1 2>&1)"
check "det-repin: ... no entries.txt" 0 test ! -e "$O/det/repin-t6/entries.txt"
out=$(dr t11 REG_ERR=det-a 2>&1)
check "det-repin: an errored entry is retried once, alone, and passing it ships" 0 grep -q '^REPIN t11 ' <<<"$out"
check "det-repin: ... the retry ran only that entry" 0 grep -q 'retrying 1 errored: det-a$' <<<"$out"
check "det-repin: an entry erroring again stops" 0 grep -q '^REPIN-STOP t12 .*local regress retry' <<<"$(dr t12 REG_ERR=det-a REG_ERR_ALWAYS=1 2>&1)"
check "det-repin: ... the build log is in the stage, not the worktree" 0 test -e "$O/det/repin-t12/build.txt" -a ! -e "$r/rf-repin-t12/repin-build.txt"
check "det-repin: a ship stop is the repin's stop" 0 grep -q '^REPIN-STOP t7 .*ship: t SHIP-STOP' <<<"$(dr t7 SHIP_FAIL=1 2>&1)"
check "det-repin: --dry ships dry under <tag>-dry" 0 grep -q '^REPIN-DRY t8-dry ' <<<"$(DRY=--dry dr t8 2>&1)"
check "det-repin: ... its stage is repin-<tag>-dry" 0 test -s "$O/det/repin-t8-dry/entries.txt"
check "det-repin: a fill regression stops before the pins" 0 grep -q '^REPIN-STOP t13 .*fillcheck: c: 2 outcome-changing' <<<"$(dr t13 FILL_FAIL=1 2>&1)"
check "det-repin: ... no entries.txt" 0 test ! -e "$O/det/repin-t13/entries.txt"
check "det-repin: clean fills go on" 0 grep -q 'fillcheck: 1 captures clean' <<<"$(dr t14 2>&1)"
