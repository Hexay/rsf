# Sourced by tools/wave-attrib.sh: bisects a pin that alone moves some entries over its
# first-parent commits base..pin. Commits leaving BIN_PATHS alone share a step; a step's binary is
# base + its first commit; it is bad when any of the entries FAILs (merged tree's tomls). Not
# "numbers off base's": earlier commits often move an entry the other way (ids3-spoil, 2026-11-18).
declare -A first_bad steps_of
# A step whose own merge onto base conflicts (a pin that merged master after it): base + the tip,
# less the pin's own non-merge commits after the step, reverted newest first.
revert_onto_base() { # <tip> <step>
  local x r
  merge_onto_base "$1" >/dev/null || return 1
  mapfile -t r < <(git rev-list --topo-order --no-merges "$2..$1" "^$base")
  for x in "${r[@]}"; do
    attrib_id git -C "$wt" revert --no-edit "$x" >/dev/null 2>&1 || { git -C "$wt" revert --abort 2>/dev/null; return 1; }
  done
  git -C "$wt" rev-parse HEAD
}
bisect_pin() { # <pin> <entries…>
  local p=$1 tip=${pin_of[$1]} c first i lo hi mid pick best d g m b bad e
  shift
  mapfile -t c < <(git rev-list --first-parent --reverse "$base..$tip")
  c=("$base" "${c[@]}") first=("$base")
  for ((i = 1; i < ${#c[@]}; i++)); do
    git diff --quiet "${c[i - 1]}" "${c[i]}" -- "${BIN_PATHS[@]}" || first+=("${c[i]}")
  done
  lo=0 hi=$((${#first[@]} - 1))
  local -A skip=()
  log "bisect $p: $((${#c[@]} - 1)) first-parent commits, $hi binary steps; entries $*"
  while ((hi - lo > 1)); do
    mid=$(((lo + hi) / 2)) pick=
    for ((d = 0; d < hi - lo; d++)); do
      for g in $((mid - d)) $((mid + d)); do
        ((g > lo && g < hi)) && [ -z "${skip[$g]:-}" ] && { pick=$g; break; }
      done
      [ -n "$pick" ] && break
    done
    [ -n "$pick" ] || break
    m=$(merge_onto_base "${first[pick]}") || m=$(revert_onto_base "$tip" "${first[pick]}") ||
      { log "  step ${first[pick]:0:10}: conflicts with base, and reverting the later commits off the tip"; skip[$pick]=1; continue; }
    b=$(binary "$m") || { skip[$pick]=1; continue; }
    run "${first[pick]:0:10}" "$b" "$@"
    steps_of[$p]+="${first[pick]} "
    bad=
    for e in "$@"; do
      case ${out[${first[pick]:0:10}|$e]:-ERROR} in ERROR* | MISSING*) skip[$pick]=1 ;; FAIL*) bad=1 ;; esac
    done
    [ -n "${skip[$pick]:-}" ] && continue
    if [ -n "$bad" ]; then hi=$pick; else lo=$pick; fi
  done
  if ((hi - lo > 1)); then
    first_bad[$p]="UNRESOLVED: in ${first[lo + 1]:0:10}..${first[hi]:0:10} (untestable steps)"
  else
    first_bad[$p]="${first[hi]} $(git log -1 --format=%s "${first[hi]}")"
  fi
  log "  $p first bad: ${first_bad[$p]}"
}

if [ -n "$bisect" ]; then
  declare -A sole
  for e in "${E[@]}"; do
    read -ra mv <<<"${movers[$e]:-}"
    # only failures: a pin also moves passing entries (often better), not worth a bisect
    [ ${#mv[@]} = 1 ] && [[ ${out[${mv[0]}|$e]} == FAIL* ]] && sole[${mv[0]}]+="$e "
  done
  for p in "${!sole[@]}"; do
    read -ra es <<<"${sole[$p]}"
    bisect_pin "$p" "${es[@]}"
  done
fi
