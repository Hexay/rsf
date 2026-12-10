#!/usr/bin/env bash
# Byte moves a merge wave's branches didn't declare (docs/net/replay/MERGING.md § Declared entries).
# usage: tools/wave-declared.sh <bytes.txt> <base> <installs.tsv|-> <branch>=<ref>…   (run in the merged checkout)
# A branch declares the entries of its `AB-Entries: <n> selected, <m> changed: e1,e2` (ship.sh --det) and
# `Regress-Accept: <e>:` trailers (base..ref); an `Oracle-Proof` branch without AB-Entries declares what its
# `porttags select` picks; any other branch declares its accepts only. A truth install declares every entry.
# Prints `declared <branch> <ALL|n>` per branch (and for an Oracle-Proof branch `oracle-moved <branch> <changed
# entries it declares|->`), then `undeclared <entry> <suspect>…` per changed entry outside every declared set: the
# branches whose `porttags select base..ref` picks it, else `ALL` and those whose select says ALL; `-` when none.
# Exit 1 if any is undeclared.
# --moved <wave log dir> <before regress.txt|-> <entry>…: for those confirmed movers, <log>/moved-<branch>.txt per
# suspect branch (entry, files moved, state≠ before→after, why it's theirs) and `WAVE MOVED <branch>: <n> entries
# (<report>)`. Select-ALL movers go to every ALL branch, unpicked ones to every branch of the wave.
set -uo pipefail
if [ "${1:-}" = --moved ]; then
  log=$2 before=$3; shift 3
  declare -A mv=() by=() why=() ne0=() ne1=()
  for e in "$@"; do mv[$e]=1; done
  # `<entry> <state≠>` per verdict line of those regress logs (a later line wins)
  states() {
    local f l=()
    for f in "$@"; do [ -f "$f" ] && l+=("$f"); done
    [ ${#l[@]} -gt 0 ] || return 0
    set -- "${l[@]}"
    awk '$1 ~ /^(PASS|FAIL|WARN)$/ { for (i = 3; i < NF; i++) if ($i ~ /^[0-9]+$/ && $(i + 1) ~ /^state≠/) { s[$2] = $i; break } }
      END { for (e in s) print e, s[e] }' "$@" 2>/dev/null
  }
  while read -r e n; do ne1[$e]=$n; done < <(states "$log"/regress*.txt "$log/accept.txt" "$log/declared-rerun.txt")
  [ "$before" = - ] || while read -r e n; do ne0[$e]=$n; done < <(states "$before")
  all=$(awk '$1 == "declared" { print $2 }' "$log/declared.txt")
  while read -r k e s rest; do
    [ "$k" = undeclared ] && [ -n "${mv[$e]:-}" ] || continue
    case $s in
      ALL) w="its select says ALL" bs=$rest ;;
      -) w="no branch's select picks it" bs=$all ;;
      *) w="its select picks it" bs="$s $rest" ;;
    esac
    for b in $bs; do by[$b]+=" $e"; why[$b,$e]=$w; done
  done <"$log/declared.txt"
  for b in $(printf '%s\n' "${!by[@]}" | sort); do
    r=$log/moved-$b.txt n=$(wc -w <<<"${by[$b]}")
    {
      echo "# $b: $n entries moved in wave ${log##*/}; landed. Review: follow up, or revert (MERGING.md § Declared entries)"
      for e in ${by[$b]}; do
        f=$(awk -v e="$e:" '$1 == "changed" && $2 == e { $1 = $2 = ""; sub(/^ +/, ""); print }' "$log/bytes.txt")
        echo "$e  files: ${f:-?}  state≠ ${ne0[$e]:-?}→${ne1[$e]:-?}  (${why[$b,$e]})"
      done
    } >"$r"
    echo "WAVE MOVED $b: $n entries ($r)"
  done
  exit 0
fi
[ $# -ge 4 ] || { sed -n '3p' "$0" >&2; exit 2; }
bytes=$1 base=$2 man=$3
shift 3
pt=${PORTTAGS:-$(tools/porttags-build.sh)} || exit 2
changed=$(awk '/^changed /{ sub(":", "", $2); print $2 }' "$bytes" | sort -u)
accepts() { sed -nE 's/^Regress-Accept:[[:space:]]*([^:[:space:]]+):.*/\1/p' <<<"$1"; }
declare -A decl pick oracle
all_decl=0
for br in "$@"; do
  b=${br%%=*} ref=${br#*=}
  msgs=$(git log --format=%B "$base..$ref")
  if [ "$man" != - ] && [ -s "$man" ] && grep -qxF "$b" < <(cut -f1 "$man"); then
    decl[$b]=ALL
  elif grep -qE '^AB-Entries:' <<<"$msgs"; then
    decl[$b]=$({ sed -nE 's/^AB-Entries:.*changed:[[:space:]]*(.*)$/\1/p' <<<"$msgs" | tr ', ' '\n\n'; accepts "$msgs"; } | grep . | sort -u)
  elif grep -qE '^Oracle-Proof:' <<<"$msgs"; then
    # prepush held its diff to the proven fns' bodies: what its select picks is what it may move
    decl[$b]=$({ "$pt" select --base "$base" --head "$ref" 2>/dev/null || echo ALL; accepts "$msgs"; } | grep . | sort -u)
    grep -qx ALL <<<"${decl[$b]}" && decl[$b]=ALL
    oracle[$b]=1
  else
    decl[$b]=$(accepts "$msgs" | sort -u)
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
