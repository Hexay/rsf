#!/usr/bin/env bash
# Float->int `as` lint over the crates (tools/floatcast.py). Runs clippy with only
# cast_possible_truncation on, so it rebuilds the checked crates' metadata: background it.
# usage: tools/floatcast.sh [--list] [-p <pkg>…]   (default: every crate that builds on the devbox)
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
out=out/floatcast
mkdir -p "$out"
cargo clippy --offline -q "${pkgs[@]}" --message-format=json -- -A clippy::all -W clippy::cast_possible_truncation \
  >"$out/clippy.json" 2>"$out/clippy.err" || { tail -n 5 "$out/clippy.err" >&2; exit 2; }
python3 -I tools/floatcast.py "$top" "$out/clippy.json" $list
