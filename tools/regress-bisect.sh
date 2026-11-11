#!/usr/bin/env bash
# First bad master commit for one regress entry (docs/net/REPLAY.md § Bisect).
# usage: tools/regress-bisect.sh <entry> <good-sha> <bad-sha>   (run in a checkout; judged by ITS data/regress/<entry>.toml)
# Bisects the first-parent chain good..bad over archived binaries (out/bin/<sha>/replay). Commits
# that leave the binary's inputs alone share one binary, so the steps are runs of such commits.
# Builds (build lock, worktree ../rf-bisect) only when no archived binary is left in the range.
# Prints the first bad sha and the entry's report.txt diff, last good vs first bad (DIFF_LINES, 80).
set -uo pipefail
[ $# = 3 ] || { sed -n '3p' "$0" >&2; exit 2; }
e=$1
top=$(git rev-parse --show-toplevel) || exit 2
cd "$top" || exit 2
[ -f "data/regress/$e.toml" ] || { echo "no entry data/regress/$e.toml" >&2; exit 2; }
good=$(git rev-parse "$2^{commit}") && bad=$(git rev-parse "$3^{commit}") || exit 2
git merge-base --is-ancestor "$good" "$bad" || { echo "$2 is not an ancestor of $3" >&2; exit 2; }

BIN_PATHS=(crates tools/replay tools/capdiff Cargo.lock Cargo.toml rust-toolchain.toml)
mapfile -t chain < <(git rev-list --first-parent --reverse "$good..$bad")
c=("$good" "${chain[@]}")
# grp[i]: step index of c[i]; first[g]: the commit that made step g's binary
grp=(0) first=("$good")
for ((i = 1; i < ${#c[@]}; i++)); do
  g=${grp[i - 1]}
  git diff --quiet "${c[i - 1]}" "${c[i]}" -- "${BIN_PATHS[@]}" || { g=$((g + 1)); first+=("${c[i]}"); }
  grp+=("$g")
done
m=${grp[-1]}
echo "bisect $e: ${#chain[@]} first-parent commits, $((m + 1)) binary steps"
[ "$m" -gt 0 ] || { echo "no commit in $good..$bad changes the replay binary's inputs"; exit 1; }

declare -A bin
for ((i = 0; i < ${#c[@]}; i++)); do
  g=${grp[i]}
  [ -z "${bin[$g]:-}" ] && [ -x "out/bin/${c[i]}/replay" ] && bin[$g]=out/bin/${c[i]}/replay
done
# the good end: an archived ancestor with the same inputs
if [ -z "${bin[0]:-}" ]; then
  s=$good
  for _ in 1 2 3 4 5 6 7 8; do
    git diff --quiet "$s^" "$s" -- "${BIN_PATHS[@]}" 2>/dev/null || break
    s=$(git rev-parse "$s^")
    [ -x "out/bin/$s/replay" ] && { bin[0]=out/bin/$s/replay; break; }
  done
fi

wt=$(dirname "$top")/rf-bisect
build() { # step → bin[step], built at its first commit in $wt
  local s=${first[$1]} t
  t=$(date +%s)
  if [ ! -d "$wt" ]; then
    git worktree add -q --detach "$wt" "$s" && ln -s "$(readlink -f out)" "$wt/out" || return 1
  fi
  git -C "$wt" checkout -q --detach "$s" || return 1
  (cd "$wt" && "$top/tools/locked.sh" build cargo build -q -j 4 --profile sim -p replay) >"out/bisect-$e.build.txt" 2>&1 ||
    { echo "  build $s FAILED (out/bisect-$e.build.txt)"; return 1; }
  mkdir -p "out/bin/$s"
  cp "$wt/target/sim/libsteam_api.so" "out/bin/$s/" 2>/dev/null
  cp "$wt/target/sim/replay" "out/bin/$s/replay.tmp" && mv "out/bin/$s/replay.tmp" "out/bin/$s/replay" || return 1
  printf '{"commit":"%s","profile":"sim","archived":%s,"from":"%s"}' "$s" "$(date +%s)" "$wt/target/sim/replay" >"out/bin/$s/build.json"
  bin[$1]=out/bin/$s/replay
  echo "  built step $1 (${s:0:10}) in $(($(date +%s) - t))s"
}
# One replay at a time, so no gate lock (it's for multi-entry runs): queueing each step behind
# full regress runs would cost ~7 min per step.
judge() { # step → 0 pass, 1 fail, 2 untestable
  local l
  l=$("${bin[$1]}" regress run "$e" 2>&1 | grep -E '^(PASS|FAIL|ERROR|MISSING) ' | head -n 1)
  echo "  step $1 ${first[$1]:0:10}: ${l:-no verdict}" | cut -c1-220
  case $l in PASS*) return 0 ;; FAIL*) return 1 ;; MISSING*) echo "pinned files changed: re-pin $e first"; exit 2 ;; *) return 2 ;; esac
}

lo=0 hi=$m
declare -A skip
if [ -n "${bin[$m]:-}" ]; then judge "$m"; r=$?; [ $r = 0 ] && { echo "$3 passes: nothing to bisect"; exit 1; }; fi
if [ -n "${bin[0]:-}" ]; then judge 0; r=$?; [ $r = 1 ] && { echo "$2 already fails"; exit 1; }; fi
while [ $((hi - lo)) -gt 1 ]; do
  mid=$(((lo + hi) / 2)) pick=
  for ((g = lo + 1; g < hi; g++)); do
    [ -n "${bin[$g]:-}" ] && [ -z "${skip[$g]:-}" ] || continue
    d=$((g > mid ? g - mid : mid - g))
    [ -z "$pick" ] || [ "$d" -lt "$best" ] && { pick=$g best=$d; }
  done
  if [ -z "$pick" ]; then
    for ((d = 0; d < hi - lo; d++)); do
      for g in $((mid - d)) $((mid + d)); do
        [ "$g" -gt "$lo" ] && [ "$g" -lt "$hi" ] && [ -z "${skip[$g]:-}" ] && { pick=$g; break 2; }
      done
    done
    [ -n "$pick" ] || break
    build "$pick" || { skip[$pick]=1; continue; }
  fi
  judge "$pick"
  case $? in 0) lo=$pick ;; 1) hi=$pick ;; *) skip[$pick]=1 ;; esac
done

if [ $((hi - lo)) -gt 1 ]; then
  echo "UNRESOLVED: first bad is in ${first[$((lo + 1))]:0:10}..${first[$hi]:0:10} (steps $((lo + 1))..$hi untestable)"
  exit 1
fi
echo "FIRST BAD ${first[$hi]} $(git log -1 --format=%s "${first[$hi]}")"
for s in "$lo" "$hi"; do [ -n "${bin[$s]:-}" ] || build "$s" || exit 1; done

# report diff: fresh replays, output dir known from the replay's pid
report() {
  local pf=out/bisect-$e.$1.pid
  sh -c 'echo $$ >"$0"; exec "$@"' "$pf" "${bin[$1]}" regress run --fresh "$e" >/dev/null 2>&1
  echo "out/regress/$e/last-$(cat "$pf")/report.txt"
  rm -f "$pf"
}
a=$(report "$lo") b=$(report "$hi")
echo "report diff ${first[$lo]:0:10} → ${first[$hi]:0:10} ($a vs $b):"
diff -u "$a" "$b" | sed -E 's/last-[0-9]+/last-N/g' | head -n "${DIFF_LINES:-80}"
exit 0
