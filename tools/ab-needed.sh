#!/usr/bin/env bash
# Whether a change needs a byte A/B (tools/ab-bytes.sh), from `porttags select` (docs/net/replay/REGRESS.md § Selective gate).
# usage: tools/ab-needed.sh [--tripwire N] <base> <head>   (run inside the checkout; PORTTAGS=<bin> overrides the porttags binary)
# --tripwire N: N more entries select didn't pick, drawn from <head>'s sha (same head, same draw): select's tripwire.
# A/B needed: the entries to A/B on stdout, one per line, the reasons on stderr, exit 0.
# When select says ALL: still a targeted set (its coverage picks + at least 10 tripwire), never every entry; the
# wave measures the rest (MERGING.md § Declared entries: WAVE MOVED).
# Not needed: `skip: <reason>` on stdout, exit 3: no changed tag is in any entry's coverage (rng_canary entries'
# included), each uncovered one is new since <base>, and no entry toml changed. The merge wave's byte ratchet
# (MERGING.md § Byte ratchet) still checks it.
# tools/ab-needed.sh --draw N <head>: the tripwire draw alone, over the entries on stdin (tools/ship.sh's ALL fallback)
set -uo pipefail
# draw <n> <head sha>: n of stdin's entries, by sha256 of "<head> <entry>" (same head, same draw)
draw() { while read -r e; do echo "$(printf '%s %s' "$2" "$e" | sha256sum | cut -c1-16) $e"; done | sort | awk -v n="$1" 'NR <= n' | cut -d' ' -f2 | sort; }
if [ "${1:-}" = --draw ]; then
  [ $# = 3 ] || { sed -n '11p' "$0" >&2; exit 2; }
  draw "$2" "$(git rev-parse "$3")"
  exit
fi
trip=0
[ "${1:-}" = --tripwire ] && { trip=$2; shift 2; }
[ $# = 2 ] || { sed -n '3p' "$0" >&2; exit 2; }
top=$(git rev-parse --show-toplevel) || exit 2
cd "$top" || exit 2
pt=${PORTTAGS:-$(tools/porttags-build.sh)} || exit 2
[ -x "$pt" ] || { echo "ab-needed: no porttags binary at $pt" >&2; exit 2; }
err=$(mktemp)
trap 'rm -f "$err"' EXIT
"$pt" select -v --targeted --base "$1" --head "$2" >/dev/null 2>"$err" || { tail -n 3 "$err" >&2; exit 2; }
wide=$(sed -n 's/^porttags select: ALL //p' "$err")
all() { [ -n "$wide" ] || wide=$1; }
# -v: "  tags: …", then "  <entry>: <why>" per picked entry
tags=$(sed -n 's/^  tags: //p' "$err")
# Gotcha: a tag in no coverage is either never replayed or only now instrumented (800088ffc added #[hit] to a
# running fn); only a tag new since base (a new port fn, its callers' changes select on their own) proves the former
# The newest wave's union coverage (merge-wave.sh) taken at an ancestor of base: a tag already in the code at its head
# and not in it ran in no entry of a full regress, so it is not replayed rather than newly instrumented.
whead=
in_code() { git grep -q -F -e "port: $2" -e "\"$2\"" "$1" -- crates 2>/dev/null; }
if [ -n "$tags" ]; then
  hits=$(jq -r '.hits[]?' out/regress/*/coverage.json 2>/dev/null | sort -u)
  for w in $(ls -d out/merge-wave/2*/ 2>/dev/null | sort -r); do
    h=$(cat "$w/head" 2>/dev/null) && [ -s "$w/coverage.json" ] && git merge-base --is-ancestor "$h" "$1" 2>/dev/null || continue
    whead=$h
    hits=$(sort -u <(echo "$hits") <(jq -r '.hits[]?' "$w/coverage.json" 2>/dev/null))
    break
  done
  for t in $tags; do
    grep -qxF -e "$t" <<<"$hits" && continue
    [ -n "$whead" ] && in_code "$whead" "$t" && continue
    in_code "$1" "$t" && all "$t is in the code at $1 but in no entry's coverage (newly instrumented?)"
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
if [ ${#need[@]} = 0 ] && [ -z "$wide" ]; then
  n=$(wc -w <<<"$tags")
  if [ "$n" = 0 ]; then echo "skip: the diff reaches no port fn the replay runs (tests, tooling, other binaries)"
  else echo "skip: $n changed tag(s), none in any entry's coverage (unwired or not replayed)"; fi
  exit 3
fi
if [ -n "$wide" ]; then
  [ "$trip" -ge 10 ] || trip=10
  echo "ab-needed: ALL: $wide" >&2
  echo "ab-needed: A/B only the set below (coverage picks + $trip tripwire), never every entry." >&2
  echo "ab-needed: the wave measures the rest; a mover you didn't declare lands as WAVE MOVED <branch>: <entries> for you to explain (MERGING.md § Declared entries)" >&2
fi
[ ${#need[@]} = 0 ] || printf '%s\n' "${need[@]}" | sed 's/^/ab-needed: /' >&2
[ ${#need[@]} = 0 ] || printf '%s\n' "${need[@]}" | cut -d' ' -f1
if [ "$trip" -gt 0 ]; then
  h=$(git rev-parse "$2")
  ls data/regress/*.toml | sed 's#.*/##; s#\.toml$##' | grep -vxF -f <(printf '%s\n' "${need[@]}" | cut -d' ' -f1) |
    draw "$trip" "$h" | tee >(sed 's/^/ab-needed: tripwire /' >&2)
fi
exit 0
