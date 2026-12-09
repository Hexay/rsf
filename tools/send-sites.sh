#!/usr/bin/env bash
# Writes data/replay-send-sites.tsv, the send sites tools/replay/src/upstream.rs names: per client RPC or console
# command the regress reports' causes carry, `<name>\t<vanilla Type::Method,…>\t<ours rsf-server file,…>`.
# Vanilla's are the methods holding the name as a string literal (rsre xref strings), ours the files that do.
# usage: tools/send-sites.sh [build]   (default 26139947; names from out/regress/*/last-*/report.json)
set -euo pipefail
build=${1:-26139947}
top=$(git rev-parse --show-toplevel)
cd "$top"
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
find out/regress -mindepth 3 -maxdepth 3 -name report.json -path '*/last-*' -print0 |
  xargs -0 -r jq -r '.causes[]?.kind' 2>/dev/null |
  grep -oE '(missing|extra) (rpc|console) [a-z_][a-z0-9_.]*' | awk '{ print $3 }' | sort -u >"$tmp/names"
[ -s "$tmp/names" ] || { echo "send-sites: no rpc/console causes under out/regress" >&2; exit 1; }
alt=$(sed 's/[.]/\\./g' "$tmp/names" | paste -sd'|')
# `Type::Method(params)  "Literal"` rows
task rsre -- xref "$build" strings "(?i)^($alt)\$" 2>/dev/null |
  awk -F'  ' '/^[^ ].*  "/ { m = $1; sub(/\(.*/, "", m); s = $NF; gsub(/"/, "", s); print tolower(s) "\t" m }' |
  sort -u >"$tmp/vanilla"
git grep -o -i -E "\"($alt)\"" -- crates/rsf-server/src ':!crates/rsf-server/src/testing' |
  awk -F: '{ s = $NF; gsub(/"/, "", s); f = $1; sub(/^crates\/rsf-server\/src\//, "", f); print tolower(s) "\t" f }' |
  sort -u >"$tmp/ours"
join_by() { awk -F'\t' -v n="$1" '$1 == n { printf "%s%s", (c++ ? "," : ""), $2 }' "$2"; }
while read -r n; do
  printf '%s\t%s\t%s\n' "$n" "$(join_by "$n" "$tmp/vanilla")" "$(join_by "$n" "$tmp/ours")"
done <"$tmp/names" >data/replay-send-sites.tsv
echo "send-sites: $(wc -l <"$tmp/names") names, $(cut -f1 "$tmp/vanilla" | sort -u | wc -l) with a vanilla site, $(cut -f1 "$tmp/ours" | sort -u | wc -l) with ours -> data/replay-send-sites.tsv"
