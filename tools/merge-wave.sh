#!/usr/bin/env bash
# Merge a wave of fix branches, verify once, ratchet (docs/net/replay/MERGING.md § Merging).
# usage: tools/merge-wave.sh [--push REMOTE-BRANCH] [--test] [-j N] [--install[-changed] BRANCH=FILE]… <branch>…
# Run from the checkout that receives the merges (clean tree). Output: out/merge-wave/<stamp>/
# (coverage.json = union of the wave's regress hits; head = the PASS commit: porttags progress).
# A failure pinned on some branches drops them and retries the rest in the same wave (MERGING.md § Retries).
# --install: a merged branch's staged truth goes in before the regress, so the wave's ab-cache seed includes it;
# a dropped branch's comes back out (tools/truth-install.sh, MERGING.md § Truth installs).
set -uo pipefail

push= test= jobs=7 branches=() installs=()
while [ $# -gt 0 ]; do
  case $1 in
    --push) push=$2; shift 2 ;;
    --test) test=1; shift ;;
    -j) jobs=$2; shift 2 ;;
    --install) installs+=("${2%%=*}"$'\tnew\t'"${2#*=}"); shift 2 ;;
    --install-changed) installs+=("${2%%=*}"$'\tchanged\t'"${2#*=}"); shift 2 ;;
    -*) echo "merge-wave: unknown flag $1" >&2; exit 2 ;;
    *) branches+=("$1"); shift ;;
  esac
