#!/usr/bin/env bash
# Pre-push check for a fix branch, run once from the worktree root after `git merge origin/master`:
# commit trailers, porttags lint + pins + tests (seconds, no lock: fail before any wait), then `tools/fixgate.sh --cargo` (clippy first, build, porttags lint + pins, tests: the gate's
# test set and env; the physx,steam clippy pass is the nightly's: tools/clippy-features.sh) over the touched packages and their
# in-workspace dependents, in ONE build-lock hold.
# A wave failure holds a retry for everyone: don't push past it.
# --quick: `cargo check` + porttags lint/pins only, for iterating (the wave still runs everything).
# --pre (tools/quickcheck.sh): the seconds-long stages, then fixgate's level-1 clippy + floatcast on the same packages,
# with no build lock (rsf_server rustcs still take heavy: tools/rustc-wrap.sh); no build, no tests. ship.sh runs it first.
# A full run's cargo stage is skipped when the same tree and package set already passed (tree_key; PREPUSH_FRESH=1 reruns).
# usage: tools/prepush.sh [--quick|--pre] [--all|--dry]   --all = the full fixgate package set; --dry = print the set, stop
#        tools/prepush.sh --trailers BASE TIP   trailer check only (merge-batch preflight uses this)
set -uo pipefail
root=$(git rev-parse --show-toplevel) || exit 2

# Each line of a commit body that names a trailer key must parse the way merge-wave.sh / porttags read it.
method='[A-Za-z0-9_`<>,.+]+\.[A-Za-z0-9_`<>+]+'
# Oracle-Proof's tail after `<Type.Method>: ` (a nonzero mismatch count is no proof)
oracle='[1-9][0-9]* inputs, 0 mismatches \(tools/mono-oracle [^()]+\)'
# as ab-bytes prints it; tools/wave-declared.sh reads the list after `changed:`
ab_entries_ok() {
  [[ $1 =~ ^AB-Entries:\ [0-9]+\ selected,\ ([0-9]+)\ changed:\ ?([^[:space:]]*)$ ]] &&
    [ "${BASH_REMATCH[1]}" = "$(tr ',' '\n' <<<"${BASH_REMATCH[2]}" | grep -c .)" ]
}

