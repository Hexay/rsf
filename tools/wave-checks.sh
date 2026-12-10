#!/usr/bin/env bash
# Pre-wave checks for tools/wave-daemon.sh (docs/net/replay/MERGING.md § Wave daemon), in the main checkout.
# usage: tools/wave-checks.sh <main checkout> <merge-batch copy> <branch>=<queued sha>…   (queue order, oldest first)
# Prints `PAUSE <why>` and exits 2 when the wave must not start: the merge-batch copy differs from origin/master's,
# the checkout is dirty, free space is under WD_MIN_FREE_G (100) GB, or merge-tree errs. Otherwise exit 0 with one
# line per pin: `run <b>`, `STALE <b> <queued> <tip>` (pushed since main queued it), `CONFLICT <b> origin/master`,
# or `CONFLICT <a> <b>` (the earlier-queued <a> runs; <b> waits).
set -uo pipefail
[ $# -ge 2 ] || { sed -n '3p' "$0" >&2; exit 2; }
g=$1 mb=$2
shift 2
pause() { echo "PAUSE $*"; exit 2; }
git -C "$g" fetch -q origin || pause "git fetch failed in $g"
cmp -s "$mb" <(git -C "$g" show origin/master:tools/merge-batch.sh) ||
  pause "$mb differs from origin/master's tools/merge-batch.sh: cp it (an uncopied change ran waves lto=off for hours)"
[ -z "$(git -C "$g" status --porcelain)" ] || pause "$g is dirty (git status --porcelain): a stray file skips a branch as a conflict"
free=$(df --output=avail -BG "${WD_DF_PATH:-$g}" | tail -n 1 | tr -dc 0-9)
[ "${free:-0}" -ge "${WD_MIN_FREE_G:-100}" ] || pause "${free:-?} GB free under ${WD_DF_PATH:-$g}, under ${WD_MIN_FREE_G:-100} GB"
# merge-tree: 0 clean, 1 conflicts (it prints a tree hash either way), anything else an error
mt() {
  git -C "$g" merge-tree --write-tree --name-only "$1" "$2" >/dev/null 2>&1
  local rc=$?
  [ $rc -le 1 ] || pause "git merge-tree $1 $2 failed (rc $rc)"
  return $rc
}
run=()
for bs in "$@"; do
  b=${bs%%=*} want=${bs#*=}
  tip=$(git -C "$g" rev-parse -q --verify "origin/$b^{commit}") || { echo "STALE $b $want gone"; continue; }
  [ "$tip" = "$want" ] || { echo "STALE $b $want $tip"; continue; }
  mt origin/master "origin/$b" || { echo "CONFLICT $b origin/master"; continue; }
  clash=
  for a in "${run[@]}"; do mt "origin/$a" "origin/$b" || { clash=$a; break; }; done
  [ -n "$clash" ] && { echo "CONFLICT $clash $b"; continue; }
  run+=("$b")
done
printf 'run %s\n' "${run[@]}" | grep -v '^run $'
exit 0
