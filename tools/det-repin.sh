#!/usr/bin/env bash
# The day's combined det re-pin in one command (throughput audit 2026-12-11, item 13): fix-repin-<tag> from
# origin/master + the listed shas, built, every det entry pinned into out/det/repin-<tag> (private out/physics there
# with any listed physics files), local regress all PASS (ERROR entries rerun once, alone), shipped plain,
# out/det/repin-<tag>/entries.txt written; build log in the stage.
# List (out/coord/repin-next.txt): `<branch> <sha> [note]`, `ppth|physics <file under …/<build>/>`,
# `record <entry> <det run dir>` (a source for an entry with no installed store), `new <entry> <det run dir> <area>
# <map>` (an entry not on the branch yet, e.g. `new det-q-items out/det/items/a/q-items loot proceduralmap.1000.12345.289`);
# `#` comments.
# An entry's recording is the out/det/*/a/<name> whose det.jsonl + det-input.bin match its installed store.
# usage (backgrounded): tools/det-repin.sh <list file> [--dry]   (--dry: ship.sh --dry; tag <date>-dry)
# Last line: REPIN|REPIN-STOP|REPIN-DRY <tag> <text>; REPIN also prints an `install:` line.
set -uo pipefail
[ $# -ge 1 ] || { grep -m1 '^# usage' "$0" >&2; exit 2; }
list=$(realpath "$1") dry=${2:-}
root=$(cd "$(dirname "$0")/.." && pwd)
# the shared out's real path: the stage and the install line must outlive whichever worktree ran this
O=$(cd "$root/out" && pwd -P) || exit 2
tag=${REPIN_TAG:-$(date +%Y%m%d)}${dry:+-dry}
br=fix-repin-$tag wt=${REPIN_WT_DIR:-$(dirname "$root")}/rf-repin-$tag stage=$O/det/repin-$tag
t0=$(date +%s)
say() { echo "[$(($(date +%s) - t0))s] $*"; }
end() { echo "$1 $tag [$(($(date +%s) - t0))s] ${*:2}"; [ "$1" = REPIN-STOP ] && exit 1; exit 0; }
[ -s "$list" ] || end REPIN-STOP "no list $list"
[ -e "$wt" ] || [ -e "$stage" ] && end REPIN-STOP "$wt or $stage exists; pick another REPIN_TAG"

merges=() physics=()
declare -A rec newarea newmap
while read -r a b c d e; do
  case $a in
    '' | '#'*) ;;
    ppth | physics) [ -f "$b" ] || end REPIN-STOP "physics file $b missing"; physics+=("$(realpath "$b")") ;;
    record) [ -d "$c" ] || end REPIN-STOP "record $b: no dir $c"; rec[$b]=$(realpath "$c") ;;
    new) [ -d "$c" ] && [ -n "$e" ] || end REPIN-STOP "new $b: needs <dir> <area> <map>"
      rec[$b]=$(realpath "$c") newarea[$b]=$d newmap[$b]=${e%.map} ;;
    *) [ -n "$b" ] || end REPIN-STOP "list line '$a': no sha"; merges+=("$a $b") ;;
  esac
done <"$list"

git -C "$root" fetch -q origin || end REPIN-STOP "fetch failed"
(cd "$root" && tools/worktree-add.sh "$wt" -b "$br" origin/master) >/dev/null || end REPIN-STOP "worktree-add failed"
for m in "${merges[@]}"; do
  set -- $m
  if ! git -C "$wt" merge -q --no-edit -m "Merge $1 $2 into $br" "$2" >/dev/null 2>&1; then
    git -C "$wt" merge --abort 2>/dev/null
    end REPIN-STOP "merging $1 $2 conflicts (on origin/master + the lines above it)"
  fi
  say "merged $1 $2"
done

