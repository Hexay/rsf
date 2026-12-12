#!/usr/bin/env bash
# A failed wave's attribution (docs/net/replay/MERGING.md § Merging), from the merged checkout: each branch's committed
# ceilings for the failing entries, then those entries replayed with the base archive and each branch worktree's own
# binary (no rebuild), all judged by the merged tree's tomls.
# usage: tools/wave-attribution.sh <wave dir> <base sha> <jobs> <entry>[,<entry>…] <branch>=<ref>…   (writes <wave dir>/attribution.md)
set -uo pipefail
[ $# -ge 4 ] || { sed -n '5p' "$0" >&2; exit 2; }
log=$1 base=$2 jobs=$3
IFS=, read -r -a fails <<<"$4"
shift 4
declare -A ref_of=() wt_of=()
merged=()
for br in "$@"; do merged+=("${br%%=*}"); ref_of[${br%%=*}]=${br#*=}; done
report=$log/attribution.md
{
  echo "# Wave failures: ${fails[*]}"
  echo
  grep -E '^(FAIL|ERROR)' "$log/regress.txt" "$log/regress-retry.txt" "$log/accept.txt" 2>/dev/null | sed 's/^[^:]*://; s/^/    /'
  for e in "${fails[@]}"; do
    p=data/regress/$e.toml
    echo
    echo "## $e"
    echo
    echo "- base $(git rev-parse --short "$base"): $(git show "$base:$p" 2>/dev/null | grep '^max_' | tr '\n' ' ')"
    for b in "${merged[@]}"; do
      if git diff --quiet "$base...${ref_of[$b]}" -- "$p"; then echo "- $b: untouched"; else
        echo "- $b: $(git show "${ref_of[$b]}:$p" 2>/dev/null | grep '^max_' | tr '\n' ' ')"; fi
    done
  done
} >"$report"
while read -r k v; do
  case $k in worktree) w=$v ;; branch) wt_of[${v#refs/heads/}]=$w ;; esac
done < <(git worktree list --porcelain)
bins=()
[ -x "out/bin/$base/replay" ] && bins+=("base=out/bin/$base/replay")
for b in "${merged[@]}"; do
  x=${wt_of[$b]:-}/target/sim/replay
  [ -n "${wt_of[$b]:-}" ] && [ -x "$x" ] || { echo "- $b: no worktree binary" >>"$report"; continue; }
  info=$("$x" --build-info 2>/dev/null)
  case $info in *"\"commit\":\"$(git rev-parse "${ref_of[$b]}")\""*'"dirty":false'*) ;;
    *) echo "- $b: binary is not its pushed head ($info); numbers below are indicative" >>"$report" ;; esac
  # det entries run $x-physx (det/mod.rs physx_exe), rebuilt independently of $x
  if [ -x "$x-physx" ] && [ "$("$x-physx" --build-info 2>/dev/null | grep -o '"commit":"[0-9a-f]*"')" != "$(printf '%s' "$info" | grep -o '"commit":"[0-9a-f]*"')" ]; then
    echo "- $b: $x-physx is not $x's commit; its det entries will ERROR (tools/det-build.sh)" >>"$report"
  fi
  bins+=("$b=$x")
done
printf '\n## Each binary on the failing entries (merged tree'"'"'s ceilings)\n\n' >>"$report"
for kb in "${bins[@]}"; do
  echo "### ${kb%%=*}" >>"$report"
  tools/locked.sh gate "${kb#*=}" regress run -j "$jobs" "${fails[@]}" 2>&1 | grep -E '^(PASS|FAIL|ERROR|MISSING)' | sed 's/^/    /' >>"$report"
done
