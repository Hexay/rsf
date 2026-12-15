#!/usr/bin/env bash
# This checkout's rsf-server edits, checked on their vectors in seconds without building rsf-server (docs/net/FN-CHECK.md).
# For iterating only: what counts is the normal build (tools/vector-check.sh, tools/ship.sh).
# usage: tools/fn-check.sh [--emit] [--vectors <dir or .jsonl>]… [--tree <checkout>] [<fn substring>[,<substring>…]]
#   no filter: every vector (about 20 s); --emit: the emitted bodies in place of the hand ports;
#   --vectors: those instead of data/vectors/server (a capture's or a generated set under out/);
#   --tree: that checkout instead of the script's own (a slot whose base has no fn-check.sh yet)
# exit: 0 no vector lost its pass, 1 some did, 2 usage or setup, 3 refused: needs the normal build, 4 no artifact fits,
#   5 the changed fns don't compile, 6 the run crashed, 79 no memory slot: not run
set -uo pipefail
self=$(realpath "$0")
root=$(dirname "$(dirname "$self")")
emit= filter= vecs=
orig=("$@")
while [ $# -gt 0 ]; do
  case $1 in
    --emit) emit=1 ;;
    --tree) root=$(git -C "${2:-}" rev-parse --show-toplevel) || exit 2; shift ;;
    --vectors)
      p=$(realpath -e "${2:-}" 2>/dev/null) || { echo "fn-check: no vectors at '${2:-}'" >&2; exit 2; }
      vecs+=${vecs:+:}$p; shift ;;
    -*) sed -n '4,10p' "$self" >&2; exit 2 ;;
    *) [ -z "$filter" ] || { echo "fn-check: one filter; join several with commas" >&2; exit 2; }; filter=$1 ;;
  esac
  shift
done
base=$(dirname "$(git -C "$root" rev-parse --path-format=absolute --git-common-dir)")
area=$base/out/fn-check
t0=$(date +%s%N)
ms() { echo $((($(date +%s%N) - t0) / 1000000)); }

if [ -z "${FN_CHECK_HELD:-}" ]; then
  export FN_CHECK_HELD=1
  exec "$(dirname "$self")/locked.sh" light "$self" "${orig[@]}"
fi
mkdir -p "$area" || exit 2

# one line per run; tools/fastloop/stats.py sums them by outcome and refusal reason
why=
trap 'rc=$?; printf "%s\t%s\t%s\t%s\t%s\t%s\t%s\n" "$(date -u -Is)" "$(basename "$root")" "${sha:0:9}" $rc "$(ms)" "$filter" "$why" >>"$area/runs.tsv"; exit $rc' EXIT

# the nearest ancestor of HEAD that has an artifact
sha= best=
for a in "$area"/art/*/ready; do
  s=$(basename "$(dirname "$a")")
  [ -f "$a" ] && git -C "$root" merge-base --is-ancestor "$s" HEAD 2>/dev/null || continue
  n=$(git -C "$root" rev-list --count "$s..HEAD")
  { [ -z "$best" ] || [ "$n" -lt "$best" ]; } && best=$n sha=$s
done
fork=$(git -C "$root" merge-base HEAD origin/master 2>/dev/null)
build_fork() { # the artifact of HEAD's fork from origin/master, then this run again on it
  echo "fn-check: $1; building ${fork:0:9}'s artifact (up to 6 min), then running"
  until "$(dirname "$self")/fn-artifact.sh" "$fork" >"$area/artifact.$(basename "$root").log" 2>&1; rc=$?; [ $rc != 75 ]; do flock "$area/.art.lock" true; done
  [ $rc = 0 ] || { tail -n 3 "$area/artifact.$(basename "$root").log"; echo "fn-check: artifact build for ${fork:0:9} failed" >&2; exit 2; }
  # fds 6/7 hold this checkout's work lock and the old artifact's share: the re-exec would wait on itself
  exec 6>&- 7<&-
  FN_CHECK_REBUILT=1 exec "$self" "${orig[@]}"
}
[ -z "$sha" ] && [ -n "$fork" ] && [ -z "${FN_CHECK_REBUILT:-}" ] && build_fork "no artifact is an ancestor of HEAD"
if [ -z "$sha" ]; then
  echo "fn-check: no artifact is an ancestor of HEAD. Merge origin/master, or use the normal build. Artifacts, newest first:" >&2
  for a in $(ls -dt "$area"/art/*/ 2>/dev/null); do git -C "$root" log -1 --format='  %h %cr %s' "$(basename "$a")" >&2; done
  exit 4
fi
art=$area/art/$sha
exec 7<"$art/ready" && flock -s 7
[ -f "$art/ready" ] || { echo "fn-check: ${sha:0:9}'s artifact was just dropped; run again" >&2; exit 2; }
d=$area/work/$(basename "$root")
mkdir -p "$d" || exit 2
touch "$d"
exec 6>"$d/.lock" && flock 6
for f in "$area"/DIFFERS.*; do
  [ -e "$f" ] && echo "fn-check: WARNING an overlay result differed from the full build's, don't trust this until it is explained: $f"
done

