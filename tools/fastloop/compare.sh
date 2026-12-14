#!/usr/bin/env bash
# Is an overlay result the full build's? Every vector's raw observation, byte for byte (docs/net/FN-CHECK.md § Trust).
# usage: tools/fastloop/compare.sh landed <sha>           <sha>'s changes as an overlay on the previous artifact, against <sha>'s
#        tools/fastloop/compare.sh fns <sha> all|<file>…  every fn of each file recompiled unchanged on <sha>'s artifact
#        tools/fastloop/compare.sh normal <sha>           <sha>'s artifact against its normal build's status (vecstatus-after.sh)
#        tools/fastloop/compare.sh after <sha>            all three, `fns` on 3 of its changed files (vecstatus-after.sh)
# Results: out/fn-check/compare.tsv (time, sha, what, result). A difference also writes out/fn-check/DIFFERS.<sha>.<what>,
# which every fn-check.sh run prints until the file is gone, and exits 1.
set -uo pipefail
here=$(cd "$(dirname "$0")/.." && pwd)
base=$(dirname "$(git -C "$here" rev-parse --path-format=absolute --git-common-dir)")
[ $# -ge 2 ] || { sed -n '3,5p' "$0" >&2; exit 2; }
mode=$1
sha=$(git -C "$base" rev-parse -q --verify "$2^{commit}") || exit 2
shift 2
area=$base/out/fn-check
art=$area/art/$sha
w=$area/compare/${sha:0:9}
[ -f "$art/ready" ] || { echo "compare: no artifact for ${sha:0:9}" >&2; exit 2; }
mkdir -p "$w"
exec 7<"$art/ready" && flock -s 7
rc=0
export FASTLOOP_PORT=$here/../crates/rsf-port/src
light() { "$here/locked.sh" light "$@"; }
note() { # note <what> <result> [<evidence dir>]
  printf '%s\t%s\t%s\t%s\n' "$(date -Is)" "${sha:0:9}" "$1" "$2" | tee -a "$area/compare.tsv"
  case $2 in DIFFERS*) rc=1; printf '%s\n%s\n' "$2" "${3:-$w}" >"$area/DIFFERS.${sha:0:9}.${1//[\/ ]/_}" ;; esac
}
run() { # run <bin> <out prefix>: every vector of <sha>
  rm -f "$2.jsonl" "$2.obs"
  light env FASTLOOP_ROOT="$art" FASTLOOP_VECTORS="$art/data/vectors/server" RSF_VECTORS= RSF_VECTORS_OUTCOMES="$2.jsonl" \
    FASTLOOP_OBS="$2.obs" "$1" >"$2.log" 2>&1
}
# judge <what> <artifact> <overlay dir>: builds the dir's ov.rs, runs it, compares it with <sha>'s own run
judge() {
  local r
  light "$art/tool/ov-build.sh" "$2" "$here/.." "$3/ov.rs" "$3/ov" 2>"$3/build.log" ||
    { note "$1" "no-compile $(grep -m1 '^error' "$3/build.log")"; return; }
  run "$3/ov" "$3/new" || { note "$1" "crash $(grep -m1 -A1 panicked "$3/new.log" | tail -n 1)"; return; }
  r=$(python3 -I "$art/tool/report.py" "$art/all.jsonl" "$3/new.jsonl" "$art/all.obs" "$3/new.obs" --all | tail -n 1)
  case $r in *" 0 of "*" observations differ") note "$1" "same" ;; *) note "$1" "DIFFERS $r" "$3" ;; esac
}

case $mode in
  after)
    python3 -I "$here/fastloop/stats.py" >"$area/refusals.txt" 2>&1
    "$0" normal "$sha"; rc=$?
    "$0" landed "$sha" || rc=1
    mapfile -t files < <(grep '^crates/rsf-server/src/.*\.rs$' "$w/changed.txt" 2>/dev/null | sed 's,^crates/rsf-server/src/,,' | shuf -n 3)
    [ ${#files[@]} = 0 ] || "$0" fns "$sha" "${files[@]}" || rc=1 ;;
  normal)
    n=$base/out/vecstatus/${sha:0:12}/server.json
    [ -f "$n" ] || { note normal "no status"; exit 0; }
    if python3 -I -c 'import json,sys; sys.exit(json.load(open(sys.argv[1])) != json.load(open(sys.argv[2])))' "$n" "$art/all.status.json"; then
      note normal same
    else
      note normal "DIFFERS $n vs $art/all.status.json"
    fi ;;
  landed)
    prev=
    for a in $(ls -dt "$area"/art/*/); do
      p=$(basename "$a")
      [ "$p" != "$sha" ] && [ -f "$a/ready" ] && git -C "$base" merge-base --is-ancestor "$p" "$sha" && { prev=$p; break; }
    done
    [ -n "$prev" ] || { note landed "no earlier artifact"; exit 0; }
    src=crates/rsf-server/src
    git -C "$base" diff --name-only --no-renames "$prev" "$sha" >"$w/changed.txt"
    mapfile -t files < <(grep "^$src/.*\.rs$" "$w/changed.txt" | sed "s,^$src/,,")
    [ ${#files[@]} != 0 ] || { note "landed" "no rsf-server change since ${prev:0:9}"; exit 0; }
    other=$(sort "$area/art/$prev/inputs.txt" | comm -12 - <(sort "$w/changed.txt") | grep -vm1 "^$src/.*\.rs$")
    [ -z "$other" ] || { note landed "refused: $other"; exit 0; }
    mkdir -p "$w/landed"
    "$art/tool/fastloop" overlay "$area/art/$prev/modmap.tsv" "$area/art/$prev/src" "$art/src" "$w/landed/ov.rs" "${files[@]}" >"$w/landed/log" 2>&1 ||
      { note landed "refused: $(grep -m1 -E '^(FULL|fastloop)' "$w/landed/log")"; exit 0; }
    judge "landed ${prev:0:9}..${sha:0:9}" "$area/art/$prev" "$w/landed" ;;
  fns)
    [ "${1:-}" != all ] || mapfile -t files < <(awk -F'\t' '$3 == "" { print $1 }' "$art/modmap.tsv")
    [ "${1:-}" = all ] || files=("$@")
    for f in "${files[@]}"; do
      o=$w/fns/$(tr '/' '_' <<<"${f%.rs}")
      mkdir -p "$o"
      FASTLOOP_ALL=1 "$art/tool/fastloop" overlay "$art/modmap.tsv" "$art/src" "$art/src" "$o/ov.rs" "$f" >"$o/log" 2>&1 ||
        { note "fns $f" "refused: $(grep -m1 -E '^(FULL|fastloop)' "$o/log")"; continue; }
      grep -q '^overlay: 0 fns' "$o/log" && grep -q '__DROPS: .*&\[\];' "$o/ov.rs" && { "$here/rm-out.sh" "$o"; continue; }
      judge "fns $f" "$art" "$o"
      # 0.3 GB each; the log and the observations of a difference stay
      "$here/rm-out.sh" "$o/ov" "$o/ov.inc"
      [ -e "$area/DIFFERS.${sha:0:9}.fns_${f//\//_}" ] || "$here/rm-out.sh" "$o"
    done ;;
  *) sed -n '3,5p' "$0" >&2; exit 2 ;;
esac
exit $rc
