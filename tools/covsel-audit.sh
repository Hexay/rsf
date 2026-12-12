#!/usr/bin/env bash
# Retro-checks `porttags select --strict` (tools/ab-covsel.sh's selection) against every recorded full A/B
# (out/ab-full/<branch>@<B sha> → its --out dir): a DIFF entry the selection would skip is a miss. Needs each DIFF
# entry's kept A run dir (its coverage.json). A = merge-base(B, master's first-parent tip at the A/B's time).
# usage: tools/covsel-audit.sh [-j N] [PORTTAGS]   (run inside a checkout; one line per A/B, then the totals)
# Line: <record> A=<sha> diff=<n> sel=ALL|<picked>/<entries> miss=<n> [<missed entries>] | <record> skipped: <why>
# <picked> is approximate: a same entry's A run dir is gone, so out/regress's newest coverage stands in for it.
set -uo pipefail
top=$(git rev-parse --show-toplevel) || exit 2
cd "$top" || exit 2
if [ "${1:-}" = --one ]; then
  pt=$2 rec=$3
  name=${rec#out/ab-full/}
  skip() { echo "$name skipped: $1"; exit 0; }
  read -r t keep <"$rec" 2>/dev/null || skip "unreadable record"
  b=${rec##*@} s=$keep/summary.txt
  [ -s "$s" ] || skip "no summary"
  git cat-file -e "$b^{commit}" 2>/dev/null || skip "B unknown"
  tip=$(git rev-list -1 --first-parent --before="@$t" origin/master) && a=$(git merge-base "$b" "$tip") || skip "no merge base"
  [ "$a" != "$b" ] || skip "B was on master then, A unknown"
  mapfile -t diff < <(awk '$1 == "DIFF" { print $2 }' "$s")
  lack=$(for e in "${diff[@]}"; do [ -s "$keep/a/$e/coverage.json" ] || echo "$e"; done)
  [ -z "$lack" ] || skip "no A coverage for $(wc -w <<<"$lack") DIFF entries"
  err=$(mktemp)
  trap 'rm -f "$err"' EXIT
  sel=$("$pt" select --strict -v --base "$a" --head "$b" --coverage "$keep/a" 2>"$err") || skip "select failed: $(tail -n 1 "$err")"
  entries=$(wc -l <"$s")
  if [ "$sel" = ALL ]; then
    echo "$name A=${a:0:9} diff=${#diff[@]} sel=ALL miss=0 ($(sed -n 's/^porttags select: ALL [0-9]* entries //p' "$err" | cut -c1-120))"
    exit 0
  fi
  tags=$(sed -n 's/^  tags: //p' "$err" | tr ' ' '\n' | grep .)
  picked=0
  for e in $(awk '{ print $2 }' "$s"); do
    if [ -s "$keep/a/$e/coverage.json" ]; then
      grep -qxF "$e" <<<"$sel" && picked=$((picked + 1))
    elif [ ! -s "out/regress/$e/coverage.json" ] || [ ! -f "data/regress/$e.toml" ] || grep -q '^rng_canary *= *true' "data/regress/$e.toml"; then
      picked=$((picked + 1))
    elif [ -n "$tags" ] && jq -r '.hits[]?' "out/regress/$e/coverage.json" | grep -xF -f <(echo "$tags") >/dev/null; then
      picked=$((picked + 1))
    fi
  done
  miss=$(for e in "${diff[@]}"; do grep -qxF "$e" <<<"$sel" || echo "$e"; done | paste -sd,)
  echo "$name A=${a:0:9} diff=${#diff[@]} sel=$picked/$entries miss=$(tr ',' '\n' <<<"$miss" | grep -c .) $miss"
  exit 0
fi
j=4
[ "${1:-}" = -j ] && { j=$2; shift 2; }
pt=${1:-$(tools/porttags-build.sh)} || exit 2
ls -d out/ab-full/*@* | xargs -P "$j" -n 1 "$0" --one "$pt" | tee "${TMPDIR:-/tmp}/covsel-audit.$$"
awk '/ skipped: / { s++; next }
  { n++; split($4, p, "[=/]"); if (p[2] != "ALL") { k++; saved += p[3] - p[2]; total += p[3] } sub("miss=", "", $5); m += $5 }
  END { printf "covsel-audit: %d full A/Bs checked (%d skipped), %d narrowed, %d missed DIFF entries; narrowed ones skip ~%d of %d B replays\n", n, s, k, m, saved, total }' \
  "${TMPDIR:-/tmp}/covsel-audit.$$"
rm -f "${TMPDIR:-/tmp}/covsel-audit.$$"
