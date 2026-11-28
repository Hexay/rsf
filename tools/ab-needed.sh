#!/usr/bin/env bash
# Whether a change needs a byte A/B (tools/ab-bytes.sh), from `porttags select` (docs/net/replay/REGRESS.md § Selective gate).
# usage: tools/ab-needed.sh <base> <head>   (run inside the checkout; PORTTAGS=<bin> overrides the porttags binary)
# A/B needed: the entries to A/B on stdout, one per line, the reasons on stderr, exit 0 (ALL = every entry).
# Not needed: `skip: <reason>` on stdout, exit 3: no changed tag is in any entry's coverage (rng_canary entries'
# included), each uncovered one is new since <base>, and no entry toml changed. The merge wave's byte ratchet
# (MERGING.md § Byte ratchet) still checks it.
set -uo pipefail
[ $# = 2 ] || { sed -n '3p' "$0" >&2; exit 2; }
top=$(git rev-parse --show-toplevel) || exit 2
cd "$top" || exit 2
pt=${PORTTAGS:-target/sim/porttags}
[ -x "$pt" ] || pt=/srv/agents/work/rustframework/target/sim/porttags
[ -x "$pt" ] || { echo "ab-needed: no porttags binary (cargo build --profile sim -p porttags)" >&2; exit 2; }
err=$(mktemp)
trap 'rm -f "$err"' EXIT
out=$("$pt" select -v --base "$1" --head "$2" 2>"$err") || { tail -n 3 "$err" >&2; exit 2; }
all() { echo "ab-needed: ALL: $1" >&2; ls data/regress/*.toml | sed 's#.*/##; s#\.toml$##'; exit 0; }
[ "$out" = ALL ] && all "$(sed -n 's/^porttags select: ALL //p' "$err")"
# -v: "  tags: …", then "  <entry>: <why>" per picked entry
tags=$(sed -n 's/^  tags: //p' "$err")
# Gotcha: a tag in no coverage is either never replayed or only now instrumented (800088ffc added #[hit] to a
# running fn); only a tag new since base (a new port fn, its callers' changes select on their own) proves the former
if [ -n "$tags" ]; then
  hits=$(jq -r '.hits[]?' out/regress/*/coverage.json 2>/dev/null | sort -u)
  for t in $tags; do
    grep -qxF -e "$t" <<<"$hits" && continue
    git grep -q -F -e "port: $t" -e "\"$t\"" "$1" -- crates 2>/dev/null &&
      all "$t is in the code at $1 but in no entry's coverage (newly instrumented?)"
  done
fi
mapfile -t need < <(awk '/^  tags: / { on = 1; next } on && /^  [^ ]+: / { e = $1; sub(/:$/, "", e); w = $0; sub(/^  [^ ]+: /, "", w); print e "\t" w }' "$err" |
  while IFS=$'\t' read -r e why; do
    case $why in
      rng_canary)
        # a canary is picked regardless; it needs the A/B only when its coverage holds a changed tag
        [ -n "$tags" ] && jq -e --arg t "$tags" '($t | split(" ")) as $c | any(.hits[]?; . as $h | $c | index($h))' \
          "out/regress/$e/coverage.json" >/dev/null 2>&1 && echo "$e covers a changed fn (rng_canary)" ;;
      "no coverage" | "no rsf-io coverage") [ -n "$tags" ] && echo "$e $why" ;;
      *) echo "$e $why" ;;
    esac
  done)
if [ ${#need[@]} = 0 ]; then
  n=$(wc -w <<<"$tags")
  gated=$(grep "off in replay's" "$err" | sort -u | wc -l)
  [ "$gated" -gt 0 ] && grep "off in replay's" "$err" | sort -u | head -n 3 | sed 's/^ */ab-needed: /' >&2
  if [ "$n" = 0 ] && [ "$gated" -gt 0 ]; then echo "skip: $gated changed file(s) cfg'd off in replay's build (porttags gating.rs)"
  elif [ "$n" = 0 ]; then echo "skip: the diff reaches no port fn the replay runs (tests, tooling, other binaries)"
  else echo "skip: $n changed tag(s), none in any entry's coverage (unwired or not replayed)"; fi
  exit 3
fi
printf '%s\n' "${need[@]}" | sed 's/^/ab-needed: /' >&2
printf '%s\n' "${need[@]}" | cut -d' ' -f1
