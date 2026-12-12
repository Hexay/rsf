#!/bin/bash
# Every vanilla SubFill try of a det entry re-run through ours' fill functions (docs/net/replay/FILLCHECK.md).
# usage (from a checkout root, backgrounded): [REPLAY=<built replay>] tools/fillcheck.sh <entry> <det-fill.jsonl> [FRAMES] [server args…]
#   <entry>: a det regress dir (out/regress/det-…); FRAMES: up to vanilla's last SubFill frame + 1 (default: the
#   capture's); output out/fillcheck/<NAME, default the entry's name>.tsv and .groups.tsv (the summary printed last).
set -u
die() { echo "fillcheck: $*" >&2; exit 1; }
entry=${1:?entry}; fill=${2:?det-fill.jsonl}; shift 2
[ -d "$entry" ] && [ -f "$fill" ] || die "no $entry or $fill"
frames=${1:-}
[ $# -gt 0 ] && shift
[ -n "$frames" ] || frames=$(($(grep -o '"ev":"sub","f":[0-9]*' "$fill" | tail -n 1 | grep -o '[0-9]*$') + 3))
entry_name=$(basename "$entry")
name=${NAME:-$entry_name}
out=out/fillcheck/$name.tsv
tools/rm-out.sh "$out" "${out%.tsv}.groups.tsv" "out/fillcheck/$name.run" >/dev/null 2>&1
mkdir -p out/fillcheck
bin=${REPLAY:-target/sim/replay}
[ -x "$bin" ] || die "build first: tools/locked.sh build cargo build -q -j 4 --profile sim -p replay (or REPLAY=<bin>)"
tools/det-build.sh . "$bin" >/dev/null 2>&1
map=$(basename "$(ls "$entry"/*.map | head -n 1)")
# the entry's det-run args as regress passes them (tools/replay/src/regress/spawn.rs det_command)
mapfile -t spec < <(python3 -I -c 'import sys, tomllib
r = tomllib.load(open(sys.argv[1], "rb"))["replay"]
print(" ".join(f"+ownerid {m}" for m in r.get("moderators", [])))
print(" ".join(r.get("server", [])))
print("--navmesh none" if r.get("det", {}).get("navmesh") == "none" else "")
print(f"--colliders {r['"'"'colliders'"'"']}" if "colliders" in r else "")' "data/regress/$entry_name.toml") ||
  die "no data/regress/$entry_name.toml"
# shellcheck disable=SC2086
"$bin-physx" det run "$entry" --out "out/fillcheck/$name.run" --map "$map" --frames "$frames" --seed 1 --dt 0.03125 ${spec[2]} ${spec[3]} \
  --server "${spec[0]} ${spec[1]} +rsf.detfill $entry +rsf.fillcheck $fill,$out $*" >"out/fillcheck/$name.log" 2>&1 \
  || die "det run failed: out/fillcheck/$name.log"
[ -f "${out%.tsv}.groups.tsv" ] || die "no SubFill checked: out/fillcheck/$name.log"
echo "fillcheck: $(wc -l <"$out") mismatches -> $out"
head -n 20 "${out%.tsv}.groups.tsv"
