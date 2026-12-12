#!/usr/bin/env bash
# New worktree with the shared out symlink (tools/locked.sh, rustc-wrap.sh and prepush refuse or warn without it).
# usage: tools/worktree-add.sh <path> [git worktree add args…]   e.g. tools/worktree-add.sh ../rf-x -b fix-x origin/master
#        tools/worktree-add.sh --slot <agent> -b <new> [<start>]   the agent's reused worktree <work dir>/rf-slot-<agent>
# --slot: one fixed path per agent keeps its target/ and cargo build dir warm (a fresh worktree's first build took 6-14 min,
# a reused one's 0-47 s: out/speed/slot-build-time.txt, 2026-12-11). An existing slot gets `git switch -c <new> <start>`
# (default origin/master) after a fetch; it prints the slot and the branch it left, and is refused (exit 2, nothing changed) when dirty, when HEAD has commits on no
# origin branch, when a live process other than our callers has its cwd in it, or mid merge/rebase.
set -eu
usage() { sed -n 3,4p "$0" >&2; exit 2; }
[ $# -ge 1 ] || usage
root=$(cd "$(dirname "$0")/.." && pwd)
base=$(dirname "$(git -C "$root" rev-parse --path-format=absolute --git-common-dir)")
link_out() {
  [ -e "$1/out" ] || [ -L "$1/out" ] || ln -s "$base/out" "$1/out"
  [ "$(realpath -m "$1/out")" = "$(realpath -m "$base/out")" ] || { echo "worktree-add.sh: $1/out is not $base/out" >&2; exit 2; }
}
# our own ancestors (the caller's shell may sit in the slot) don't count as a live process in it
live_in() {
  local p c pp
  declare -A anc=()
  p=$BASHPID
  while [ "${p:-0}" -gt 1 ]; do
    anc[$p]=1 pp=
    while read -r k v; do [ "$k" = PPid: ] && pp=$v && break; done <"/proc/$p/status" 2>/dev/null || break
    p=$pp
  done
  for p in /proc/[0-9]*; do
    [ -O "$p" ] && [ -z "${anc[${p#/proc/}]:-}" ] || continue
    c=$(readlink "$p/cwd" 2>/dev/null) || continue
    [ "$c" = "$1" ] || [[ $c == "$1"/* ]] && { echo "${p#/proc/}"; return 0; }
  done
  return 1
}
# nothing prunes the cargo build-dir cache since the GC timer went off (2026-12-11): a slot create or switch prints its size
cache_use() {
  local c=${CARGO_BUILD_BUILD_DIR:-}
  c=${c%%/\{*}
  [ -n "$c" ] && [ -d "$c" ] || return 0
  echo "cargo build-dir cache $c: $(du -sh "$c" 2>/dev/null | cut -f1) ($(df -h --output=pcent,avail "$c" | awk 'NR == 2 { print $1 " of its disk used, " $2 " free" }'))"
}
# a new slot is a new builder: refused while the build queue is full (docs/net/LOCKS.md § Admission)
admit() {
  [ -x "$root/tools/build-admit.sh" ] || return 0
  "$root/tools/build-admit.sh" >/dev/null && return 0
  echo "worktree-add.sh: $("$root/tools/build-admit.sh"): no new worktree now; retry later (ADMIT_FORCE=1 overrides)" >&2
  exit 3
}
if [ "$1" = --slot ]; then
  [ $# -ge 4 ] && [ $# -le 5 ] && [ "$3" = -b ] || usage
  agent=$2 new=$4 start=${5:-origin/master}
  wt=$(dirname "$base")/rf-slot-$agent
  git -C "$root" fetch -q origin
  if [ ! -e "$wt" ]; then
    admit
    git -C "$root" worktree add -q "$wt" -b "$new" "$start"
    link_out "$wt"
    echo "$wt: new slot, on $new from $start (out -> $base/out)"
    cache_use
    exit 0
  fi
  refuse() { echo "worktree-add.sh: slot $wt $*; nothing changed" >&2; exit 2; }
  gd=$(git -C "$wt" rev-parse --absolute-git-dir 2>/dev/null) || refuse "is not a git worktree"
  if [ -e "$gd/MERGE_HEAD" ] || [ -d "$gd/rebase-merge" ] || [ -d "$gd/rebase-apply" ]; then refuse "is mid merge or rebase"; fi
  [ -z "$(git -C "$wt" status --porcelain)" ] || refuse "has uncommitted or untracked changes (git -C $wt status)"
  # the slot's own buildbox ssh masters (tools/rbuild-close.sh); others' sockets are never touched
  live_in "$wt" >/dev/null && [ -x "$wt/tools/rbuild-close.sh" ] && (cd "$wt" && tools/rbuild-close.sh >/dev/null)
  if pid=$(live_in "$wt"); then refuse "has a live process in it (pid $pid; an ssh mux: tell main, never kill it)"; fi
  old=$(git -C "$wt" branch --show-current)
  old=${old:-detached $(git -C "$wt" rev-parse --short HEAD)}
  n=$(git -C "$wt" rev-list --count HEAD --not --remotes=origin)
  [ "$n" = 0 ] || refuse "is on $old with $n commit(s) on no origin branch: ship or push them first"
  git -C "$wt" switch -q -c "$new" "$start"
  link_out "$wt"
  echo "$wt: switched from $old to $new ($start) (out -> $base/out)"
  cache_use
  exit 0
fi
case $1 in /*) wt=$1 ;; *) wt=$PWD/$1 ;; esac
shift
git -C "$root" worktree add "$wt" "$@"
link_out "$wt"
echo "$wt (out -> $base/out)"