hash2() { cat "$1/det.jsonl" "$1/det-input.bin" 2>/dev/null | md5sum | cut -c1-32; }
mapfile -t entries < <(grep -l '^\[replay.det\]' "$wt"/data/regress/*.toml | xargs -n1 basename | sed 's/\.toml$//' | sort)
[ ${#entries[@]} -gt 0 ] || end REPIN-STOP "no det entries"
for e in "${!newarea[@]}"; do
  [ -e "$wt/data/regress/$e.toml" ] && end REPIN-STOP "new $e: already on the branch (use record)"
  entries+=("$e")
done
declare -A src world
miss=()
for e in "${entries[@]}"; do
  s=${rec[$e]:-}
  if [ -z "$s" ] && [ -f "$O/regress/$e/det.jsonl" ]; then
    h=$(hash2 "$O/regress/$e")
    for c in "$O"/det/*/a/"${e#det-}"; do
      [ -f "$c/det.jsonl" ] && [ "$(hash2 "$c")" = "$h" ] && { s=$c; break; }
    done
  fi
  map=${newmap[$e]:-$(sed -n 's/^map = "\(.*\)\.map"$/\1/p' "$wt/data/regress/$e.toml")}
  w=$(ls "$O"/det/world*/"$map".sav 2>/dev/null | head -n 1)
  [ -n "$s" ] && [ -n "$w" ] || { miss+=("$e"); continue; }
  src[$e]=$s world[$e]=${w%.sav}
done
[ ${#miss[@]} -eq 0 ] || end REPIN-STOP "no recording or world for: ${miss[*]} (add 'record <entry> <dir>' lines)"
say "${#entries[@]} det entries, every recording found"

mkdir -p "$stage/out/regress" "$stage/old" || end REPIN-STOP "mkdir $stage"
(cd "$wt" && tools/locked.sh build cargo build -q --profile sim -p replay -j 4) >"$stage/build.txt" 2>&1 ||
  end REPIN-STOP "build failed ($stage/build.txt)"
(cd "$wt" && tools/det-build.sh "$wt" "$wt/target/sim/replay") >>"$stage/build.txt" 2>&1 ||
  end REPIN-STOP "det child build failed ($stage/build.txt)"
say built

# fills first (docs/net/replay/FILLCHECK.md § Every capture): only the binary and the captures, so a fill regression stops in minutes
fcargs=
for f in "${physics[@]}"; do [ -f "${f%.*}.bin" ] && fcargs="$fcargs +rsf.colliders ${f%.*}.bin"; done
(cd "$wt" && REPLAY=$wt/target/sim/replay FILLCHECK_ARGS=$fcargs tools/fillcheck-all.sh) >"$wt/repin-fillcheck.txt" 2>&1 ||
  end REPIN-STOP "fillcheck: $(grep -v ' 0 outcome-changing' "$wt/repin-fillcheck.txt" | head -n 3 | tr '\n' ' ')($wt/repin-fillcheck.txt)"
say "fillcheck: $(grep -c ' 0 outcome-changing' "$wt/repin-fillcheck.txt") captures clean"

# the stage: data/tools from the branch, out/* shared but regress (and physics when files are listed)
ln -s "$wt/data" "$stage/data" && ln -s "$wt/tools" "$stage/tools"
sidecar=
if [ ${#physics[@]} -gt 0 ]; then
  for f in "${physics[@]}"; do
    b=$(basename "$(dirname "$f")")
    mkdir -p "$stage/physics" || end REPIN-STOP "mkdir $stage/physics"
    [ -d "$stage/physics/$b" ] || cp -a --reflink=auto "$O/physics/$b" "$stage/physics/" || end REPIN-STOP "copying out/physics/$b"
    cp --reflink=auto "$f" "$stage/physics/$b/" || end REPIN-STOP "copying $f"
    sidecar="$sidecar $f $O/physics/$b"
  done
  ln -s "$stage/physics" "$stage/out/physics"
fi
for c in "$O"/* "$O"/.[!.]*; do
  b=${c##*/}
  [ "$b" = regress ] || [ -e "$stage/out/$b" ] || ln -s "$c" "$stage/out/$b"
done

replay=$wt/target/sim/replay failed=()
export RSF_REGRESS_SET=$wt/data/regress
for e in "${entries[@]}"; do
  t=$wt/data/regress/$e.toml
  if [ -n "${newarea[$e]:-}" ]; then
    area=${newarea[$e]} note=
  else
    area=$(sed -n 's/^area = "\(.*\)"$/\1/p' "$t") note=$(sed -n 's/^note = "\(.*\)"$/\1/p' "$t")
    cp "$t" "$stage/old/" && git -C "$wt" rm -q "data/regress/$e.toml" || end REPIN-STOP "git rm $e"
  fi
  out=$( (cd "$stage" && "$replay" regress pin-det "${src[$e]}" "$e" --world "${world[$e]}.sav" --map "${world[$e]}.map" \
    --area "$area" --note "$note") 2>&1 | tail -n 1)
  [ -f "$t" ] || failed+=("$e")
  say "$e: $out"
done
[ ${#failed[@]} -eq 0 ] || end REPIN-STOP "pin-det failed: ${failed[*]} (tomls removed in $wt; olds in $stage/old)"
git -C "$wt" add data/regress && git -C "$wt" commit -q -m "regress: det re-pin $tag (${merges[*]:-master only})" ||
  end REPIN-STOP "commit failed"

regress() { # regress <log> <entry>…: 0 when every entry passes
  local log=$1 sum; shift
  sum=$( (cd "$stage" && "$replay" regress run "$@") 2>&1 | tee "$log" | grep '^regress:' | tail -n 1)
  [[ $sum == "regress: $# pass, 0 fail, 0 missing/changed, 0 error of $#"* ]]
}
n=${#entries[@]}
if ! regress "$stage/regress.txt" "${entries[@]}"; then
  # gotcha: a box under memory pressure times entries out (ERROR) with nothing wrong; FAILs aren't retried
  mapfile -t errs < <(awk '$1 == "ERROR" {print $2}' "$stage/regress.txt")
  grep -q '^FAIL' "$stage/regress.txt" || [ ${#errs[@]} -eq 0 ] && end REPIN-STOP "local regress: $(grep '^regress:' "$stage/regress.txt" | tail -n 1) ($stage/regress.txt)"
  say "local regress: retrying ${#errs[@]} errored: ${errs[*]}"
  regress "$stage/regress-retry.txt" "${errs[@]}" || end REPIN-STOP "local regress retry: $(grep '^regress:' "$stage/regress-retry.txt" | tail -n 1) ($stage/regress-retry.txt)"
fi
printf '%s\n' "${entries[@]}" >"$stage/entries.txt"
say "local regress: $n pass"

line=$( (cd "$wt" && tools/ship.sh $dry) 2>&1 | tail -n 1)
say "$line"
case $line in
  *" SHIP-DRY "*) end REPIN-DRY "$n entries staged in $stage; ship dry" ;;
  *" SHIP "*) ;;
  *) end REPIN-STOP "ship: $line" ;;
esac
echo "install: while the fast gate is stopped, tools/regress-install.sh apply $stage \$(cat $stage/entries.txt)${sidecar:+; copy$sidecar} (docs/net/replay/MERGING.md § Installs)"
end REPIN "$br $(git -C "$wt" rev-parse --short=9 HEAD): $n entries in $stage"
