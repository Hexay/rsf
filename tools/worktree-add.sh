#!/usr/bin/env bash
# New worktree with the shared out symlink (tools/locked.sh, rustc-wrap.sh and prepush refuse or warn without it).
# usage: tools/worktree-add.sh <path> [git worktree add args…]   e.g. tools/worktree-add.sh ../rf-x -b fix-x origin/master
set -eu
[ $# -ge 1 ] || { sed -n 3p "$0" >&2; exit 2; }
root=$(cd "$(dirname "$0")/.." && pwd)
base=$(dirname "$(git -C "$root" rev-parse --path-format=absolute --git-common-dir)")
case $1 in /*) wt=$1 ;; *) wt=$PWD/$1 ;; esac
shift
git -C "$root" worktree add "$wt" "$@"
[ -e "$wt/out" ] || [ -L "$wt/out" ] || ln -s "$base/out" "$wt/out"
[ "$(realpath -m "$wt/out")" = "$(realpath -m "$base/out")" ] || { echo "worktree-add.sh: $wt/out is not $base/out" >&2; exit 2; }
echo "$wt (out -> $base/out)"
