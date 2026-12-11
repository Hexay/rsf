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
owners=$(grep -o '^moderators = \[[0-9, ]*\]' "data/regress/$entry_name.toml" 2>/dev/null | grep -o '[0-9]\{17\}' | sed 's/^/+ownerid /' | tr '\n' ' ')
"$bin-physx" det run "$entry" --out "out/fillcheck/$name.run" --map "$map" --frames "$frames" --seed 1 --dt 0.03125 \
  --server "$owners+rsf.detfill $entry +rsf.fillcheck $fill,$out $*" >"out/fillcheck/$name.log" 2>&1 \
  || die "det run failed: out/fillcheck/$name.log"
[ -f "${out%.tsv}.groups.tsv" ] || die "no SubFill checked: out/fillcheck/$name.log"
echo "fillcheck: $(wc -l <"$out") mismatches -> $out"
head -n 20 "${out%.tsv}.groups.tsv"