done
[ ${#branches[@]} -gt 0 ] || { sed -n '3p' "$0" >&2; exit 2; }

top=$(git rev-parse --show-toplevel) || exit 2
cd "$top" || exit 2
git config merge.regress.driver >/dev/null || {
  echo "merge-wave: run once: git config merge.regress.driver 'python3 -I tools/merge-regress.py %O %A %B'" >&2
  exit 2
}
[ -z "$(git status --porcelain --untracked-files=no)" ] || { echo "merge-wave: tree not clean" >&2; exit 2; }
tools/disk-guard.sh 30 || exit
# merges jump the build/gate queues and stay local: the warm local target beats a remote slot (tools/locked.sh)
export LOCK_PRIO=1 REMOTE_SLOTS=0 RSF_LTO=thin
# run dirs outlive other runs' prunes until the byte hashes are taken (regress/lease.rs)
export RSF_REGRESS_LEASE=$$
# .merge-pending (gate requests wait) only once built (tools/wave-cargo.sh): while the merge builds, the gate stays usable
building() { : >"out/regress/.merge-building.$$" && rm -f "out/regress/.merge-pending.$$"; }
log=out/merge-wave/$(date +%Y%m%d-%H%M%S)
mkdir -p "$log" out/regress
man=$log/installs.tsv
[ ${#installs[@]} -gt 0 ] && printf '%s\n' "${installs[@]}" >"$man"
# truth <apply|revert> [branch…]: under the gate, so no replay reads out/truth while it changes
truth() { [ -s "$man" ] || return 0; tools/locked.sh gate tools/truth-install.sh "$1" "$man" "${@:2}" | sed 's/^/  /'; }
landed=
# a wave that doesn't land leaves out/truth as it found it
finish() { [ -z "$landed" ] && [ -s "$man.applied" ] && truth revert; rm -f "out/regress/.merge-pending.$$" "out/regress/.merge-building.$$"; }
building && trap finish EXIT
accepts=$log/accepts.tsv
t0=$(date +%s)
stamp() { echo "[$(($(date +%s) - t0))s] $*"; }

git fetch -q origin
base=$(git rev-parse HEAD)
bin=target/sim/replay
declare -A ref_of
todo=("${branches[@]}") blamed=() merged=()

merge_all() {
  local b ref skipped=()
  merged=()
  : >"$accepts"
  for b in "${todo[@]}"; do
    ref=$b
    git rev-parse -q --verify "origin/$b" >/dev/null && ref=origin/$b
    if git merge --no-ff --no-edit -q "$ref" >"$log/merge-$b.txt" 2>&1; then
      merged+=("$b")
      ref_of[$b]=$ref
      git log --format='%(trailers:key=Regress-Accept,valueonly,separator=%x0A)' "$base..$ref" |
        awk -v b="$b" 'match($0, /^[^:[:space:]]+:[[:space:]]*/) { e = substr($0, 1, index($0, ":") - 1); r = substr($0, RLENGTH + 1); if (r != "") print b "\t" e "\t" r }' >>"$accepts"
    else
      stamp "SKIP $b: conflict in $(git diff --name-only --diff-filter=U | tr '\n' ' ')"
      echo "WAVE FAIL $b merge: conflict with master or an earlier branch of the wave ($log/merge-$b.txt)"
      git merge --abort
      skipped+=("$b")
    fi
  done
  todo=("${merged[@]}")
  stamp "merged ${#merged[@]}: ${merged[*]:-none}; skipped ${#skipped[@]}: ${skipped[*]:-none}; $(wc -l <"$accepts") accept trailer(s)"
}

# blamed = merged branches whose diff holds a file the failed fixgate stage's log names (`-->`, `panicked at`,
# floatcast's `crates/<file>.rs:<line>:`)
blame_gate() {
  local st glog files b hit
  blamed=()
  st=$(awk '$2 == "FAIL" { print $1; exit }' "$log/build.txt")
  glog=$(sed -n 's/^gate .* → //p' "$log/build.txt" | head -n 1)
  files=$(grep -ohE '(-->|panicked at) [^ :]+\.rs|^crates/[^ :]+\.rs' "$glog/$st.txt" 2>/dev/null | awk '{ print $NF }' | sed "s#^$PWD/##" | sort -u)
  for b in "${merged[@]}"; do
    hit=$(git diff --name-only "$base...${ref_of[$b]}" | grep -xF -f <(printf '%s\n' $files) | head -n 3 | tr '\n' ' ')
    [ -n "$hit" ] && { echo "WAVE FAIL $b ${st:-build}: ${hit% } ($glog/$st.txt)"; blamed+=("$b"); }
  done
  why="${st:-build}"
}

# blamed = branches whose own binary fails an entry the base binary passes (attribution.md); a lone branch is blamed
blame_regress() {
  blamed=()
  [ ${#merged[@]} = 1 ] && { blamed=("${merged[0]}"); echo "WAVE FAIL ${merged[0]} regress: ${fails[*]:0:6} ($report)"; why=regress; return; }
  local b
  while read -r b; do
    [ -n "$b" ] && { blamed+=("$b"); echo "WAVE FAIL $b regress: its binary fails $(awk -v s="### $b" '$0 == s { on = 1; next } /^### / { on = 0 } on && $1 == "FAIL" { printf "%s ", $2 }' "$report")($report)"; }
  done < <(awk '/^### / { s = $2; next } s && ($1 == "FAIL" || $1 == "ERROR") { bad[s, $2] = 1; who[s] = 1 }
                END { for (k in bad) { split(k, p, SUBSEP); if (p[1] != "base" && !bad["base", p[2]]) print p[1] } }' "$report" | sort -u)
  why=regress
}

# undeclared: byte moves outside the branches' declared entries (tools/wave-declared.sh). One fresh rerun
# of those entries keeps the ones that move again the same way; each is reported to its branch (WAVE MOVED), never held.
undeclared() {
  local e b und=() moved=()
  blamed=()
  tools/wave-declared.sh "$log/bytes.txt" "$base" "$man" $(for b in "${merged[@]}"; do echo "$b=${ref_of[$b]}"; done) >"$log/declared.txt"
  local rc=$? l
  # moves an Oracle-Proof declared without an agent A/B: main reads them here (MERGING.md § Oracle proofs)
  while read -r _ b l; do stamp "oracle-proof $b moved: $l"; done < <(grep '^oracle-moved ' "$log/declared.txt")
  [ $rc = 0 ] && return 0
  mapfile -t und < <(awk '$1 == "undeclared" { print $2 }' "$log/declared.txt")
  [ ${#und[@]} -gt 0 ] || { stamp "declared-entries check failed to run ($log/declared.txt); not blamed"; return 0; }
  # det entries run lockstep (det-twice bit-identical): only the others get the nondeterminism rerun
  local rer=() run=() rerun_all=${WAVE_RERUN_ALL:-40}
  local -A flip=()
  for e in "${und[@]}"; do
    if grep -q '^\[replay\.det\]' "data/regress/$e.toml" 2>/dev/null; then moved+=("$e"); else rer+=("$e"); fi
  done
  if [ ${#rer[@]} -gt 0 ]; then
    run=("${rer[@]}")
    # all 265 rerunning held the gate 11-16 min (4 of 12 waves, 2026-12-11): past the cap only a sample reruns
    if [ ${#rer[@]} -gt "$rerun_all" ] && mapfile -t run < <(tools/wave-rerun-sample.sh "$log" "${rer[@]}") && [ ${#run[@]} -gt 0 ]; then
      stamp "undeclared: ${#rer[@]} movers, over $rerun_all: the rerun samples ${#run[@]} (tools/wave-rerun-sample.sh), the rest count as repeating: ${run[*]}"
    else
      run=("${rer[@]}")
    fi
    tools/locked.sh gate "$bin" regress run --fresh -j "$jobs" "${run[@]}" >"$log/declared-rerun.txt" 2>&1
    tools/rm-out.sh "$log/declared-hashes"; tools/wave-hashes.sh store "$log/declared-hashes" "$log/declared-rerun.txt"
    for e in "${run[@]}"; do
      cmp -s "$log/declared-hashes/$e.sums" "$log/hashes/$e.sums" || { flip[$e]=1; stamp "undeclared $e: its rerun didn't repeat the bytes; not blamed"; }
    done
    for e in "${rer[@]}"; do [ -n "${flip[$e]:-}" ] || moved+=("$e"); done
  fi
  [ ${#moved[@]} -gt 0 ] || return 0
  stamp "undeclared byte moves (rerun repeats them): ${moved[*]}"
  # no branch's select picks it: a select miss (tools/select-audit.sh lists the log)
  local miss; miss=$(awk 'NR == FNR { m[$1] = 1; next } $1 == "undeclared" && m[$2] && $3 == "-" { print $2 }' <(printf '%s\n' "${moved[@]}") "$log/declared.txt" | paste -sd' ')
  [ -n "$miss" ] && { echo "WAVE WARN select-miss $miss"; echo "${log##*/} ${base:0:9}..$(git rev-parse --short=9 HEAD) $miss" >>out/merge-wave/select-miss.log; }
  # the wave judges movers: ceilings held (no regress FAIL), so they land and their reports go back to the branches
  local pw before=-
  pw=$(grep -lx "${prev##*/}" out/merge-wave/*/head 2>/dev/null | tail -n 1)
  [ -n "$pw" ] && before=$(dirname "$pw")/regress.txt
  tools/wave-declared.sh --moved "$log" "$before" "${moved[@]}" >"$log/moved.txt"
  cat "$log/moved.txt"
  sed "s/^WAVE MOVED /${log##*/} /" "$log/moved.txt" >>out/merge-wave/moved.log
  return 0
}

# fail: retry without the blamed branches when they are some but not all of the merged, else stop the wave
retry_or_fail() {
  local b keep=()
  if [ ${#blamed[@]} -gt 0 ] && [ ${#blamed[@]} -lt ${#merged[@]} ]; then
    for b in "${merged[@]}"; do [[ " ${blamed[*]} " == *" $b "* ]] || keep+=("$b"); done
    try=$((try + 1))
    mkdir -p "$log/try$try" && mv "$log"/{build,regress,regress-retry,accept,accepts-used,bytes,declared,declared-rerun}.txt "$log"/{accepts-used.tsv,attribution.md} "$log/try$try/" 2>/dev/null
    stamp "$why failed on ${blamed[*]}: dropped; retrying ${keep[*]} (try $try's logs: $log/try$try)"
    truth revert "${blamed[@]}"
    todo=("${keep[@]}")
    git reset -q --hard "$base"
    building
    return 0
  fi
  [ ${#blamed[@]} = 0 ] && for b in "${merged[@]}"; do echo "WAVE FAIL $b $why: no single branch named; wave of ${merged[*]}"; done
  for b in "${merged[@]}"; do [[ " ${blamed[*]} " == *" $b "* ]] || echo "WAVE FAIL $b held: $why failed on ${blamed[*]}; re-queue"; done
  exit 1
}
pass_push() {
  git rev-parse HEAD >"$log/head"
  stamp "PASS; HEAD $(git rev-parse --short HEAD)"
  if [ -z "$push" ]; then landed=1; elif git push -q origin "HEAD:$push"; then landed=1; stamp "pushed to origin/$push"; fi
}
# $report: each branch's committed ceilings for the failing entries, and its own worktree binary's numbers (no rebuild)
attribute() {
  local e p b x info kb w k v bins=()
  report=$log/attribution.md
  {
    echo "# Wave failures: ${fails[*]}"
    echo
    grep -E '^(FAIL|ERROR)' "$log/regress.txt" "$log/regress-retry.txt" "$log/accept.txt" 2>/dev/null | sed 's/^[^:]*://; s/^/    /'
    for e in "${fails[@]}"; do
      p=data/regress/$e.toml
      echo
      echo "## $e"
      echo
      echo "- base $(git rev-parse --short "$base"): $(git show "$base:$p" 2>/dev/null | grep '^max_' | tr '\n' ' ')"
      for b in "${merged[@]}"; do
        if git diff --quiet "$base...${ref_of[$b]}" -- "$p"; then echo "- $b: untouched"; else
          echo "- $b: $(git show "${ref_of[$b]}:$p" 2>/dev/null | grep '^max_' | tr '\n' ' ')"; fi
      done
    done
  } >"$report"
  declare -A wt_of
  while read -r k v; do
    case $k in worktree) w=$v ;; branch) wt_of[${v#refs/heads/}]=$w ;; esac
  done < <(git worktree list --porcelain)
  [ -x "out/bin/$base/replay" ] && bins+=("base=out/bin/$base/replay")
  for b in "${merged[@]}"; do
    x=${wt_of[$b]:-}/target/sim/replay
    [ -n "${wt_of[$b]:-}" ] && [ -x "$x" ] || { echo "- $b: no worktree binary" >>"$report"; continue; }
    info=$("$x" --build-info 2>/dev/null)
    case $info in *"\"commit\":\"$(git rev-parse "${ref_of[$b]}")\""*'"dirty":false'*) ;;
      *) echo "- $b: binary is not its pushed head ($info); numbers below are indicative" >>"$report" ;; esac
    # det entries run $x-physx (det/mod.rs physx_exe), rebuilt independently of $x
    if [ -x "$x-physx" ] && [ "$("$x-physx" --build-info 2>/dev/null | grep -o '"commit":"[0-9a-f]*"')" != "$(printf '%s' "$info" | grep -o '"commit":"[0-9a-f]*"')" ]; then
      echo "- $b: $x-physx is not $x's commit; its det entries will ERROR (tools/det-build.sh)" >>"$report"
    fi
    bins+=("$b=$x")
  done
  printf '\n## Each binary on the failing entries (merged tree'"'"'s ceilings)\n\n' >>"$report"
  for kb in "${bins[@]}"; do
    echo "### ${kb%%=*}" >>"$report"
    tools/locked.sh gate "${kb#*=}" regress run -j "$jobs" "${fails[@]}" 2>&1 | grep -E '^(PASS|FAIL|ERROR|MISSING)' | sed 's/^/    /' >>"$report"
  done
}
failing() { awk '$1 == "FAIL" || $1 == "ERROR" || $1 == "MISSING" { print $2 }' "$1"; }

try=0
while :; do
merge_all
[ ${#merged[@]} -gt 0 ] || exit 1

# Docs-only wave: nothing a build, test or replay reads changed (tools/docs-only.sh), so the base's binary,
# outcomes and coverage stand; MERGING.md § Docs-only waves
if nondoc=$(tools/docs-only.sh "$base"); then
  stamp "docs-only diff: build, tests, clippy and regress skipped"
  truth apply "${merged[@]}" || { stamp "TRUTH INSTALL FAILED"; exit 1; }
  for d in $(ls -d out/merge-wave/*/ 2>/dev/null | sort -r); do
    [ "$(cat "$d/head" 2>/dev/null)" = "$base" ] && [ -f "$d/coverage.json" ] &&
      { cp "$d/coverage.json" "$log/coverage.json"; stamp "coverage carried from $d"; break; }
  done
  pass_push
  exit 0
fi
stamp "not docs-only (${nondoc%%$'\n'*}): full gate"

if [ -n "$test" ]; then
  # build + test + clippy in one build-lock hold; the gate is pending from the build on (wave-cargo.sh)
  if ! tools/wave-cargo.sh "$log/build.txt" "out/regress/.merge-pending.$$" "out/regress/.merge-building.$$" | while read -r l; do stamp "$l"; done; then
    stamp "BUILD/TEST/CLIPPY FAILED (see $log/build.txt)"; tail -n 30 "$log/build.txt"
    blame_gate; retry_or_fail; continue
  fi
  stamp "built, tests + clippy pass"
else
  tools/locked.sh build cargo build -q -j 4 --profile sim -p replay >"$log/build.txt" 2>&1 ||
    { stamp "BUILD FAILED (see $log/build.txt)"; tail -n 20 "$log/build.txt"; exit 1; }
  stamp "built"
fi
# det entries' physx child (no-op without det entries); a failure fails only those entries
tools/det-build.sh "$PWD" "$bin" && [ -x "$bin-physx" ] && stamp "built det child"
[ -e "$bin-physx.failed" ] && stamp "DET-BUILD FAILED: det entries will error ($(cat "$bin-physx.failed"))"
: >"out/regress/.merge-pending.$$" && rm -f "out/regress/.merge-building.$$"

truth apply "${merged[@]}" || { stamp "TRUTH INSTALL FAILED: $(tail -n 1 "$man.applied" 2>/dev/null)"; exit 1; }
tools/locked.sh gate "$bin" regress run --update -j "$jobs" >"$log/regress.txt" 2>&1
stamp "$(tail -n 1 "$log/regress.txt")"
mapfile -t fails < <(failing "$log/regress.txt")
# Gotcha: timeouts come in bursts under scope memory thrash, not from hangs; a real hang times out again
mapfile -t slow < <(awk '$1 == "ERROR" && /timed out/ { print $2 }' "$log/regress.txt")
if [ ${#slow[@]} -gt 0 ]; then
  tools/locked.sh gate "$bin" regress run --update -j 2 "${slow[@]}" >"$log/regress-retry.txt" 2>&1
  stamp "retried ${#slow[@]} timed-out: $(tail -n 1 "$log/regress-retry.txt")"
  mapfile -t fails < <({ printf '%s\n' "${fails[@]}" | grep -vxF -f <(printf '%s\n' "${slow[@]}"); failing "$log/regress-retry.txt"; } | grep . | sort -u)
fi

if [ ${#fails[@]} -gt 0 ] && [ -s "$accepts" ]; then
  # one --accept run per distinct reason, limited to failing entries a branch accepted
  awk -F'\t' 'NR == FNR { f[$1] = 1; next } f[$2] { print }' <(printf '%s\n' "${fails[@]}") "$accepts" >"$log/accepts-used.tsv"
  while IFS=$'\t' read -r reason; do
    mapfile -t names < <(awk -F'\t' -v r="$reason" '($3 " [" $1 "]") == r { print $2 }' "$log/accepts-used.tsv")
    tools/locked.sh gate "$bin" regress run --accept "$reason" -j "$jobs" "${names[@]}" >>"$log/accept.txt" 2>&1
  done < <(awk -F'\t' '{ print $3 " [" $1 "]" }' "$log/accepts-used.tsv" | sort -u)
  if [ -s "$log/accept.txt" ]; then
    stamp "accepted from trailers: $(cut -f2 "$log/accepts-used.tsv" | sort -u | tr '\n' ' ')"
    mapfile -t fails < <({ printf '%s\n' "${fails[@]}" | grep -vxF -f <(cut -f2 "$log/accepts-used.tsv"); failing "$log/accept.txt"; } | sort -u)
  fi
fi

# the wave's coverage union + head: porttags progress verifies by it, as run dirs get pruned (tools/porttags/src/coverage.rs)
mapfile -t covs < <(awk '$NF ~ /^out\/regress\// { print $NF "/coverage.json" }' "$log"/regress*.txt "$log/accept.txt" 2>/dev/null |
  while read -r f; do [ -f "$f" ] && echo "$f"; done)
if [ ${#covs[@]} -gt 0 ] && jq -s '{entries: length, hits: (map(.hits // []) | add | unique)}' "${covs[@]}" >"$log/coverage.json"; then
  stamp "coverage of ${#covs[@]} runs -> $log/coverage.json"
else
  rm -f "$log/coverage.json"
  stamp "no coverage.json written (${#covs[@]} runs)"
fi

# Byte ratchet: every entry's output digests against the nearest earlier wave's on master (MERGING.md § Byte ratchet).
# A failing try skips it and the seed: its tree never lands (282 s on wave 20261210-172001's try 2)
if [ ${#fails[@]} -gt 0 ]; then
  stamp "regress failed: hashes and A-cache seed skipped"
  # not 'running' to ab-bytes' seeded_note, and seeds nothing (`--seed: 0`)
  echo "ab-bytes --seed: 0 run dirs stored (regress failed; skipped)" >"$log/ab-seed.txt"
else
  mapfile -t vlogs < <(for f in regress regress-retry accept; do [ -f "$log/$f.txt" ] && echo "$log/$f.txt"; done)
  tools/rm-out.sh "${log:?}/hashes"
  mapfile -t gone < <(tools/wave-hashes.sh store "$log/hashes" "${vlogs[@]}" | sed -n 's/^gone //p')
  if [ ${#gone[@]} -gt 0 ]; then
    stamp "hashes: ${#gone[@]} run dirs gone before hashing (${gone[*]:0:6}); rerunning them"
    tools/locked.sh gate "$bin" regress run --fresh -j "$jobs" "${gone[@]}" >"$log/regress-gone.txt" 2>&1
    vlogs+=("$log/regress-gone.txt")
    mapfile -t gone < <(tools/wave-hashes.sh store "$log/hashes" "${vlogs[@]}" | sed -n 's/^gone //p')
    [ ${#gone[@]} -gt 0 ] && { blamed=() why="hashes (run dirs gone: ${gone[*]:0:6})"; retry_or_fail; continue; }
  fi
  tools/ab-bytes.sh --seed "$bin" "${vlogs[@]}" >"$log/ab-seed.txt" 2>&1 || true
  if prev=$(tools/wave-hashes.sh prev "$base"); then
    tools/wave-hashes.sh diff "$prev" "$log/hashes" >"$log/bytes.txt"
    p=${prev##*/}
    stamp "$(tail -n 1 "$log/bytes.txt") vs ${p:0:9} (wave: ${merged[*]}; $log/bytes.txt)"
    grep -v '^bytes:' "$log/bytes.txt" | head -n 8 | sed 's/^/  /'
    n=$(grep -vc '^bytes:' "$log/bytes.txt")
    [ "$n" -gt 8 ] && echo "  … $((n - 8)) more"
    undeclared
  else
    stamp "bytes: no earlier wave hashes on master's first-parent line; $(ls "$log/hashes" | wc -l) entries stored"
  fi
fi

if [ ${#fails[@]} -eq 0 ]; then
  git add data/regress
  git diff --cached --quiet || git commit -q -m "regress: ratchet after merge wave (${merged[*]})"
  h=$(git rev-parse HEAD)
  mkdir -p out/wave-hashes && tools/rm-out.sh "out/wave-hashes/${h:?}" && cp -r "$log/hashes" "out/wave-hashes/.$h.$$" && mv -T "out/wave-hashes/.$h.$$" "out/wave-hashes/$h"
  ls -dt out/wave-hashes/*/ | tail -n +201 | sed 's#/$##' | xargs -r tools/rm-out.sh
  # the vector baseline later fixgates compare against (crates/rsf-server/tests/vectors.rs RSF_VECTORS_BASELINE)
  vs=$(sed -n 's/^gate .* → //p' "$log/build.txt" | head -n 1)/vectors.json
  [ -n "$test" ] && [ -s "$vs" ] && mkdir -p out/vectors-baseline &&
    cp "$vs" "out/vectors-baseline/.$h.$$" && mv "out/vectors-baseline/.$h.$$" "out/vectors-baseline/$h.json"
  ls -t out/vectors-baseline/*.json 2>/dev/null | tail -n +201 | xargs -r rm -f
  # archived before the push: a replay-at of the new master in between rebuilt it, and that rebuild's bytes miss
  # every wave seed (51f4324c4, built 32 s after its push, 2026-12-03)
  arc=0
  [ -n "$push" ] && { tools/bin-archive.sh "$bin" || arc=1; }
  pass_push
  if [ $arc = 1 ]; then
    stamp "ARCHIVE-FAILED: out/bin/$h (A for queued A/Bs, the A-cache's wave seeds); rerun tools/bin-archive.sh $bin"
    exit 1
  fi
  # after the push, detached: its replay-at queues for a build slot like any agent's (7666 s once), which would hold
  # the next wave back; a failure only shows in its log (det A sides at $h then build it via replay-at)
  if [ -n "$push" ] && [ "${WAVE_PHYSX_ARCHIVE:-1}" != 0 ]; then
    setsid nohup tools/bin-archive-physx.sh "$h" >"$log/physx-archive.txt" 2>&1 </dev/null 9>&- &
    stamp "physx archive started: $log/physx-archive.txt"
  fi
  # stepdiff's build-free ours (tools/traced-at.sh); detached for the same reason
  if [ -n "$push" ] && [ "${WAVE_TRACED_ARCHIVE:-1}" != 0 ]; then
    setsid nohup tools/bin-archive-traced.sh "$h" >"$log/traced-archive.txt" 2>&1 </dev/null 9>&- &
    stamp "traced archive started: $log/traced-archive.txt"
  fi
  exit 0
fi

attribute
stamp "FAIL: ${fails[*]} — attribution in $report"
cat "$report"
blame_regress
retry_or_fail
done
