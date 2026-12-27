#!/usr/bin/env bash
# Master's baseline per commit, so an A/B against a merge base replays only the branch (tools/prove.sh, ab-bytes.sh
# --baseline): out/baseline/<sha>/ = the fresh full regress of master commit <sha> with its archived replay
# (tools/replay-at.sh), run in the detached worktree ../rf-baseline: regress.txt, table.tsv (every entry's `entry verdict
# differ payload≠ state≠`, rundir-lib.sh regress_table), sums/<entry>.sums (ab-bytes.sh's compared outputs), commit, binary,
# seconds; `from` names the ancestor it was copied from when nothing the replays read changed since; `gate` how many entries came from
# the landing gate's own run (harvest below). Built in .tmp-<sha>-<pid>, then renamed: a dir that exists is complete and
# never changes. One build at a time (.build.lock); the replays run in BASELINE_CHUNK (40)-entry gate holds, so a waiting
# gate waits one chunk at most.
# usage: tools/baseline.sh get <sha>       the ready dir; else says `baseline: building … ETA <s>s` on stderr, then waits for
#                                          the build that runs or builds it itself (exit 1: the build failed)
#        tools/baseline.sh status [<sha>]  `ready <dir>` (exit 0), `building …, ETA <s>s` or `queued …` (3), `missing` (4)
#        tools/baseline.sh newest <sha>    the ready dir of <sha> or of its newest first-parent ancestor (50 back), else exit 4
#        tools/baseline.sh after <sha>     the fast gate's landing hook (FASTGATE.md step 9), detached, idle lock class:
#                                          harvests the gate's run first, then the newest landing wins, tips that land
#                                          meanwhile are skipped. Log: runs.log
#        tools/baseline.sh harvest <sha> [<gate run dir>]   that harvest alone (default run: out/fastgate/runs/*/head = <sha>)
set -uo pipefail
here=${BASELINE_TOOLS:-$(cd "$(dirname "$0")" && pwd)}
base=$(dirname "$(git -C "$here" rev-parse --path-format=absolute --git-common-dir)")
d=$base/out/baseline
usage() { sed -n '10,17p' "$0" >&2; exit 2; }
[ $# -ge 1 ] || usage
cmd=$1; shift
# Gotcha: a landing resets the main checkout under the hook, and bash reads a script lazily: the hook runs a private copy
if [ "$cmd" = after ] && [ -z "${BASELINE_TOOLS:-}" ]; then
  cp "$0" "${self:=$(mktemp)}" || exit 2
  BASELINE_TOOLS=$here BASELINE_SELF=$self exec bash "$self" after "$@"
fi
[ -z "${BASELINE_SELF:-}" ] || trap 'rm -f "$BASELINE_SELF"' EXIT
. "$here/rundir-lib.sh"
# a gate's priority, remote-slot ban, LTO and regress lease are its own
unset LOCK_PRIO REMOTE_SLOTS FG_LOCKED RSF_LTO
# Gotcha: a trial's RSF_REGRESS_* (prove.sh's caller's env) once built master's baseline as a grid run: none reach a build.
# RSF_REGRESS_TRUTH is kept on purpose: master on a staged dump, built apart in truth-<key>/ (key: the dump's path, files,
# sizes, mtimes), so out/baseline/<sha>/ is always master as installed. Locks, .building, .want and runs.log stay shared.
for v in $(compgen -e | grep '^RSF_REGRESS_' | grep -vx RSF_REGRESS_TRUTH); do unset "$v"; done
top=$d on=
if [ -n "${RSF_REGRESS_TRUTH:-}" ]; then
  [ "$cmd" = after ] && { echo "baseline: after is master's own: unset RSF_REGRESS_TRUTH" >&2; exit 2; }
  t=$(realpath -e "$RSF_REGRESS_TRUTH") || exit 2
  d=$top/truth-$( { echo "$t"; find "$t" -printf '%P %s %T@\n' | sort; } | sha256sum | cut -c1-12)
  on=" on ${d##*/}"
fi
mkdir -p "$top" || exit 2
log() { echo "$(date -Is) $1$on ${*:2}" >>"$top/runs.log"; }
sha_of() { git -C "$base" rev-parse -q --verify "$1^{commit}" || { echo "baseline: no commit $1" >&2; exit 2; }; }
last_s() { cat "$(ls -t "$d"/*/seconds 2>/dev/null | head -n 1)" 2>/dev/null || echo 1000; }

# building: `building <sha9> <done>/<n> since <s>s, ETA <s>s` while a live build runs, else exit 1
building() {
  local sha start n tmp pid now done e o=
  read -r sha start n tmp pid 2>/dev/null <"$top/.building" && kill -0 "$pid" 2>/dev/null || return 1
  [ "${tmp%/*}" = "$top" ] || o=" on ${tmp%/*}" o=" on ${o##*/}"
  now=$(date +%s) done=$(cat "$tmp"/chunk-*.txt 2>/dev/null | grep -cE '^(PASS|FAIL|ERROR) ')
  if [ "$done" -gt 0 ]; then e=$(((now - start) * (n - done) / done)); else e=$(($(last_s) - (now - start))); fi
  echo "building ${sha:0:9}$o $done/$n since $((now - start))s, ETA $((e > 0 ? e : 60))s"
}

status() {
  local s=${1:-} b
  [ -n "$s" ] && [ -d "$d/$s" ] && { echo "ready $d/$s"; return 0; }
  b=$(building) || b=
  [ -z "$s" ] && { echo "${b:-idle}; newest$on: $(ls -t "$d" | grep -m1 -E '^[0-9a-f]{40}$')"; return 0; }
  [[ $b == "building ${s:0:9}$on "* ]] && { echo "$b"; return 3; }
  [ -z "$on" ] && [ "$(cat "$top/.want" 2>/dev/null)" = "$s" ] && { echo "queued after: ${b:-nothing}; then ~$(last_s)s"; return 3; }
  echo "missing"
  return 4
}

# same_as <sha>: the nearest first-parent ancestor with a baseline, when nothing but docs changed since
same_as() {
  local a
  for a in $(git -C "$base" rev-list --first-parent -n 20 "$1^" 2>/dev/null); do
    [ -d "$d/$a" ] || continue
    git -C "$base" diff --quiet "$a" "$1" -- . ':(exclude)docs' ':(exclude)research' ':(exclude)*.md' && echo "$a"
    return
  done
  return 1
}

# same_build <sha> <checkout at sha>: that ancestor, when neither the replay's build inputs nor data/ changed since (the
# gate's own test for another tree's proof, FASTGATE.md § Proof accepted); anything but its exit 3 means a real build
same_build() {
  local a
  a=$(newest "$1^") && a=${a##*/} || return 1
  git -C "$base" diff --quiet "$a" "$1" -- data || return 1
  (cd "$2" && python3 -I "$here/replay_inputs.py" touched "$a" >/dev/null 2>&1)
  [ $? = 3 ] && echo "$a"
}

# newest <sha>: the ready baseline of <sha> or of its newest first-parent ancestor
newest() {
  local a
  for a in $(git -C "$base" rev-list --first-parent -n 50 "$1" 2>/dev/null); do
    [ -d "$d/$a" ] && { echo "$d/$a"; return 0; }
  done
  return 4
}

# harvest <sha> [<run>]: the landing gate's own verdicts (its regress, retry and accept output: the binary replay-at
# <sha> gives, on the landed tree but for the ratchet) and output sums into .gate-<sha>/, for build to skip those entries.
# Sums come from a reflink copy of each run dir, or from the proof the gate accepted (<run>/proof `sums <dir>`). Run it
# at once: regress prunes the gate's run dirs as soon as its lease ends; a run dir gone or ERROR is just replayed.
harvest() {
  local sha=$1 run=${2:-} st g sd e v r f files=()
  [ -n "$on" ] || [ -d "$d/$sha" ] && return 0
  [ -n "$run" ] || run=$(grep -lx "$sha" "$base"/out/fastgate/runs/*/head 2>/dev/null | tail -n 1) && run=${run%/head}
  [ -n "$run" ] && [ -d "$run" ] || return 0
  st=$d/.gate-$sha
  [ -d "$st" ] && return 0
  g=$st.tmp-$$
  mkdir -p "$g/sums" "$g/runs" || return 1
  sd=$(sed -n 's/^sums //p' "$run/proof" 2>/dev/null)
  for f in regress regress-retry accept; do [ -f "$run/$f.txt" ] && files+=("$run/$f.txt"); done
  [ ${#files[@]} -gt 0 ] || { "$base/tools/rm-out.sh" "$g" >/dev/null; return 0; }
  regress_table "${files[@]}" >"$g/table.tsv"
  while IFS=$'\t' read -r e v _; do
    [[ $v == PASS || $v == FAIL ]] && git -C "$base" cat-file -e "$sha:data/regress/$e.toml" 2>/dev/null || continue
    if [ -n "$sd" ]; then
      cp "$sd/$e.sums" "$g/sums/$e.sums" 2>/dev/null
    else
      r=$(last_run_dir "$e" "${files[@]}")
      # a prune racing the copy fails it, never leaves half a dir hashed
      [ -n "$r" ] && cp -r --reflink=auto "$base/$r" "$g/runs/$e" 2>/dev/null && [ -f "$g/runs/$e/report.json" ] &&
        run_sums "$g/runs/$e" | sort >"$g/sums/$e.sums"
    fi
    grep -qvE '^[^ ]+ [0-9a-f]{64}$' "$g/sums/$e.sums" 2>/dev/null && rm -f "$g/sums/$e.sums"
    [ -s "$g/sums/$e.sums" ] || rm -f "$g/sums/$e.sums"
  done <"$g/table.tsv"
  # the last line of each harvested entry, in the regress output's format
  awk -v s="$g/sums" '$1 ~ /^(PASS|FAIL|ERROR|MISSING)$/ && NF >= 2 { if (!($2 in l)) o[++k] = $2; l[$2] = $0 }
    END { for (i = 1; i <= k; i++) { f = s "/" o[i] ".sums"; if ((getline _ < f) > 0) print l[o[i]]; close(f) } }' "${files[@]}" >"$g/lines.txt"
  echo "$run" >"$g/from"
  "$base/tools/rm-out.sh" "$g/runs" >/dev/null
  mv -T "$g" "$st" || return 1
  log "${sha:0:9} harvested $(wc -l <"$st/lines.txt") entries from the gate's run ${run##*/}${sd:+ (accepted proof)}"
}

# build <sha>: out/baseline/<sha>, unless it exists; waits for a running build first
build() {
  # tmp stays global: the EXIT trap reads it after build returns
  local sha=$1 t0 wt bin from e r n i k part entries st got=() all
  [ -d "$d/$sha" ] && return 0
  exec 8>"$top/.build.lock"
  flock 8
  [ -d "$d/$sha" ] && { exec 8>&-; return 0; }
  t0=$(date +%s) tmp=$d/.tmp-$sha-$$
  # no half baseline: a build that ends early leaves nothing
  trap '[ -d "$tmp" ] && "$base/tools/rm-out.sh" "$tmp" >/dev/null; rm -f "$top/.building"' EXIT
  wt=${BASELINE_WT:-$(dirname "$base")/rf-baseline}
  if ! from=$(same_as "$sha"); then
    [ -d "$wt" ] || (cd "$base" && tools/worktree-add.sh "$wt" --detach "$sha" >/dev/null) || { log "${sha:0:9} worktree $wt failed"; return 1; }
    git -C "$wt" checkout -q -f --detach "$sha" || { log "${sha:0:9} checkout failed"; return 1; }
    from=$(same_build "$sha" "$wt") || from=
  fi
  if [ -n "$from" ]; then
    cp -r --reflink=auto "$d/$from" "$tmp" && echo "$sha" >"$tmp/commit" && echo "$from" >"$tmp/from" && mv -T "$tmp" "$d/$sha" || return 1
    log "${sha:0:9} copied from ${from:0:9} (nothing the replays read changed)"
    exec 8>&-
    return 0
  fi
  mkdir -p "$tmp/sums" || return 1
  bin=$(cd "$wt" && tools/replay-at.sh "$sha" 2>"$tmp/replay-at.txt" | tail -n 1)
  [[ $bin == /* ]] || bin=$wt/$bin
  [ -x "$bin" ] || { log "${sha:0:9} no binary ($(tail -n 1 "$tmp/replay-at.txt"))"; return 1; }
  bin=$(realpath "$bin")
  mapfile -t all < <(ls "$wt"/data/regress/*.toml | sed 's#.*/##; s#\.toml$##')
  entries=("${all[@]}") st=$d/.gate-$sha
  if [ -z "$on" ] && [ -s "$st/lines.txt" ]; then
    mapfile -t got < <(awk '{ print $2 }' "$st/lines.txt" | grep -xF -f <(printf '%s\n' "${all[@]}"))
    mapfile -t entries < <(printf '%s\n' "${all[@]}" | grep -vxF -f <(printf '%s\n' "${got[@]}" ""))
    awk 'NR == FNR { g[$1] = 1; next } g[$2]' <(printf '%s\n' "${got[@]}") "$st/lines.txt" >"$tmp/gate.txt"
    for e in "${got[@]}"; do cp "$st/sums/$e.sums" "$tmp/sums/"; done
    echo "${#got[@]} of ${#all[@]} entries from the landing gate's run $(cat "$st/from")" >"$tmp/gate"
  fi
  n=${#entries[@]} k=${BASELINE_CHUNK:-40}
  echo "$sha $t0 $n $tmp $$" >"$top/.building"
  export RSF_REGRESS_LEASE=$$
  for ((i = 0; i < n; i += k)); do
    part=("${entries[@]:i:k}")
    j=${BASELINE_J:-$(. "$here/lock-lib.sh" 2>/dev/null && replay_jobs "$wt" || echo 7)}
    (cd "$wt" && LOCK_ENTRIES=${#part[@]} tools/locked.sh gate "$bin" regress run --fresh -j "$j" "${part[@]}") >"$tmp/chunk-$((100000 + i)).txt" 2>&1
  done
  cat "$tmp"/gate.txt "$tmp"/chunk-*.txt >"$tmp/regress.txt" 2>/dev/null
  (cd "$wt" && rerun_timeouts "$bin" "$tmp/regress.txt" --fresh)
  for e in "${entries[@]}"; do
    r=$(last_run_dir "$e" "$tmp/regress.txt")
    [ -n "$r" ] && [ -d "$wt/$r" ] && run_sums "$wt/$r" | sort >"$tmp/sums/$e.sums"
  done
  regress_table "$tmp/regress.txt" >"$tmp/table.tsv"
  [ "$(wc -l <"$tmp/table.tsv")" = "${#all[@]}" ] || { log "${sha:0:9} partial: $(wc -l <"$tmp/table.tsv") of ${#all[@]} entries judged ($tmp)"; return 1; }
  echo "$sha" >"$tmp/commit"
  echo "$bin $(sha256sum <"$bin" | cut -c1-16)" >"$tmp/binary"
  echo $(($(date +%s) - t0)) >"$tmp/seconds"
  mv -T "$tmp" "$d/$sha" || return 1
  log "${sha:0:9} built in $(cat "$d/$sha/seconds")s$([ ${#got[@]} = 0 ] || echo " (${#got[@]} from the gate)"): $(cut -f2 "$d/$sha/table.tsv" | sort | uniq -c | paste -sd' ')"
  [ ! -d "$st" ] || "$base/tools/rm-out.sh" "$st" >/dev/null
  rm -f "$top/.building"
  exec 8>&-
}

case $cmd in
  status) [ $# -le 1 ] || usage; status ${1:+"$(sha_of "$1")"} ;;
  get)
    [ $# = 1 ] || usage
    sha=$(sha_of "$1")
    [ -d "$d/$sha" ] && { echo "$d/$sha"; exit 0; }
    s=$(status "$sha")
    [ "$s" = missing ] && s="not built: building it now (~$(last_s)s$(b=$(building) && echo ", after the running one: $b"))"
    echo "baseline: ${sha:0:9} $s" >&2
    build "$sha" && [ -d "$d/$sha" ] || { echo "baseline: build of ${sha:0:9} failed ($top/runs.log)" >&2; exit 1; }
    echo "$d/$sha"
    ;;
  newest) [ $# = 1 ] || usage; newest "$(sha_of "$1")" ;;
  harvest) [ $# -ge 1 ] && [ $# -le 2 ] || usage; harvest "$(sha_of "$1")" "${2:-}" ;;
  after)
    [ $# = 1 ] || usage
    sha=$(sha_of "$1")
    harvest "$sha" || log "${sha:0:9} harvest failed"
    # stagings of tips skipped meanwhile
    for g in "$d"/.gate-*; do [ -d "$g" ] && [ -n "$(find "$g" -maxdepth 0 -mmin +1440)" ] && "$base/tools/rm-out.sh" "$g" >/dev/null; done
    echo "$sha" >"$d/.want.$$" && mv "$d/.want.$$" "$d/.want"
    exec 7>"$d/.after.lock"
    flock -n 7 || exit 0
    export LOCK_IDLE=1 LOCK_IDLE_S=${BASELINE_IDLE_S:-1800}
    last=
    while want=$(cat "$d/.want") && [ "$want" != "$last" ]; do
      last=$want
      ( build "$want" ) || log "${want:0:9} FAILED"
    done
    exec 7>&-
    # a tip written between the last read and the unlock found the lock still held
    [ "$(cat "$d/.want")" = "$last" ] || exec "$here/baseline.sh" after "$(cat "$d/.want")"
    ;;
  *) usage ;;
esac
