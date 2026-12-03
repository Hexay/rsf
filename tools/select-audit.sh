#!/usr/bin/env bash
# Audits `porttags select` against what waves actually moved: for each of the last N waves with a byte ratchet
# (out/merge-wave/*/bytes.txt), select on <previous wave head>..<wave head> (this porttags, the wave's tree, today's
# coverage) vs the entries the ratchet saw change. A miss is a changed entry select didn't pick (or ALL).
# usage: tools/select-audit.sh [N=133] [worktree=../rf-audit]   (PORTTAGS=<bin> overrides this checkout's porttags)
# Output: one `<wave> <base>..<head> picked=<n|ALL> changed=<n> miss=<n> [<missed>] [why=<ALL reason>]` line per wave,
# then a total. Exit 1 on any miss. A wave whose truth install moved bytes shows as misses no code select can see.
set -uo pipefail
n=${1:-133}
top=$(git rev-parse --show-toplevel) || exit 2
cd "$top" || exit 2
wt=$(realpath -m "${2:-$top/../rf-audit}")
pt=${PORTTAGS:-$(tools/porttags-build.sh)} || exit 2
[ -d "$wt" ] || { git worktree add -q --detach "$wt" HEAD && ln -s "$(realpath out)" "$wt/out"; } || exit 2
waves=$(ls -d out/merge-wave/*/ | while read -r d; do [ -s "$d/bytes.txt" ] && [ -s "$d/head" ] && echo "${d%/}"; done | tail -n "$n")
tot=0 miss=0 all=0
for w in $waves; do
  head=$(cat "$w/head")
  base=$(tools/wave-hashes.sh prev "$head^" 2>/dev/null) || { echo "${w##*/} no earlier wave hashes"; continue; }
  base=${base##*/}
  git -C "$wt" checkout -q -f --detach "$head" 2>/dev/null || { echo "${w##*/} can't check out $head"; continue; }
  # today's unread list, as today's porttags: the rules under audit, not the wave's
  cp data/replay-unread.txt "$wt/data/replay-unread.txt"
  changed=$(awk '/^changed /{ sub(":", "", $2); print $2 }' "$w/bytes.txt" | sort -u)
  picked=$(cd "$wt" && "$pt" select -v --base "$base" --head "$head" 2>"$wt.err" | sort -u)
  why=
  if [ "$picked" = ALL ]; then
    m=0 all=$((all + 1)) why=$(sed -n 's/^  ALL: //p' "$wt.err" | paste -sd'|' -)
    p=ALL
  else
    missed=$(comm -23 <(echo "$changed" | grep .) <(echo "$picked" | grep .))
    m=$(grep -c . <<<"$missed")
    p=$(grep -c . <<<"$picked")
  fi
  tot=$((tot + 1)) miss=$((miss + m))
  echo "${w##*/} ${base:0:9}..${head:0:9} picked=$p changed=$(grep -c . <<<"$changed") miss=$m${missed:+ [$(echo $missed)]}${why:+ why=$why}"
  missed=
done
echo "select-audit: $tot waves, $all ALL, $miss missed entries"
# misses the waves themselves saw, with that day's porttags (merge-wave.sh `WAVE WARN select-miss`)
[ -s out/merge-wave/select-miss.log ] && tail -n "$n" out/merge-wave/select-miss.log | sed 's/^/wave-logged select-miss: /'
[ "$miss" = 0 ]