hint='(\([^:()]*\))?'
retire='^Regress-Retire: ([^:[:space:]]+): replaced by ([^:[:space:]]+)( .*)?$'
# trailer_ok <line> <range>: parses the way merge-wave.sh / porttags read it; a Trailer-Fix names a commit in range
trailer_ok() {
  case $1 in
    Trailer-Fix:*) [[ $1 =~ ^Trailer-Fix:\ ([0-9a-f]{7,40}):\ .+ ]] && git -C "$root" rev-list "$2" | grep "^${BASH_REMATCH[1]}" >/dev/null ;; # not -q: under pipefail its early exit SIGPIPEs rev-list (6/50 failed)
    Regress-Accept:*) [[ $1 =~ ^Regress-Accept:\ [^:[:space:]]+:\ .+ ]] ;;
    Regress-Retire:*) [[ $1 =~ $retire ]] ;;
    Vector-Skip:*) [[ $1 =~ ^Vector-Skip:\ $method$hint:\ .+ ]] ;;
    Pin-Add:*) [[ $1 =~ ^Pin-Add:\ $method:\ .+ ]] ;;
    AB-Entries:*) ab_entries_ok "$1" ;;
    Oracle-Proof:*) [[ $1 =~ ^Oracle-Proof:\ $method:\ $oracle$ ]] ;;
    *) true ;;
  esac
}
tname() { local n=${1#*: }; echo "${n%%[ :]*}"; }
# withdrawn <range> <line> <Trailer-Fix shas>: every commit in range carrying the line is named by a Trailer-Fix
# (a malformed key name can't be superseded by a same-name line, and pushed or not, commits aren't reworded)
withdrawn() {
  local c f hit cs
  [ -n "$3" ] || return 1
  cs=$(git -C "$root" log --format=%H -F --grep="$2" "$1")
  [ -n "$cs" ] || return 1
  for c in $cs; do
    hit=false
    for f in $3; do [[ $c == "$f"* ]] && hit=true; done
    $hit || return 1
  done
}

check_trailers() {
  local range=$1 bad=0 n
  n=$(git -C "$root" log --format=%B "$range" | grep -cE '^(Claude-Session|Co-Authored-By):')
  [ "$n" = 0 ] || { echo "trailers FAIL: $n Claude-Session/Co-Authored-By line(s)"; bad=1; }
  local lines; lines=$(git -C "$root" log --format=%B "$range" | grep -E '^(Regress-Accept|Regress-Retire|Vector-Skip|Pin-Add|AB-Entries|Oracle-Proof|Trailer-Fix):')
  local fixed; fixed=$(sed -nE 's/^Trailer-Fix: ([0-9a-f]{7,40}): .+$/\1/p' <<<"$lines")
  while IFS= read -r l; do
    [ -n "$l" ] || continue
    trailer_ok "$l" "$range" && continue
    # A commit isn't reworded: a malformed line is only a warning once a well-formed one with the same key and name
    # follows (AB-Entries names none: any), or a Trailer-Fix withdraws its commit (a bad name has no same-name fix).
    local key=${l%%:*} name o superseded=false; name=$(tname "$l")
    if [ "$key" != Trailer-Fix ]; then
      if withdrawn "$range" "$l" "$fixed"; then
        superseded=true
      else
        while IFS= read -r o; do
          [[ $o == "$key":* ]] && { [ "$key" = AB-Entries ] || [ "$(tname "$o")" = "$name" ]; } && trailer_ok "$o" "$range" && superseded=true
        done <<<"$lines"
      fi
    fi
    if $superseded; then
      echo "trailers warning (superseded): ${l:0:120}"
    else
      echo "trailers FAIL (want '<Key>: <entry|Type.Method>: <reason>'; Regress-Retire: '<entry>: replaced by <twin> …'; AB-Entries: ab-bytes' trailer line; Oracle-Proof: '<Type.Method>: <N> inputs, 0 mismatches (tools/mono-oracle <cmd>)'; or withdraw it in a new commit: 'Trailer-Fix: <its sha>: <why>'): ${l:0:120}"; bad=1
    fi
  done <<<"$lines"
  # Regress-Retire: the branch deletes the entry's toml and its twin's toml exists at the tip.
  local base=${range%%..*} tip=${range##*..} mb t=data/regress
  mb=$(git -C "$root" merge-base "$base" "$tip")
  while IFS= read -r l; do
    [[ $l =~ $retire ]] || continue
    local old=${BASH_REMATCH[1]} twin=${BASH_REMATCH[2]}
    if ! git -C "$root" cat-file -e "$mb:$t/$old.toml" 2>/dev/null || git -C "$root" cat-file -e "$tip:$t/$old.toml" 2>/dev/null; then
      echo "trailers FAIL: Regress-Retire $old: the branch doesn't delete $t/$old.toml"; bad=1
    fi
    git -C "$root" cat-file -e "$tip:$t/$twin.toml" 2>/dev/null || { echo "trailers FAIL: Regress-Retire $old: twin $t/$twin.toml missing"; bad=1; }
  done <<<"$lines"
  # AB-Skip claims no server change, so it doesn't widen a proof's scope; AB-Entries covers the whole branch
  # a proof a Trailer-Fix withdraws proves nothing and asks for no scope check (fix-monooracle, 2026-12-11)
  local proofs="" p
  while IFS= read -r p; do
    [ -n "$p" ] && ! withdrawn "$range" "$p" "$fixed" && proofs+="$p"$'\n'
  done < <(grep -E '^Oracle-Proof:' <<<"$lines")
  [ -n "$proofs" ] && ! grep -qE '^AB-Entries:' <<<"$lines" &&
    { oracle_scope "$range" "$proofs" || bad=1; }
  [ $bad = 0 ] && echo "trailers ok"
  return $bad
}

# An Oracle-Proof stands in for AB-Entries only when the server diff is the named fns' bodies alone
# (docs/net/replay/MERGING.md § Oracle proofs): `porttags select --strict` must not say ALL, and every port tag it
# names must be a proven method.
# usage: oracle_scope <range> <Oracle-Proof lines still standing>
oracle_scope() {
  local base=${1%%..*} tip=${1##*..} proven pt out tags extra
  proven=$(sed -nE "s#^Oracle-Proof: ($method): $oracle\$#\\1#p" <<<"$2" | sort -u)
  pt=${PORTTAGS:-$(cd "$root" && tools/porttags-build.sh)} || { echo "trailers FAIL: Oracle-Proof: porttags build failed"; return 1; }
  out=$(cd "$root" && "$pt" select --strict -v --base "$base" --head "$tip" 2>&1)
  if grep -qx ALL <<<"$out"; then
    echo "trailers FAIL: Oracle-Proof covers port fn bodies only; the diff also changes: $(sed -n 's/^  ALL: //p' <<<"$out" | head -n 3 | paste -sd';')"
    return 1
  fi
  tags=$(sed -n 's/^  tags: //p' <<<"$out" | tr ' ' '\n' | sed 's/(.*//' | grep . | sort -u)
  extra=$(comm -23 <(echo "$tags") <(echo "$proven") | grep .)
  [ -z "$extra" ] || { echo "trailers FAIL: Oracle-Proof names no proof for changed port fn(s): $(echo $extra)"; return 1; }
}

if [ "${1:-}" = --trailers ]; then check_trailers "$2..$3"; exit; fi

all=0 dry=0 quick=0 pre=0
for a in "$@"; do
  case $a in
    --all) all=1 ;;
    --dry) dry=1 ;;
    --full) ;;
    --quick) quick=1 ;;
    --pre) pre=1 ;;
    *) sed -n '11,12p' "$0" >&2; exit 2 ;;
  esac
