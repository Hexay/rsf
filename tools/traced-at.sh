#!/usr/bin/env bash
# Prints an archived out/bin/<master>/vectors-traced (tools/bin-archive-traced.sh) whose <file> equals HEAD's: the
# newest of origin/master's last 50 first-parent commits that has one. Exit 1 when none (stepdiff then builds).
# usage: tools/traced-at.sh <repo-relative file>   (run inside a checkout)
set -uo pipefail
[ $# = 1 ] || { sed -n '4p' "$0" >&2; exit 2; }
top=$(git rev-parse --show-toplevel) || exit 1
cd "$top" || exit 1
for m in $(git rev-list --first-parent -n 50 origin/master 2>/dev/null); do
  [ -x "out/bin/$m/vectors-traced" ] || continue
  git diff --quiet "$m" HEAD -- "$1" 2>/dev/null || continue
  touch "out/bin/$m/.used" 2>/dev/null
  echo "$top/out/bin/$m/vectors-traced"
  exit 0
done
exit 1
