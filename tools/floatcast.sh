#!/usr/bin/env bash
# Float->int `as` lint over the crates (tools/floatcast.py). Runs clippy with only
# cast_possible_truncation on, so it rebuilds the checked crates' metadata: background it.
# usage: [FLOATCAST_OUT=<dir>] [FLOATCAST_CARGO=tools/rcargo.sh] tools/floatcast.sh [--list] [-p <pkg>…]
#        (default: every crate that builds on the devbox; prepush runs it in its build hold, tools/fixgate.sh)
set -uo pipefail
top=$(git rev-parse --show-toplevel) || exit 2
cd "$top" || exit 2
list=
[ "${1:-}" = --list ] && { list=--list; shift; }
pkgs=("$@")
if [ ${#pkgs[@]} = 0 ]; then
  for p in rsf-farm rsf-assets rsf-proto rsf-physics rsf-ai rsf-io rsf-server rsf-net rsf-raknet rsf-unity rsf-port \
    rsf-nav rsf-antihack rsf-npc rsf-vehicle rsf-map rsf-vectors rsf-plugins rsf-deploy; do pkgs+=(-p "$p"); done
fi
out=${FLOATCAST_OUT:-out/floatcast}
mkdir -p "$out"
${FLOATCAST_CARGO:-cargo} clippy --offline -q -j 4 --profile sim "${pkgs[@]}" --message-format=json -- -A clippy::all -W clippy::cast_possible_truncation \
  >"$out/clippy.json" 2>"$out/clippy.err" || { tail -n 5 "$out/clippy.err" >&2; exit 2; }
python3 -I tools/floatcast.py "$top" "$out/clippy.json" $list
