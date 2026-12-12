#!/usr/bin/env bash
# Installs re-pinned regress stores staged off the shared out/regress: a pin's inputs change with its toml, so they
# go in at its wave, not before (docs/net/replay/MERGING.md § Regress installs). Run it under tools/locked.sh gate,
# from the checkout whose data/regress holds master's tomls.
# usage: [REPLAY=<replay with `regress verify`>] tools/regress-install.sh apply <stage root> <entry>…
#        tools/regress-install.sh revert <stage root>
# apply: <stage root>/out/regress/<entry>/'s files (not its run dirs or cache) → out/regress/<entry>/, the current
# store moved to out/regress-backup/<entry>.<stamp>. It refuses, before touching any store, unless each current
# store matches master's toml (`regress verify`) or is absent. <stage root>/installed.tsv: `<entry>\t<backup|->`.
# revert: every installed.tsv line back (manifest only; a second revert finds it empty).
set -uo pipefail
[ $# -ge 2 ] || { sed -n '5,6p' "$0" >&2; exit 2; }
op=$1 root=$2; shift 2
man=$root/installed.tsv
B=out/regress-backup
touch "$man" && mkdir -p "$B" || exit 2
case $op in
  apply)
    [ $# -gt 0 ] || { sed -n '5,6p' "$0" >&2; exit 2; }
    for e in "$@"; do
      [ -n "$(find "$root/out/regress/$e" -maxdepth 1 -type f 2>/dev/null)" ] || { echo "regress-install: no staged store $root/out/regress/$e" >&2; exit 1; }
      awk -F'\t' -v e="$e" '$1 == e { f = 1 } END { exit !f }' "$man" && { echo "regress-install: $e already installed ($man)" >&2; exit 1; }
      [ -e "out/regress/$e" ] || continue
      "${REPLAY:-target/sim/replay}" regress verify "$e" | grep '^OK ' >/dev/null || {
        echo "regress-install: out/regress/$e does not match data/regress/$e.toml; nothing installed" >&2; exit 1; }
    done
    for e in "$@"; do
      dest=out/regress/$e bak=-
      if [ -e "$dest" ]; then
        bak=$B/$e.$(date +%Y%m%d-%H%M%S)
        mv "$dest" "$bak" || exit 1
      fi
      mkdir -p "$dest" && find "$root/out/regress/$e" -maxdepth 1 -type f -exec cp -p {} "$dest/" \; || exit 1
      printf '%s\t%s\n' "$e" "$bak" >>"$man"
      echo "regress-install: $e: installed$([ "$bak" = - ] || echo " (was ${bak#"$B"/})")"
    done
    ;;
  revert)
    while IFS=$'\t' read -r e bak; do
      tools/rm-out.sh --target "out/regress/$e" "out/regress/$e" || exit 1
      if [ "$bak" != - ] && [ -e "$bak" ]; then mv "$bak" "out/regress/$e" || exit 1; fi
      echo "regress-install: $e: reverted"
    done <"$man"
    : >"$man"
    ;;
  *) sed -n '5,6p' "$0" >&2; exit 2 ;;
esac
