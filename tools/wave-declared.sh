#!/usr/bin/env bash
# Byte moves a merge wave's branches didn't declare (docs/net/replay/MERGING.md § Declared entries).
# usage: tools/wave-declared.sh <bytes.txt> <base> <installs.tsv|-> <branch>=<ref>…   (run in the merged checkout)
# A branch declares the entries of its `AB-Entries: <n> selected, <m> changed: e1,e2` and `Regress-Accept: <e>:`
# trailers (base..ref); `AB-Skip` alone declares none; no AB trailer at all, or a truth install, declares every
# entry (a full A/B's push, before the trailer). Prints `declared <branch> <ALL|n>` per branch, then
# `undeclared <entry> <suspect>…` per changed entry outside every declared set: the branches whose
# `porttags select base..ref` picks it (or says ALL); `-` when none does. Exit 1 if any entry is undeclared.
set -uo pipefail
[ $# -ge 4 ] || { sed -n '3p' "$0" >&2; exit 2; }
bytes=$1 base=$2 man=$3
shift 3
pt=${PORTTAGS:-$(tools/porttags-build.sh)} || exit 2
changed=$(awk '/^changed /{ sub(":", "", $2); print $2 }' "$bytes" | sort -u)
declare -A decl pick
all_decl=0
for br in "$@"; do
  b=${br%%=*} ref=${br#*=}
  msgs=$(git log --format=%B "$base..$ref")
  if [ "$man" != - ] && [ -s "$man" ] && grep -qxF "$b" < <(cut -f1 "$man"); then
    decl[$b]=ALL
  elif grep -qE '^AB-Entries:' <<<"$msgs"; then
    decl[$b]=$({ sed -nE 's/^AB-Entries:.*changed:[[:space:]]*(.*)$/\1/p' <<<"$msgs" | tr ', ' '\n\n'
                 sed -nE 's/^Regress-Accept:[[:space:]]*([^:[:space:]]+):.*/\1/p' <<<"$msgs"; } | grep . | sort -u)
  elif grep -qE '^AB-Skip:' <<<"$msgs"; then
    decl[$b]=$(sed -nE 's/^Regress-Accept:[[:space:]]*([^:[:space:]]+):.*/\1/p' <<<"$msgs" | sort -u)
  else
    decl[$b]=ALL
  fi
  [ "${decl[$b]}" = ALL ] && all_decl=1
  n=$([ "${decl[$b]}" = ALL ] && echo ALL || grep -c . <<<"${decl[$b]}")
  echo "declared $b $n"
done
[ $all_decl = 1 ] && exit 0
und=$(comm -23 <(grep . <<<"$changed") <(for b in "${!decl[@]}"; do echo "${decl[$b]}"; done | grep . | sort -u))
[ -n "$und" ] || exit 0
for br in "$@"; do
  b=${br%%=*} ref=${br#*=}
  pick[$b]=$("$pt" select --base "$base" --head "$ref" 2>/dev/null) || pick[$b]=ALL
done
for e in $und; do
  s=$(for br in "$@"; do b=${br%%=*}; { [ "${pick[$b]}" = ALL ] || grep -qxF "$e" <<<"${pick[$b]}"; } && echo "$b"; done | tr '\n' ' ')
  echo "undeclared $e ${s:--}"
done
exit 1
