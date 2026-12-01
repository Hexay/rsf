#!/usr/bin/env bash
# Which pin of a failed merge wave moves each failing entry (docs/net/REPLAY.md § Wave attribution).
# usage: tools/wave-attrib.sh <out/merge-wave/<stamp>> [--merged SHA [--merged-bin PATH]] [--entries "a b"] [--no-bisect]
# --merged-bin: an existing build of the merged sha (merge-wave's target/sim/replay), cached instead of a rebuild.
# Builds base, merged and base + each pin (one at a time, worktree ../rf-attrib, binaries cached in
# out/attrib/bin/<inputs key>/), runs the failing entries on each (`regress run -j 2`, judged by the
# merged tree's tomls in ../rf-attrib-judge), bisects a lone mover's first-parent commits
# (base + commit; when that conflicts, base + tip less the later own commits) and writes
# <wave>/attribution-auto.md.
set -uo pipefail
top=$(cd "$(dirname "$0")/.." && pwd)
cd "$top" || exit 2
wave= merged= merged_bin= entries= bisect=1
while [ $# -gt 0 ]; do
  case $1 in
    --merged) merged=$2; shift 2 ;;
    --merged-bin) merged_bin=$(realpath "$2"); shift 2 ;;
    --entries) entries=$2; shift 2 ;;
    --no-bisect) bisect=; shift ;;
    -*) echo "wave-attrib: unknown flag $1" >&2; exit 2 ;;
    *) wave=${1%/}; shift ;;
  esac
done
[ -f "$wave/regress.txt" ] || { sed -n '3p' "$0" >&2; exit 2; }
wave=$(cd "$wave" && pwd)
stamp=$(basename "$wave")
work=out/attrib/$stamp
mkdir -p "$work" out/attrib/bin
log() { echo "[$(date +%H:%M:%S)] $*" | tee -a "$work/log.txt" >&2; }
# Gotcha: both worktrees are shared by every run (REPLAY.md § Wave attribution).
exec 8>out/attrib/.wave-attrib.lock
flock -n 8 || { log "waiting for another wave-attrib run (out/attrib/.wave-attrib.lock)"; flock 8; }

# The wave's merged tree (fixgate's "gate <sha>" line), its merges back to the base, and the pins.
[ -n "$merged" ] || merged=$(awk '$1 == "gate" { print $2; exit }' "$wave/build.txt" 2>/dev/null)
merged=$(git rev-parse -q --verify "${merged:-none}^{commit}") || { echo "wave-attrib: no merged sha (pass --merged)" >&2; exit 2; }
names=() pins=() base=$merged
declare -A pin_of
for f in "$wave"/merge-*.txt; do names+=("$(basename "$f" .txt | sed 's/^merge-//')"); done
while git rev-parse -q --verify "$base^2" >/dev/null; do
  subj=$(git log -1 --format=%s "$base") hit=
  for b in "${names[@]}"; do case $subj in *"/$b'"* | *"'$b'"*) hit=$b ;; esac; done
  [ -n "$hit" ] || break
  pins=("$hit" "${pins[@]}")
  pin_of[$hit]=$(git rev-parse "$base^2")
  base=$(git rev-parse "$base^1")
