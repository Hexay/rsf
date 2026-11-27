#!/usr/bin/env bash
# rm -rf for paths under out/, refusing what holds shared data (tools/README.md § Deleting under out/): the shared
# out (the main checkout's, which every worktree's out links to) or anything above it, its direct children,
# out/regress/<entry>, unless that exact path is a --target; and a trailing slash on a symlink, which rm would
# follow into the target. Each delete appends `<UTC time> <pid> <resolved path> <caller>` to out/.deletes.log.
# usage: tools/rm-out.sh [--target <path>]… <path>…   or source it and call rm_out (same arguments)
# exit: 0 deleted (or nothing there), 3 a path refused (the others still go), 1 rm failed
rm_out() {
  local here common shared p q r why rc=0 caller log
  local -a targets=()
  here=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
  shared=$here/out
  common=$(git -C "$here" rev-parse --path-format=absolute --git-common-dir 2>/dev/null) && shared=$(dirname "$common")/out
  shared=$(realpath -m "$shared")
  while [ "${1:-}" = --target ]; do
    [ -n "${2:-}" ] || { echo "rm_out: --target needs a path" >&2; return 2; }
    targets+=("$(realpath -m "$2")")
    shift 2
  done
  log=$shared/.deletes.log
  caller=$(ps -o args= -p "$PPID" 2>/dev/null | cut -c1-160)
  for p in "$@"; do
    q=$p
    while [ "${#q}" -gt 1 ] && [ "${q%/}" != "$q" ]; do q=${q%/}; done
    if [ "$q" != "$p" ] && [ -L "$q" ]; then
      echo "rm_out: REFUSED $p: a trailing slash through a symlink deletes the target's contents" >&2
      rc=3
      continue
    fi
    [ -e "$q" ] || [ -L "$q" ] || continue
    # a symlink goes by its own location: rm removes the link, not what it points at
    if [ -L "$q" ]; then r=$(realpath -m "$(dirname "$q")")/${q##*/}; else r=$(realpath -m "$q"); fi
    why=
    case $shared/ in "${r%/}"/*) why="the shared out or above it" ;; esac
    [ -z "$why" ] && [ "${r%/*}" = "$shared" ] && why="a direct child of the shared out"
    [ -z "$why" ] && [ "${r%/*}" = "$shared/regress" ] && why="a regress entry"
    if [ -n "$why" ] && ! { [ ${#targets[@]} -gt 0 ] && printf '%s\n' "${targets[@]}" | grep -qxF -- "$r"; }; then
      echo "rm_out: REFUSED $p ($r): $why; name it with --target to delete it" >&2
      rc=3
      continue
    fi
    rm -rf -- "$q" || { rc=1; continue; }
    if [ -d "$shared" ]; then
      [ "$(stat -c %s "$log" 2>/dev/null || echo 0)" -lt 8000000 ] || mv -f "$log" "$log.1"
      printf '%s %s %s %s\n' "$(date -u +%FT%TZ)" "$$" "$r" "$caller" >>"$log"
    fi
  done
  return $rc
}
if [ "${BASH_SOURCE[0]}" = "$0" ]; then
  rm_out "$@"
fi