done
cd "$root" || exit 2
# `<time> <worktree> <stage> <rc> <secs>` per stage (fixgate --cargo appends its own through PREPUSH_LOG)
export PREPUSH_LOG=$root/out/.prepush.log
stage() { # stage <name> <cmd…>: run it, log it (not under --dry)
  local name=$1 t0 rc; shift; t0=$(date +%s)
  "$@"; rc=$?
  [ $dry = 1 ] || echo "$(date -Is) $(basename "$root") $name $rc $(($(date +%s) - t0))" >>"$PREPUSH_LOG"
  return $rc
}
# summary: this run's stages (fixgate's included) on one line, `<stage>=<s>s`, a failed one with its rc
run_n=$(cat "$PREPUSH_LOG" 2>/dev/null | wc -l)
summary() {
  [ $dry = 1 ] && return
  awk -v n0="$run_n" -v w="$(basename "$root")" 'NR > n0 && $2 == w {
      printf "%s%s=%ss%s", (n++ ? " " : "prepush stages: "), $3, $5, ($4 != 0 ? "(rc " $4 ")" : "") }
    END { if (n) print "" }' "$PREPUSH_LOG" 2>/dev/null
}
trap summary EXIT
git fetch -q origin master
git merge-base --is-ancestor origin/master HEAD || echo "warning: origin/master is not merged into HEAD"
# no A/B proof required: the wave judges bytes (MERGING.md § Declared entries)
stage trailers check_trailers origin/master..HEAD || exit 1

