#!/usr/bin/env bash
# Pre-push check for a fix branch, run once from the worktree root after `git merge origin/master`:
# commit trailers, then ONE build-lock job on buildbox over the touched packages and their in-workspace
# dependents (fixgate's flags: clippy --all-targets -D warnings, no-default-features `test --no-run`, porttags
# build), then `porttags lint` and `pins`. A wave failure holds a retry for everyone: don't push past it.
# --quick: `cargo check` instead of clippy + test build, for iterating only (the wave still runs both).
# usage: tools/prepush.sh [--quick] [--all|--dry]   --all = the full fixgate package set; --dry = print the set, stop
#        tools/prepush.sh --trailers BASE TIP   trailer check only (merge-batch preflight uses this)
set -uo pipefail
root=$(git rev-parse --show-toplevel) || exit 2

# Each line of a commit body that names a trailer key must parse the way merge-wave.sh / porttags read it.
check_trailers() {
  local range=$1 bad=0 n
  n=$(git -C "$root" log --format=%B "$range" | grep -cE '^(Claude-Session|Co-Authored-By):')
  [ "$n" = 0 ] || { echo "trailers FAIL: $n Claude-Session/Co-Authored-By line(s)"; bad=1; }
  local lines; lines=$(git -C "$root" log --format=%B "$range" | grep -E '^(Regress-Accept|Vector-Skip|Pin-Add):')
  local method='[A-Za-z0-9_`<>,.+]+\.[A-Za-z0-9_`<>+]+' hint='(\([^:()]*\))?'
  while IFS= read -r l; do
    [ -n "$l" ] || continue
    case $l in
      Regress-Accept:*) [[ $l =~ ^Regress-Accept:\ [^:[:space:]]+:\ .+ ]] ;;
      Vector-Skip:*) [[ $l =~ ^Vector-Skip:\ $method$hint:\ .+ ]] ;;
      Pin-Add:*) [[ $l =~ ^Pin-Add:\ $method:\ .+ ]] ;;
      *) true ;;
    esac && continue
    # A pushed commit can't be reworded: a malformed line is only a warning once a well-formed one for the same key follows.
    local key=${l%%:*} name; name=${l#*: }; name=${name%%[ :]*}
    if grep -qE "^$key: ${name//./\\.}: .+" <<<"$lines"; then
      echo "trailers warning (superseded): ${l:0:120}"
    else
      echo "trailers FAIL (want '<Key>: <entry|Type.Method>: <reason>'): ${l:0:120}"; bad=1
    fi
  done <<<"$lines"
  [ $bad = 0 ] && echo "trailers ok"
  return $bad
}

if [ "${1:-}" = --trailers ]; then check_trailers "$2..$3"; exit; fi

all=0 dry=0 quick=0
for a in "$@"; do
  case $a in
    --all) all=1 ;;
    --dry) dry=1 ;;
    --full) ;;
    --quick) quick=1 ;;
    *) sed -n '7,8p' "$0" >&2; exit 2 ;;
  esac
done
cd "$root" || exit 2
git fetch -q origin master
git merge-base --is-ancestor origin/master HEAD || echo "warning: origin/master is not merged into HEAD"
check_trailers origin/master..HEAD || exit 1

# The fixgate set (tools/fixgate.sh) plus rsf-vectors: what main's gate builds.
gate="rsf-server replay rsf-physics porttags rsf-ai rsf-npc rsf-nav rsf-vehicle rsf-plugins rsf-deploy rsf-farm rsf-io rsf-vectors"
meta=$(cargo metadata --no-deps --format-version 1) || exit 2
dirs=$(jq -r --arg r "$root/" '.packages[] | (.manifest_path|sub("/Cargo.toml$";"")|ltrimstr($r)) + " " + .name' <<<"$meta")
deps=$(jq -r '.packages[] | .name + " " + ([.dependencies[]|select(.path!=null)|.name]|join(" "))' <<<"$meta")
if [ $all = 1 ]; then
  pk=$gate
