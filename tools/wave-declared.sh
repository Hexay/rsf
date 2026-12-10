#!/usr/bin/env bash
# Byte moves a merge wave's branches didn't declare (docs/net/replay/MERGING.md § Declared entries).
# usage: tools/wave-declared.sh <bytes.txt> <base> <installs.tsv|-> <branch>=<ref>…   (run in the merged checkout)
# A branch declares the entries of its `AB-Entries: <n> selected, <m> changed: e1,e2` and `Regress-Accept: <e>:`
# trailers (base..ref); an `Oracle-Proof` branch without AB-Entries declares what its `porttags select` picks;
# `AB-Skip` alone declares none; no AB trailer at all, or a truth install, declares every
# entry (a full A/B's push, before the trailer). Prints `declared <branch> <ALL|n>` per branch (and for an
# Oracle-Proof branch `oracle-moved <branch> <changed entries it declares|->`), then
# `undeclared <entry> <suspect>…` per changed entry outside every declared set: the branches whose
# `porttags select base..ref` picks it, else `ALL` and those whose select says ALL; `-` when none. Exit 1 if any is undeclared.
# --moved <declared.txt> <entry>…: the WAVE MOVED lines for those confirmed movers: `WAVE MOVED <branch>: <entries>` per
# picking branch, and one `WAVE MOVED <entries> (unattributed: <select-ALL branches>)` for the rest.
set -uo pipefail
if [ "${1:-}" = --moved ]; then
  f=$2; shift 2
  declare -A mv=() by=() ub=()
  u=
  for e in "$@"; do mv[$e]=1; done
  while read -r k e s rest; do
    [ "$k" = undeclared ] && [ -n "${mv[$e]:-}" ] && [ "$s" != - ] || continue
    if [ "$s" = ALL ]; then u+=" $e"; for b in $rest; do ub[$b]=1; done
    else for b in $s $rest; do by[$b]+=" $e"; done; fi
  done <"$f"
  for b in $(printf '%s\n' "${!by[@]}" | sort); do echo "WAVE MOVED $b:${by[$b]}"; done
  [ -z "$u" ] || echo "WAVE MOVED${u} (unattributed: $(printf '%s\n' "${!ub[@]}" | sort | paste -sd' '))"
  exit 0
fi
[ $# -ge 4 ] || { sed -n '3p' "$0" >&2; exit 2; }
bytes=$1 base=$2 man=$3
shift 3
pt=${PORTTAGS:-$(tools/porttags-build.sh)} || exit 2
changed=$(awk '/^changed /{ sub(":", "", $2); print $2 }' "$bytes" | sort -u)
declare -A decl pick oracle
all_decl=0
for br in "$@"; do
  b=${br%%=*} ref=${br#*=}
  msgs=$(git log --format=%B "$base..$ref")
  if [ "$man" != - ] && [ -s "$man" ] && grep -qxF "$b" < <(cut -f1 "$man"); then
    decl[$b]=ALL
  elif grep -qE '^AB-Entries:' <<<"$msgs"; then
    decl[$b]=$({ sed -nE 's/^AB-Entries:.*changed:[[:space:]]*(.*)$/\1/p' <<<"$msgs" | tr ', ' '\n\n'
                 sed -nE 's/^Regress-Accept:[[:space:]]*([^:[:space:]]+):.*/\1/p' <<<"$msgs"; } | grep . | sort -u)
  elif grep -qE '^Oracle-Proof:' <<<"$msgs"; then
    # prepush held its diff to the proven fns' bodies: what its select picks is what it may move
    decl[$b]=$({ "$pt" select --base "$base" --head "$ref" 2>/dev/null || echo ALL
                 sed -nE 's/^Regress-Accept:[[:space:]]*([^:[:space:]]+):.*/\1/p' <<<"$msgs"; } | grep . | sort -u)
    grep -qx ALL <<<"${decl[$b]}" && decl[$b]=ALL
    oracle[$b]=1
  elif grep -qE '^AB-Skip:' <<<"$msgs"; then
    decl[$b]=$(sed -nE 's/^Regress-Accept:[[:space:]]*([^:[:space:]]+):.*/\1/p' <<<"$msgs" | sort -u)
  else
    decl[$b]=ALL
  fi
  [ "${decl[$b]}" = ALL ] && all_decl=1
  n=$([ "${decl[$b]}" = ALL ] && echo ALL || grep -c . <<<"${decl[$b]}")
  echo "declared $b $n"
  if [ -n "${oracle[$b]:-}" ]; then
    moved=$(if [ "${decl[$b]}" = ALL ]; then grep . <<<"$changed"; else comm -12 <(grep . <<<"$changed") <(echo "${decl[$b]}"); fi | paste -sd' ')
    echo "oracle-moved $b ${moved:--}"
  fi
done
[ $all_decl = 1 ] && exit 0
und=$(comm -23 <(grep . <<<"$changed") <(for b in "${!decl[@]}"; do echo "${decl[$b]}"; done | grep . | sort -u))
[ -n "$und" ] || exit 0
for br in "$@"; do
  b=${br%%=*} ref=${br#*=}
  pick[$b]=$("$pt" select --base "$base" --head "$ref" 2>/dev/null) || pick[$b]=ALL
done
for e in $und; do
  # one pin where possible: the branches whose select picks the entry, else those whose select says ALL
  s=$(for br in "$@"; do b=${br%%=*}; [ "${pick[$b]}" != ALL ] && grep -qxF "$e" <<<"${pick[$b]}" && echo "$b"; done | tr '\n' ' ')
  [ -n "$s" ] || { s=$(for br in "$@"; do b=${br%%=*}; [ "${pick[$b]}" = ALL ] && echo "$b"; done | tr '\n' ' '); [ -z "$s" ] || s="ALL $s"; }
  echo "undeclared $e ${s:--}"
done
exit 1