done
[ ${#pins[@]} -gt 0 ] || { echo "wave-attrib: no wave merges above ${merged:0:10}" >&2; exit 2; }

# Failing entries as merge-wave counts them: FAIL/ERROR/MISSING, less the ones a trailer accepted.
failing() { awk '$1 == "FAIL" || $1 == "ERROR" || $1 == "MISSING" { print $2 }' "$@" 2>/dev/null; }
if [ -z "$entries" ]; then
  # merge-wave's retry of timed-out entries replaces their verdicts
  acc=$(cut -f2 "$wave/accepts-used.tsv" 2>/dev/null; awk '{ print $2 }' "$wave/regress-retry.txt" 2>/dev/null)
  entries=$({ failing "$wave/regress.txt" | grep -vxF -e "${acc:-//none//}"; failing "$wave/regress-retry.txt" "$wave/accept.txt"; } | sort -u | tr '\n' ' ')
fi
read -ra E <<<"$entries"
[ ${#E[@]} -gt 0 ] || { echo "wave-attrib: no failing entries in $wave" >&2; exit 2; }
log "wave $stamp: base ${base:0:10}, merged ${merged:0:10}, pins ${pins[*]}; entries ${E[*]}"

wt=$(dirname "$top")/rf-attrib judge=$(dirname "$top")/rf-attrib-judge
for w in "$wt" "$judge"; do
  [ -d "$w" ] || { git worktree add -q --detach "$w" "$base" && ln -s "$(readlink -f out)" "$w/out"; } || exit 2
done
git -C "$judge" reset -q --hard && git -C "$judge" checkout -q --detach "$merged" || exit 2

BIN_PATHS=(crates tools/replay tools/capdiff Cargo.lock Cargo.toml rust-toolchain.toml)
# Commits with the same binary inputs share one binary.
inputs_key() { for p in "${BIN_PATHS[@]}"; do git rev-parse -q --verify "$1:$p"; done | sha1sum | cut -c1-40; }

# Runs a git command with a fixed identity and date (same inputs → same sha).
attrib_id() {
  GIT_AUTHOR_NAME=attrib GIT_AUTHOR_EMAIL=attrib@localhost GIT_COMMITTER_NAME=attrib GIT_COMMITTER_EMAIL=attrib@localhost \
    GIT_AUTHOR_DATE=2000-01-01T00:00:00Z GIT_COMMITTER_DATE=2000-01-01T00:00:00Z "$@"
}

# base + commit, merged in the build worktree.
merge_onto_base() {
  git -C "$wt" reset -q --hard && git -C "$wt" checkout -q --detach "$base" || return 1
  attrib_id git -C "$wt" merge --no-ff --no-edit -q -m "attrib: base + ${1:0:10}" "$1" >/dev/null 2>&1 ||
    { git -C "$wt" merge --abort 2>/dev/null; return 1; }
  git -C "$wt" rev-parse HEAD
}

# binary <sha> → its cached replay path on stdout (archived out/bin/<sha> first, else built).
binary() {
  local sha=$1 key dir t
  key=$(inputs_key "$sha") dir=out/attrib/bin/$key
  [ -x "$dir/replay" ] && { echo "$dir/replay"; return 0; }
  [ -x "out/bin/$sha/replay" ] && { echo "out/bin/$sha/replay"; return 0; }
  t=$(date +%s)
  git -C "$wt" reset -q --hard && git -C "$wt" checkout -q --detach "$sha" || return 1
  (cd "$wt" && "$top/tools/locked.sh" build nice -n 10 cargo build -q -j 4 --profile sim -p replay) >"$work/build-${sha:0:10}.log" 2>&1 ||
    { log "  build ${sha:0:10} FAILED ($work/build-${sha:0:10}.log)"; return 1; }
  [ "$(git -C "$wt" rev-parse HEAD)" = "$sha" ] && git -C "$wt" diff --quiet HEAD ||
    { log "  build ${sha:0:10}: worktree moved during the build, not cached"; return 1; }
  mkdir -p "$dir"
  cp "$wt/target/sim/libsteam_api.so" "$dir/" 2>/dev/null
  cp "$wt/target/sim/replay" "$dir/replay.tmp" && mv "$dir/replay.tmp" "$dir/replay" || return 1
  printf '{"commit":"%s","inputs":"%s","built":%s}\n' "$sha" "$key" "$(date +%s)" >"$dir/build.json"
  log "  built ${sha:0:10} in $(($(date +%s) - t)) s"
  echo "$dir/replay"
}

# Outcome per label|entry: "VERDICT numbers" (numbers = the line between the name and " —" / " [").
declare -A out
verdicts() { grep -E '^(PASS|FAIL|ERROR|MISSING) ' | sed -E 's/ \[[0-9.]+s( cached)?\]$//'; }
parse() { # label < verdict lines
  local v e rest
  while read -r v e rest; do out["$1|$e"]="$v $(echo "$rest" | sed -E 's/ — .*$//; s/ \(see .*$//')"; done
}
# regress <bin> <args…> → its verdict lines; moves each entry's run dir (`last-<pid>`, the replay's
# pid: `exec nice` keeps it) to $work/runs/$keep/<entry> when $keep is set, out of regress' prune.
regress() {
  local bin=$1 pid e; shift
  (cd "$judge" && exec nice -n 10 "$top/$bin" regress run "$@") >"$work/regress.$$.tmp" 2>&1 &
  pid=$!
  wait "$pid"
  verdicts <"$work/regress.$$.tmp"
  rm -f "$work/regress.$$.tmp"
  [ -n "$keep" ] || return 0
  for e in "${E[@]}"; do
    [ -d "out/regress/$e/last-$pid" ] || continue
    mkdir -p "$work/runs/$keep" && rm -rf "${work:?}/runs/$keep/$e" &&
      mv "out/regress/$e/last-$pid" "$work/runs/$keep/$e" && mv "out/regress/$e/last-$pid.log" "$work/runs/$keep/$e.log" 2>/dev/null
  done
}
# run <label> <bin> <entries…>: ≤2 at a time; an entry that timed out is re-run once alone. Run dirs
# are kept (RUNS=0: none) for base, merged and the pins, not the bisect steps (~50 MB per entry).
keep=
run() {
  local label=$1 bin=$2 f; shift 2
  f=$work/run-$label.txt
  [ "${RUNS:-1}" != 0 ] && [ -z "${bisecting:-}" ] && keep=$label
  regress "$bin" -j 2 "$@" >"$f"
  parse "$label" <"$f"
  for e in $(awk '$1 == "ERROR" && /timed out/ { print $2 }' "$f"); do
    log "  $label $e timed out: re-running alone"
    regress "$bin" --fresh -j 1 "$e" >"$f.$e.rerun"
    parse "$label" <"$f.$e.rerun"
  done
  keep=
  for e in "$@"; do log "  $label $e: ${out[$label|$e]:-no verdict}"; done
}
nums() { echo "${1#* }"; }

if [ -n "$merged_bin" ]; then
  d=out/attrib/bin/$(inputs_key "$merged")
  if [ ! -x "$d/replay" ] && mkdir -p "$d" && cp "$merged_bin" "$d/replay.tmp"; then
    cp "$(dirname "$merged_bin")/libsteam_api.so" "$d/" 2>/dev/null
    mv "$d/replay.tmp" "$d/replay"
    printf '{"commit":"%s","from":"%s","built":%s}\n' "$merged" "$merged_bin" "$(date +%s)" >"$d/build.json"
    log "cached $merged_bin as merged ${merged:0:10}"
  fi
fi
log "base ${base:0:10}"
b=$(binary "$base") || exit 1
run base "$b" "${E[@]}"
log "merged ${merged:0:10}"
b=$(binary "$merged") && run merged "$b" "${E[@]}"
declare -A movers
for p in "${pins[@]}"; do
  log "base + $p (${pin_of[$p]:0:10})"
  m=$(merge_onto_base "${pin_of[$p]}") || { log "  $p: conflicts with base"; continue; }
  b=$(binary "$m") || continue
  run "$p" "$b" "${E[@]}"
  for e in "${E[@]}"; do
    [ -n "${out[$p|$e]:-}" ] && [ "$(nums "${out[$p|$e]}")" != "$(nums "${out[base|$e]:-}")" ] && movers[$e]+="$p "
  done
done

bisecting=1
. "$top/tools/wave-attrib-bisect.sh"
. "$top/tools/wave-attrib-report.sh"
