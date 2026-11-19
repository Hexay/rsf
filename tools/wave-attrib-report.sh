# Sourced by tools/wave-attrib.sh: writes <wave>/attribution-auto.md from `out`, `movers` and
# `first_bad`. A cell is "=" when the numbers equal base's, else only the fields that differ.
delta() { # <base outcome> <outcome>
  local b=${1#* } o=${2#* } bf of i r=()
  [ -n "$2" ] || { echo "not run"; return; }
  case $2 in ERROR* | MISSING*) echo "${2:0:80}"; return ;; esac
  [ "$b" = "$o" ] && { echo "="; return; }
  IFS=, read -ra bf <<<"$b"
  IFS=, read -ra of <<<"$o"
  for i in "${!of[@]}"; do [ "${of[i]}" = "${bf[i]:-}" ] || r+=("${of[i]# }"); done
  local IFS=,
  echo "**${r[*]}**"
}

md=$wave/attribution-auto.md
{
  echo "# Wave attribution (tools/wave-attrib.sh): $stamp"
  echo
  echo "base \`${base:0:10}\`, merged \`${merged:0:10}\`; pins: $(for p in "${pins[@]}"; do printf '%s `%s` ' "$p" "${pin_of[$p]:0:10}"; done)"
  echo "Runs: \`$work/\`. Cells: base + pin's numbers, \"=\" = base's, else the fields that differ."
  echo
  printf '| entry | base | merged |'
  for p in "${pins[@]}"; do printf ' %s |' "$p"; done
  printf '\n|---|---|---|'
  for p in "${pins[@]}"; do printf -- '---|'; done
  echo
  for e in "${E[@]}"; do
    printf '| %s | %s | %s |' "$e" "${out[base|$e]:-not run}" "$(delta "${out[base|$e]:-}" "${out[merged|$e]:-}")"
    for p in "${pins[@]}"; do printf ' %s |' "$(delta "${out[base|$e]:-}" "${out[$p|$e]:-}")"; done
    echo
  done
  echo
  echo "## Verdict"
  echo
  for e in "${E[@]}"; do
    read -ra mv <<<"${movers[$e]:-}"
    same_merged=
    [ "$(nums "${out[merged|$e]:-x}")" = "$(nums "${out[base|$e]:-y}")" ] && same_merged=1
    v=
    [[ ${out[merged|$e]:-} == PASS* ]] && v="passes on merged here (a timeout or flake in the wave); "
    case ${#mv[@]} in
      0) if [ -n "$same_merged" ]; then v+="no pin moves it and merged = base: not reproduced (load, flake or a toml/pinned-file change)"
         else v+="no single pin moves it, merged does: an interaction between pins"; fi ;;
      1) fb=${first_bad[${mv[0]}]:-}
         [[ $fb == UNRESOLVED* ]] || fb=${fb:+first bad \`${fb:0:10}\` ${fb:41}}
         v+="moved by **${mv[0]}**${fb:+ — $fb}" ;;
      *) v+="moved by ${mv[*]}" ;;
    esac
    echo "- $e: $v"
  done
  for p in "${!first_bad[@]}"; do
    echo
    echo "## Bisect $p (base + each first-parent commit of base..${pin_of[$p]:0:10})"
    echo
    for s in ${steps_of[$p]:-}; do
      echo "- \`${s:0:10}\` $(git log -1 --format=%s "$s" | cut -c1-90)"
      for e in "${E[@]}"; do
        [ -n "${out[${s:0:10}|$e]:-}" ] && echo "  - $e: $(delta "${out[base|$e]:-}" "${out[${s:0:10}|$e]}")"
      done
    done
    echo
    echo "FIRST BAD: ${first_bad[$p]}"
  done
} >"$md"
log "wrote $md"
cat "$md"
