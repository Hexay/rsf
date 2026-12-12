#!/usr/bin/env bash
# Batched merge: one merge-wave for several pinned branches, verify each, install staged truth.
# usage: merge-batch.sh [--wait PID] [--no-wait] [--host] [--install[-changed] PIN=STAGE_REL]... PIN...
#   --host     build the plugin host from master+all pins first; rebuild from master if a pin misses
#   --install  out/truth-stage/STAGE_REL into out/truth/26139947/ (new files only), inside the wave before its
#              regress and out again if PIN drops (merge-wave.sh --install); --install-changed also replaces a file
#   --no-wait  exit 75 when another wave holds out/coord/.wave.lock, instead of queueing behind it
# One wave at a time per checkout: waves 199 and 200 ran at once and one built a half-merged tree.
# The coordinator runs the installed copy out/coord/merge-batch.sh (it resets the main checkout it lives
# beside); this tracked file is its source: change it here, then `cp tools/merge-batch.sh out/coord/`.
g=${MB_ROOT:-/srv/agents/work/rustframework}  # MB_ROOT: a scratch clone for dry runs
# merge gates stay local (warm build dir; remote cold builds took 931 s, batch 81)
export LOCK_PRIO=1 REMOTE_SLOTS=0 RSF_LTO=thin
host= ; wait= ; nowait= ; installs=() ; pins=()
args=("$@")
while [ $# -gt 0 ]; do
  case $1 in
    --wait) wait=$2; shift 2 ;;
    --no-wait) nowait=1; shift ;;
    --host) host=1; shift ;;
    --install | --install-changed) installs+=("$1" "${2%%=*}=$g/out/truth-stage/${2#*=}"); shift 2 ;;
    *) pins+=("$1"); shift ;;
  esac
done
# the whole run holds the wave lock; -o: builds' daemons (sccache) must not inherit it
lock=$g/out/coord/.wave.lock
if [ -z "${MB_LOCKED:-}" ]; then
  mkdir -p "$g/out/coord" || exit 2
  MB_LOCKED=1 flock -n -E 75 -o "$lock" "$0" "${args[@]}"
  rc=$?
  [ $rc = 75 ] || exit $rc
  holder=$(cat "$lock.who" 2>/dev/null)
  [ -n "$nowait" ] && { echo "merge-batch: another wave is running (${holder:-holder unknown}); --no-wait: not started"; exit 75; }
  echo "merge-batch: waiting for the running wave (${holder:-holder unknown})"
  MB_LOCKED=1 exec flock -o "$lock" "$0" "${args[@]}"
fi
echo "pid $$ since $(date -Is): ${pins[*]}" >"$lock.who"
[ -n "$wait" ] && tail --pid="$wait" -f /dev/null
git -C $g fetch -q && git -C $g reset -q --hard origin/master || exit 1
# each pin's tip as this wave saw it: an agent's push mid-wave moves origin/$p past what landed
declare -A sha0
for p in "${pins[@]}"; do sha0[$p]=$(git -C $g rev-parse "origin/$p"); done
lint=$(cd $g && tools/porttags-build.sh) || { for p in "${pins[@]}"; do echo "NOT LANDED $p: porttags build failed on origin/master"; done; exit 1; }
pp=$g/tools/prepush.sh; [ -x "$pp" ] || pp=/srv/agents/work/rf-prepush/tools/prepush.sh
pre=$(mktemp -d); bad=
for p in "${pins[@]}"; do
  git -C $g worktree add -q --detach "$pre/$p" "origin/$p" 2>/dev/null
  (cd "$pre/$p" && "$lint" lint > "$pre/$p.lint" 2>&1) || { tail -n 3 "$pre/$p.lint"; echo "PREFLIGHT porttags FAIL $p"; bad=1; }
  (cd "$pre/$p" && "$pp" --trailers origin/master "origin/$p" > "$pre/$p.tr" 2>&1) || { grep -v '^trailers ok' "$pre/$p.tr"; echo "PREFLIGHT trailers FAIL $p"; bad=1; }
  git -C $g worktree remove -f "$pre/$p"
done
rm -rf "${pre:?}"
[ -n "$bad" ] && { for p in "${pins[@]}"; do echo "NOT LANDED $p"; done; exit 1; }
if [ -n "$host" ]; then
  for p in "${pins[@]}"; do git -C $g merge -q --no-edit "origin/$p" || exit 1; done
  (cd $g && task standin plugins:build 2>&1 | tail -n 2)
  git -C $g reset -q --hard origin/master
fi
mw=$(mktemp --suffix=-merge-wave.sh) && cp $g/tools/merge-wave.sh "$mw" && chmod +x "$mw"
mwlog=$(mktemp --suffix=-merge-wave.log)
(cd $g && set -o pipefail && "$mw" --test -j 7 --push master "${installs[@]}" "${pins[@]}" 2>&1 | tee "$mwlog" \
  | grep -v -E '^(PASS|locked.sh|WAVE FAIL|WAVE WARN |WAVE MOVED )' | grep -v '^    ' | grep -v '^- ' | tail -n 25 \
  && git push -q origin HEAD:ballista && echo pushed ballista)
git -C $g fetch -q
missed=
for p in "${pins[@]}"; do
  moved=
  if ! git -C $g merge-base --is-ancestor "origin/$p" origin/master &&
     git -C $g merge-base --is-ancestor "${sha0[$p]}" origin/master; then
    moved=1
  fi
  if [ -n "$moved" ] || git -C $g merge-base --is-ancestor "origin/$p" origin/master; then
    if [ -n "$moved" ]; then echo "LANDED $p ${sha0[$p]:0:9}, moved since (branch kept: re-queue)"; else echo "VERIFIED $p"; fi
    [ -n "$moved" ] || git -C $g push -q origin --delete "$p"
  else
    # the wave's `WAVE FAIL <branch> <check>: <detail>` lines (merge-wave.sh blame_gate) go back to the agent
    why=$(grep "^WAVE FAIL $p " "$mwlog" | sed "s/^WAVE FAIL $p //" | head -n 2 | paste -sd ';' -)
    echo "NOT LANDED $p${why:+: $why}"; missed=1
  fi
done
# changed entries no pin declared (merge-wave.sh undeclared): they landed; MOVED names the pin to explain them
grep -E '^WAVE (WARN|MOVED) ' "$mwlog"
rm -f "$mwlog"
if [ -n "$missed" ]; then
  git -C $g reset -q --hard origin/master && echo "main checkout reset to origin/master"
  [ -n "$host" ] && (cd $g && task standin plugins:build 2>&1 | tail -n 2) && echo "rebuilt host from master"
fi
