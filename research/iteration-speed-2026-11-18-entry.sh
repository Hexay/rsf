#!/usr/bin/env bash
# Times (and optionally profiles) one regress entry outside out/regress: copies the entry's pinned
# inputs to a scratch dir and runs the replay with the args `regress run` uses (tools/replay/src/regress/run.rs).
# usage: research/iteration-speed-2026-11-18-entry.sh <replay-bin> <entry> <scratch-dir> [samply]
# Prints wall / user / sys / max RSS; with `samply`, also writes <scratch>/<entry>.prof.json.gz.
set -uo pipefail
bin=$(readlink -f "$1") e=$2 s=$3 mode=${4:-}
top=$(git rev-parse --show-toplevel) || exit 2
src=${REGRESS_SRC:-$top/out/regress}/$e  # read only; run from a scratch checkout whose out/ links truth etc.
toml=$top/data/regress/$e.toml
d=$s/$e
mkdir -p "$d/in" "$d/out"
rsync -a --exclude 'last-*' --exclude cache --exclude '*-shm' --exclude '*-wal' "$src/" "$d/in/"
get() { python3 -I -c 'import sys,tomllib; r=tomllib.load(open(sys.argv[1],"rb"))["replay"]; v=r.get(sys.argv[2]); print(" ".join(map(str,v)) if isinstance(v,list) else (v or ""))' "$toml" "$1"; }
mods=
for id in $(get moderators); do mods+="+moderatorid $id "; done
args=("$d/in/tap.jsonl" --fast --session all --from-mark "$(get from_mark)" --to-mark "$(get to_mark)"
  --save "$d/in/window.sav" --map "$d/in/$(get map)" --server "${mods}+rsf.randlog $d/out/randlog.jsonl +rsf.maxconnectionsperip 64"
  --out "$d/out")
[ -f "$d/in/window.end.sav" ] && args+=(--save-end "$d/in/window.end.sav")
# old binaries can't read a newer bake: COLLIDERS=out/physics/26139947/colliders5.bin.prev for every binary compared
[ -n "${COLLIDERS:-}" ] && args+=(--colliders "$COLLIDERS")
cd "$top" || exit 2
if [ "$mode" = samply ]; then
  nice -n 10 samply record -s --unstable-presymbolicate -o "$s/$e.prof.json.gz" -- "$bin" "${args[@]}" >"$d/run.log" 2>&1
else
  /usr/bin/time -f "$e wall=%es user=%Us sys=%Ss maxrss=%MKB" nice -n 10 "$bin" "${args[@]}" >"$d/run.log" 2>"$d/time.txt"
  tail -n 1 "$d/time.txt"
fi