# this checkout against the artifact's sha: committed, uncommitted and untracked
src=crates/rsf-server/src
{ git -C "$root" diff --name-only --no-renames "$sha" -- && git -C "$root" ls-files --others --exclude-standard -- crates; } | sort -u >"$d/changed.txt"
mapfile -t files < <(grep "^$src/.*\.rs$" "$d/changed.txt" | sed "s,^$src/,,")
whose() { # whose <path>: names an edit that landed on master, not made here
  [ -n "$fork" ] && git -C "$root" ls-files --error-unmatch -- "$1" >/dev/null 2>&1 && git -C "$root" diff --quiet "$fork" -- "$1" &&
    echo " (landed on master since the artifact ${sha:0:9}, not your edit)"
}
{
  sort "$art/inputs.txt" | comm -12 - "$d/changed.txt" | grep -v "^$src/.*\.rs$" | while read -r f; do
    echo "FULL $f: compiled into the artifact; only rsf-server's fns can be overlaid"
  done
  : >"$d/ov.rs.new"
  [ ${#files[@]} = 0 ] || "$art/tool/fastloop" overlay "$art/modmap.tsv" "$art/src" "$root/$src" "$d/ov.rs.new" "${files[@]}" 2>&1
} >"$d/overlay.log"
if grep -q '^fastloop: ' "$d/overlay.log"; then
  grep '^fastloop: ' "$d/overlay.log" >&2
  exit 5
fi
landed=0
while IFS= read -r l; do f=${l%%: *}; [ -e "$root/$src/$f" ] && f=$src/$f; [ -n "$(whose "$f")" ] && landed=1; done < <(sed -n 's/^FULL //p' "$d/overlay.log")
[ $landed = 1 ] && [ -z "${FN_CHECK_REBUILT:-}" ] && build_fork "artifact ${sha:0:9} predates master's changes"
if grep -q '^FULL ' "$d/overlay.log"; then
  echo "fn-check: REFUSED, not run. These edits need the normal build (tools/vector-check.sh):"
  while IFS= read -r l; do
    f=${l%%: *}
    [ -e "$root/$src/$f" ] && f=$src/$f
    l=$l$(whose "$f")
    echo "  $l"
    why+=${why:+ | }${l//$'\t'/ }
  done < <(sed -n 's/^FULL //p' "$d/overlay.log")
  exit 3
fi
fns=$(sed -n 's/^overlay: \([0-9]*\) .*/\1/p' "$d/overlay.log")
echo "fn-check: artifact ${sha:0:9}, ${#files[@]} rsf-server files changed, ${fns:-0} fns"

bin=$art/base
if [ "${fns:-0}" != 0 ] || [ ${#files[@]} != 0 ]; then
  bin=$d/ov
  mv "$d/ov.rs.new" "$d/ov.rs"
  if ! "$art/tool/ov-build.sh" "$art" "$root" "$d/ov.rs" "$bin" 2>"$d/build.log"; then
    # `--> …/ov.rs:<line>` → the file and line it was copied from
    awk -v src="$src/" 'NR == FNR { if ($1 == "//@") { split($2, a, ":"); at[FNR] = a[1]; ln[FNR] = a[2] } last = FNR; next }
      match($0, /--> .*ov\.rs:[0-9]+/) { split(substr($0, RSTART), p, ":"); for (i = p[2] + 0; i > 0 && !(i in at); i--); if (i) sub(/--> .*/, "--> " src at[i] ":" ln[i] + p[2] - i - 1) }
      /^warning/ { skip = 1 } /^error/ { skip = 0 } !skip' "$d/ov.rs" "$d/build.log" | head -n 60
    echo "fn-check: the changed fns don't compile ($(ms) ms; $d/build.log). If the code is right, it is the overlay's limit: use the normal build."
    exit 5
  fi
fi
built=$(ms)

root_vecs=${vecs:-$root/data/vectors/server}
run() { # run <bin> <out prefix>
  rm -f "$2.jsonl" "$2.obs"
  FASTLOOP_ROOT=$art FASTLOOP_VECTORS=$root_vecs RSF_VECTORS=$filter RSF_VECTORS_OUTCOMES=$2.jsonl FASTLOOP_OBS=$2.obs \
    ${emit:+env RSF_VECTORS_EMIT=1} "$1" >"$2.log" 2>&1
}
# the artifact's own run of these vectors, kept until the vectors, the filter or the artifact change
key=$({ echo "$sha $emit $filter $root_vecs"; tr ':' '\n' <<<"$root_vecs" | while read -r p; do find "$p" -name '*.jsonl' -printf '%p %s %T@\n'; done | sort; } | sha1sum | cut -c1-16)
b=$d/base.$key
if [ -z "$filter$vecs$emit" ] && [ -f "$art/all.obs" ] && git -C "$root" diff --quiet "$sha" -- data/vectors/server &&
  [ -z "$(git -C "$root" ls-files --others --exclude-standard -- data/vectors/server)" ]; then
  b=$art/all
elif [ ! -f "$b.ok" ]; then
  rm -f "$d"/base.*
  run "$art/base" "$b" && touch "$b.ok" || { tail -n 5 "$b.log"; echo "fn-check: the artifact's own run failed ($b.log)" >&2; exit 2; }
fi
if [ "$bin" = "$art/base" ]; then
  n=$b
else
  n=$d/new
  run "$bin" "$n" || { tail -n 8 "$n.log"; echo "fn-check: the run crashed ($n.log)"; exit 6; }
fi
[ -s "$n.jsonl" ] || { echo "fn-check: no vector matches '${filter}' in $root_vecs"; exit 2; }
python3 -I "$art/tool/report.py" "$b.jsonl" "$n.jsonl" "$b.obs" "$n.obs" $([ -n "$filter$vecs" ] || echo --all)
rc=$?
grep -q "^$src/emit/" "$d/changed.txt" && [ -z "$emit" ] && echo "fn-check: emit/ changed, and this ran the hand ports where both exist; --emit runs the emitted bodies"
if grep -vE '^data/(vectors|regress|tracked|vector-probes|scenarios)/' "$d/changed.txt" | grep -q '^data/'; then
  echo "fn-check: data/ edits other than vectors aren't seen: the bench read the artifact's data/"
fi
echo "fn-check: $(ms) ms, of which overlay build $built ms"
exit $rc
