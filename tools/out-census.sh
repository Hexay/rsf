#!/usr/bin/env bash
# Top-level census of the shared out/, at most every CENSUS_S (default 300) seconds; tools/locked.sh runs it
# on every call (one find + one stat, ~10 ms; an idle box takes none). out/.census/now.txt is `<name> <birth epoch>` per entry (lock stamps
# *.got left out); each change appends `<UTC time> -|+ <name> <birth>` to out/.census/changes.log, so a
# vanished or recreated dir has a time (2026-11-27: out/regress, decomp, m2-* went unseen).
# usage: tools/out-census.sh <out dir>
set -u
[ $# = 1 ] || { sed -n '6p' "$0" >&2; exit 2; }
out=$1 c=$1/.census
[ -d "$out" ] || exit 0
mkdir -p "$c" || exit 2
[ -n "$(find "$c/now.txt" -newermt "-${CENSUS_S:-300} seconds" 2>/dev/null)" ] && exit 0
exec 9>"$c/.lock" && flock -n 9 || exit 0
(cd "$out" && find . -mindepth 1 -maxdepth 1 ! -name '*.got' ! -name .census -printf '%f\0' |
  xargs -0 -r stat -c '%n %W' 2>/dev/null | LC_ALL=C sort) >"$c/new.txt"
if [ -f "$c/now.txt" ]; then
  t=$(date -u +%FT%TZ)
  diff "$c/now.txt" "$c/new.txt" | sed -n "s/^< /$t - /p; s/^> /$t + /p" >>"$c/changes.log"
fi
mv -f "$c/new.txt" "$c/now.txt"
