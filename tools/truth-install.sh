#!/usr/bin/env bash
# Installs a wave's staged truth into out/truth/26139947/ before its regress, and takes it back out for branches that
# don't land (merge-wave.sh --install; docs/net/replay/MERGING.md § Truth installs). Run it under tools/locked.sh gate.
# usage: tools/truth-install.sh apply <manifest> [branch…]    (no branch = every manifest line)
#        tools/truth-install.sh revert <manifest> [branch…]
# manifest: `<branch>\t<new|changed>\t<staged file>` per line. new: copied only when absent; changed: replaces the
# file, keeping <f>.bak-<stamp>. Applied installs are recorded in <manifest>.applied (`<branch>\t<dest>\t<backup|->`).
set -uo pipefail
[ $# -ge 2 ] || { sed -n '4,5p' "$0" >&2; exit 2; }
op=$1 man=$2; shift 2
T=${TRUTH_DIR:-out/truth/26139947}
done=$man.applied
touch "$done" || exit 2
want() { [ $# -eq 1 ] || [[ " ${*:2} " == *" $1 "* ]]; }
case $op in
  apply)
    while IFS=$'\t' read -r b mode src; do
      want "$b" "$@" || continue
      awk -F'\t' -v b="$b" -v d="$T/${src##*/}" '$1 == b && $2 == d { f = 1 } END { exit !f }' "$done" && continue
      [ -f "$src" ] || { echo "truth-install: $b: no staged file $src" >&2; exit 1; }
      dest=$T/${src##*/} bak=-
      if [ -e "$dest" ]; then
        [ "$mode" = changed ] || { echo "truth-install: $b: ${dest##*/} exists, kept (new files only; --install-changed replaces)"; continue; }
        cmp -s "$src" "$dest" && { echo "truth-install: $b: ${dest##*/} unchanged"; continue; }
        bak=$dest.bak-$(date +%Y%m%d-%H%M%S)
        cp -p "$dest" "$bak" || exit 1
      fi
      cp "$src" "$dest.tmp.$$" && mv "$dest.tmp.$$" "$dest" || exit 1
      printf '%s\t%s\t%s\n' "$b" "$dest" "$bak" >>"$done"
      echo "truth-install: $b: installed ${dest##*/}$([ "$bak" = - ] || echo " (was ${bak##*/})")"
    done <"$man"
    ;;
  revert)
    keep=$(mktemp)
    while IFS=$'\t' read -r b dest bak; do
      if ! want "$b" "$@"; then printf '%s\t%s\t%s\n' "$b" "$dest" "$bak" >>"$keep"; continue; fi
      if [ "$bak" = - ]; then rm -f "$dest"; else mv "$bak" "$dest"; fi
      echo "truth-install: $b: reverted ${dest##*/}"
    done <"$done"
    mv "$keep" "$done"
    ;;
  *) sed -n '4,5p' "$0" >&2; exit 2 ;;
esac
