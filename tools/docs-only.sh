#!/usr/bin/env bash
# Exit 0 when the diff <base>..<head> touches only documentation: *.md anywhere, or anything under
# docs/ or research/, and no such file is pulled into a build by include_str!/include_bytes!.
# Else exit 1 and print the first path that disqualifies it. merge-wave.sh skips build, tests and
# regress on such a wave (docs/net/replay/MERGING.md § Docs-only waves).
# usage: tools/docs-only.sh <base> [head]   (head defaults to HEAD; run inside the checkout)
set -uo pipefail
[ $# -ge 1 ] || { sed -n '6p' "$0" >&2; exit 2; }
base=$1 head=${2:-HEAD}
top=$(git rev-parse --show-toplevel) || exit 2
# --no-renames: a rename from code into docs/ lists both sides
mapfile -t files < <(git -C "$top" diff --no-renames --name-only "$base" "$head") || exit 2
[ ${#files[@]} -gt 0 ] || { echo "empty diff"; exit 1; }
for f in "${files[@]}"; do
  case $f in
    docs/* | research/* | *.md) ;;
    *) echo "$f"; exit 1 ;;
  esac
  n=${f##*/}
  if git -C "$top" grep -q -E "include_(str|bytes)!\(.*${n//./\\.}" "$head" -- '*.rs'; then
    echo "$f (include_str!/include_bytes! of it)"; exit 1
  fi
done
exit 0