else
  touched=$(git diff --name-only origin/master...HEAD | while read -r f; do
    while read -r d n; do [[ $f == "$d"/* ]] && echo "$n"; done <<<"$dirs"; done | sort -u)
  # Close over reverse dependencies inside the gate set: a changed API breaks its dependents.
  # space-joined: the `" $pk "` membership tests below miss newline-separated names
  pk=$(echo $touched)
  while :; do
    more=$(while read -r n rest; do
      [[ " $gate " == *" $n "* && " $pk " != *" $n "* ]] || continue
      for d in $rest; do [[ " $pk " == *" $d "* ]] && { echo "$n"; break; }; done
    done <<<"$deps")
    [ -z "$more" ] && break
    pk=$(printf '%s\n' $pk $more | sort -u | tr '\n' ' ')
  done
  # clippy -p lints only the named packages: keep touched non-gate crates too (mods/ are wasm-only)
  own=$(echo $(while read -r d n; do [[ $d == crates/* || $d == tools/* ]] && [[ " $(echo $touched) " == *" $n "* ]] && echo "$n"; done <<<"$dirs"))
  pk=$(for n in $pk; do [[ " $gate $own " == *" $n "* ]] && echo "$n"; done)
fi
log=out/prepush-$(basename "$root"); mkdir -p "$log"
flags=$(for n in $pk; do printf -- '-p %s ' "$n"; done)
echo "packages: ${pk:-none}" | tr '\n' ' '; echo
[ $dry = 1 ] && exit 0
t=$(date +%s)
if [ -n "$pk" ] && [ $quick = 1 ]; then
  # buildbox first (a local slot only while it is down); a second rcargo in one hold is re-entrant
  RBUILD_PREFER=remote-only LOCK_REMOTE_OK=1 tools/locked.sh build nice -n 10 bash -c "
    tools/rcargo.sh check -q -j 4 --profile sim $flags > $log/check.txt 2>&1 || exit 12
    tools/rcargo.sh build -q -j 4 --profile sim -p porttags > $log/porttags-build.txt 2>&1 || exit 13"
  rc=$?
  case $rc in
    0) echo "cargo check ok in $(($(date +%s) - t)) s (--quick: clippy + tests only in the wave)" ;;
    12) grep -E '^error' -A 3 "$log/check.txt" | head -n 20; echo "cargo check FAIL ($log/check.txt)"; exit 1 ;;
    *) tail -n 5 "$log/porttags-build.txt" 2>/dev/null; echo "build FAIL rc=$rc"; exit 1 ;;
  esac
elif [ -n "$pk" ]; then
  # One buildbox hold (a local slot only while it is down), fixgate's flags; RBUILD_JOBS=6 (buildbox cap).
  # Sequential inside: a parallel second cargo would take a buildbox slot locked.sh doesn't account for, and
  # its exit-74 "all slots busy" marks buildbox down for every other waiter. The test executables stay there.
  RBUILD_JOBS=6 RBUILD_PREFER=remote-only LOCK_REMOTE_OK=1 tools/locked.sh build nice -n 10 bash -c "
    tools/rcargo.sh clippy -q -j 4 --profile sim $flags --all-targets -- -D warnings > $log/clippy.txt 2>&1 || exit 11
    RBUILD_COPY=0 tools/rcargo.sh test -q -j 4 --profile sim --no-default-features $flags --no-run > $log/test-build.txt 2>&1 || exit 12
    tools/rcargo.sh build -q -j 4 --profile sim -p porttags > $log/porttags-build.txt 2>&1 || exit 13"
  rc=$?
  case $rc in
    0) echo "clippy + test build ok in $(($(date +%s) - t)) s" ;;
    11) grep -E '^(error|warning)' -A 3 "$log/clippy.txt" | head -n 20; echo "clippy FAIL ($log/clippy.txt)"; exit 1 ;;
    12) grep -E '^error' -A 3 "$log/test-build.txt" | head -n 20 | cut -c1-300; echo "test build FAIL ($log/test-build.txt)"; exit 1 ;;
    *) tail -n 5 "$log/porttags-build.txt" 2>/dev/null; echo "build FAIL rc=$rc"; exit 1 ;;
  esac
else
  RBUILD_PREFER=remote tools/locked.sh build nice -n 10 cargo build -q -j 4 --profile sim -p porttags > "$log/porttags-build.txt" 2>&1 \
    || { tail -n 5 "$log/porttags-build.txt"; echo "porttags build FAIL"; exit 1; }
fi
pt=${CARGO_TARGET_DIR:-target}/sim/porttags
"$pt" lint > "$log/lint.txt" 2>&1 || { tail -n 8 "$log/lint.txt"; echo "porttags lint FAIL"; exit 1; }
"$pt" pins > "$log/pins.txt" 2>&1 || { tail -n 8 "$log/pins.txt"; echo "porttags pins FAIL"; exit 1; }
echo "porttags lint + pins ok"
echo "prepush PASS"
