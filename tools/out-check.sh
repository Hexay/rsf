#!/bin/sh
# Whether this checkout's out is the shared out (the main checkout's; every worktree symlinks to it): prints its path.
# A real out/ dir (its locks would be private): one line, exit 2. A missing out: one line, exit 0 (locks still resolve).
# usage: tools/out-check.sh <who>   (who prefixes the line: locked.sh, rustc-wrap.sh, …)
root=$(cd "$(dirname "$0")/.." && pwd)
base=$root
common=$(git -C "$root" rev-parse --path-format=absolute --git-common-dir 2>/dev/null) && base=$(dirname "$common")
fix="run tools/worktree-add.sh, or: rm the dir if it holds nothing you need, then ln -s $base/out $root/out"
if [ -e "$root/out" ] || [ -L "$root/out" ]; then
  if [ "$(realpath -m "$root/out")" != "$(realpath -m "$base/out")" ]; then
    echo "${1:-out-check}: $root/out is not the shared out symlink (a real dir: its locks would be private); $fix" >&2
    exit 2
  fi
elif [ "$root" != "$base" ]; then
  echo "${1:-out-check}: $root/out is missing, not the shared out symlink; run tools/worktree-add.sh, or: ln -s $base/out $root/out" >&2
fi
echo "$base/out"