# The fixgate set (tools/fixgate.sh) plus rsf-vectors: what main's gate builds.
gate="rsf-server replay rsf-physics porttags rsf-ai rsf-npc rsf-nav rsf-vehicle rsf-plugins rsf-deploy rsf-farm rsf-io rsf-vectors"
meta=$(cargo metadata --no-deps --format-version 1) || exit 2
dirs=$(jq -r --arg r "$root/" '.packages[] | (.manifest_path|sub("/Cargo.toml$";"")|ltrimstr($r)) + " " + .name' <<<"$meta")
deps=$(jq -r '.packages[] | .name + " " + ([.dependencies[]|select(.path!=null)|.name]|join(" "))' <<<"$meta")
if [ $all = 1 ]; then
  pk=$gate
else
  # docs-only paths map to no crate (a README edit put rsf-game, which buildbox can't build, in the set)
  code=$(tools/docs-only.sh --code "$(git merge-base origin/master HEAD)" HEAD)
  touched=$(while read -r f; do
    while read -r d n; do [[ $f == "$d"/* ]] && echo "$n"; done <<<"$dirs"; done <<<"$code" | sort -u)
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
  # clippy -p lints only the named packages: keep touched non-gate crates too
  own=$(echo $(while read -r d n; do [[ $d == crates/* || $d == tools/* ]] && [[ " $(echo $touched) " == *" $n "* ]] && echo "$n"; done <<<"$dirs"))
  pk=$(for n in $pk; do [[ " $gate $own " == *" $n "* ]] && echo "$n"; done)
  # porttags' tests read other crates' sources and data/ as files, not deps (wave 37: a replay-only push skipped them)
  [ -n "$code" ] && grep -qx 'tools/porttags porttags' <<<"$dirs" && pk=$(printf '%s\n' $pk porttags | sort -u)
fi
# One build per tree: the cargo stage's PASS is keyed on what it reads and the package set, so a trailer- or
# handover-only commit skips the hold (out/prepush-pass/<key>, shared by worktrees); none while those paths are dirty
tree_key() {
  # data/: tests and porttags pins read regress tomls, pins.toml, probes and the corpus as files
  local p=(crates tools data Cargo.lock Cargo.toml rust-toolchain.toml)
  [ -z "$(git status --porcelain -- "${p[@]}")" ] || return 1
  { git ls-tree HEAD -- "${p[@]}" && echo "$pk"; } | sha256sum | cut -c1-24
}
log=out/prepush-$(basename "$root"); mkdir -p "$log"
flags=$(for n in $pk; do printf -- '-p %s ' "$n"; done)
echo "packages: ${pk:-none}" | tr '\n' ' '; echo
[ $dry = 1 ] && exit 0
t=$(date +%s)
# Seconds-long checks before any build-lock wait: a missing #[hit] once failed only after ~66 min (2026-12-09)
stage clampcheck python3 -I tools/clampcheck.py --list > "$log/clampcheck.txt" 2>&1 || { tail -n 8 "$log/clampcheck.txt"; echo "clampcheck FAIL"; exit 1; }
pt=$(stage porttags-build tools/porttags-build.sh 2>"$log/porttags-build.txt") || { tail -n 5 "$log/porttags-build.txt"; echo "porttags build FAIL"; exit 1; }
stage lint "$pt" lint > "$log/lint.txt" 2>&1 || { tail -n 8 "$log/lint.txt"; echo "porttags lint FAIL"; exit 1; }
stage pins "$pt" pins > "$log/pins.txt" 2>&1 || { tail -n 8 "$log/pins.txt"; echo "porttags pins FAIL"; exit 1; }
# its tests read other crates' sources as files (replay_unread_data_unnamed caught wave 37 late); ~6 s warm
stage porttags-test nice -n 10 cargo test -q -j 4 --profile sim -p porttags > "$log/porttags-test.txt" 2>&1 ||
  { grep -E 'panicked|FAILED|^error' -A 4 "$log/porttags-test.txt" | head -n 16; echo "porttags test FAIL"; exit 1; }
echo "porttags lint + pins + tests ok in $(($(date +%s) - t)) s"
if [ $pre = 1 ]; then
  # QUICKCHECK_CLIPPY=0 (ship.sh): its prepush runs clippy first in the hold; an unheld clippy queued each rsf_server rustc alone (~516 s)
  if [ -n "$pk" ] && [ "${QUICKCHECK_CLIPPY:-1}" != 0 ]; then
    # shellcheck disable=SC2086
    stage pre-clippy nice -n 10 cargo clippy -q -j 4 --profile sim $flags --all-targets -- -D warnings --force-warn clippy::cast_possible_truncation \
      > "$log/pre-clippy.txt" 2>&1 || { grep -E '^error' -A 5 "$log/pre-clippy.txt" | head -n 20; echo "clippy FAIL ($log/pre-clippy.txt)"; exit 1; }
    stage pre-floatcast python3 -I tools/floatcast.py . "$log/pre-clippy.txt" --list > "$log/pre-floatcast.txt" 2>&1 ||
      { tail -n 8 "$log/pre-floatcast.txt"; echo "floatcast FAIL ($log/pre-floatcast.txt)"; exit 1; }
  fi
  trap - EXIT
  summary
  echo "quickcheck PASS in $(($(date +%s) - t)) s"
  exit 0
fi
# local slot first; buildbox only with 2+ local waiters ahead (2026-12-03: remote holds ~2440 s vs ~740 s local)
export RBUILD_REMOTE_AHEAD=${RBUILD_REMOTE_AHEAD:-2}
if [ -n "$pk" ] && [ $quick = 1 ]; then
  # a second rcargo in one hold is re-entrant
  stage check-locked env LOCK_REMOTE_OK=1 LOCK_PUSH=1 tools/locked.sh build nice -n 10 bash -c "tools/rcargo.sh check -q -j 4 --profile sim $flags > $log/check.txt 2>&1" ||
    { grep -E '^error' -A 3 "$log/check.txt" | head -n 20; echo "cargo check FAIL ($log/check.txt)"; exit 1; }
  echo "cargo check ok in $(($(date +%s) - t)) s (--quick: clippy + tests only in the wave)"
elif [ -n "$pk" ] && [ "${PREPUSH_FRESH:-}" != 1 ] && key=$(tree_key) && [ -s "out/prepush-pass/$key" ]; then
  stage cargo-cached true
  echo "gate cargo stage: this tree and package set already passed ($(cat "out/prepush-pass/$key")); PREPUSH_FRESH=1 reruns it"
elif [ -n "$pk" ]; then
  key=$(tree_key) || key=
  # replay is untouched: the gate that landed our merge base built and tested it (docs/net/replay/FASTGATE.md step 4)
  nobins=
  if [ $all = 0 ]; then
    python3 -I tools/replay_inputs.py touched "$(git merge-base origin/master HEAD)" >"$log/replay-inputs.txt" 2>&1
    [ $? = 3 ] && nobins=1 && echo "replay and botfarm not built: none of their inputs changed"
  fi
  # The gate's own cargo stage over $pk in one hold; RBUILD_JOBS=6 (buildbox cap).
  # fixgate logs lock-wait (from PREPUSH_REQ) and each of its stages: clippy, build, porttags, pins, test-build, test
  PREPUSH_REQ=$(date +%s) PKGS="$flags" FIXGATE_NO_BINS="$nobins" RBUILD_JOBS=6 LOCK_REMOTE_OK=1 LOCK_PUSH=1 stage cargo tools/locked.sh build nice -n 10 \
    tools/fixgate.sh --cargo "$log" 1 || { echo "prepush FAIL after $(($(date +%s) - t)) s (logs in $log/)"; exit 1; }
  echo "gate cargo stage ok in $(($(date +%s) - t)) s"
  # an edit during the hold changes the key: no marker for a tree that wasn't the one built
  [ -n "$key" ] && [ "$(tree_key)" = "$key" ] && mkdir -p out/prepush-pass &&
    echo "$(git rev-parse --short=9 HEAD) $(basename "$root") $(date -Is)" >"out/prepush-pass/$key"
fi
trap - EXIT
summary
echo "prepush PASS"
