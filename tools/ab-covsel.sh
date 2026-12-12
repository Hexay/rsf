#!/usr/bin/env bash
# B-side selection for tools/ab-bytes.sh (docs/net/replay/REGRESS.md § Coverage-selected A/B): an entry whose cached A
# coverage reaches no fn that the diff A..B changes replays on neither side, and its cached A outputs stand for B's.
# Only a changed line inside a port fn selects by tag (`porttags select --strict`); anything else replays every
# entry. Retro-check against kept full A/Bs: tools/covsel-audit.sh.
# usage: tools/ab-covsel.sh <out file> <replay-A> <replay-B> <entry>…   (queue time) writes `<entry> <A key>` per
#          skippable entry to <out file> (empty: replay all), the reason on stderr
#        tools/ab-covsel.sh --held <file> <replay-A> <entry>…   the listed entries whose A key still matches
#          (run in the replay's cwd)
set -uo pipefail
if [ "${1:-}" = --held ]; then
  f=$2 a=$3
  shift 3
  [ -s "$f" ] || exit 0
  env -u RSF_LTO "$a" regress key "$@" 2>/dev/null | grep -xF -f "$f" | cut -d' ' -f1
  exit 0
fi
[ $# -ge 4 ] || { sed -n '6,9p' "$0" >&2; exit 2; }
out=$1 a=$2 b=$3
shift 3
: >"$out" || exit 2
top=$(git rev-parse --show-toplevel) || exit 0
cd "$top" || exit 0
cmp -s "$a" "$b" && exit 0
# the commit a binary was built from; empty when dirty
rev() { "$1" --build-info 2>/dev/null | grep '"dirty":false' >/dev/null && "$1" --build-info | grep -o '"commit":"[0-9a-f]*"' | cut -d'"' -f4; }
ra=$(rev "$a") rb=$(rev "$b")
no() { echo "ab-covsel: every entry replays: $1" >&2; exit 0; }
[ -n "$ra" ] && [ -n "$rb" ] || no "a side's binary is dirty or has no build info"
# select diffs merge-base..B: with A not B's ancestor, A's own changes would go unseen
git merge-base --is-ancestor "$ra" "$rb" 2>/dev/null || no "A ${ra:0:9} is not an ancestor of B ${rb:0:9}"
pt=$(tools/porttags-build.sh 2>/dev/null) || no "porttags didn't build"
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
declare -A ka
while read -r e k; do ka[$e]=$k; done < <(env -u RSF_LTO "$a" regress key "$@" 2>/dev/null)
for e in "$@"; do
  s=out/ab-cache/$e/${ka[$e]:-none}.sums
  [ -s "$s" ] || continue
  h=$(awk '$1 == "coverage.json" { print $2 }' "$s")
  [ -n "$h" ] && [ -s "out/ab-cache/$e/$h.cov.gz" ] || continue
  mkdir -p "$tmp/$e" && zcat "out/ab-cache/$e/$h.cov.gz" >"$tmp/$e/coverage.json"
done
sel=$("$pt" select --strict --base "$ra" --head "$rb" --coverage "$tmp" 2>"$tmp/err") || no "porttags select failed: $(tail -n 1 "$tmp/err")"
[ "$sel" = ALL ] && no "$(sed -n 's/^porttags select: ALL [0-9]* entries //p' "$tmp/err")"
for e in "$@"; do [ -s "$tmp/$e/coverage.json" ] && ! grep -qxF "$e" <<<"$sel" && echo "$e ${ka[$e]}"; done >"$out"
echo "ab-covsel: $(wc -l <"$out") of $# entries reach no fn ${ra:0:9}..${rb:0:9} changes (cached A coverage); neither side replays them" >&2
