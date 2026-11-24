#!/usr/bin/env bash
# Scratch merge-queue clone for merge-batch/merge-wave dry runs: a local bare origin (master = this
# repo's origin/master, objects shared) and a checkout of it whose out/ is private for what waves write
# (merge-wave/, regress/, wave-hashes/, bin/, gate/, locks) and links the shared out/ for the rest.
# Pushes go to the bare origin only. Prints the checkout: run `MB_ROOT=<it> tools/merge-batch.sh …`.
# usage: tools/mq-scratch.sh <dir>   (re-run resets master to origin/master and drops other branches)
set -uo pipefail
[ $# = 1 ] || { sed -n '6p' "$0" >&2; exit 2; }
src=$(git rev-parse --show-toplevel) || exit 2
shared=$(readlink -f "$src/out")
mkdir -p "$1" || exit 2
d=$(cd "$1" && pwd)
o=$d/origin.git co=$d/co
common=$(git -C "$src" rev-parse --path-format=absolute --git-common-dir) || exit 2
git -C "$src" fetch -q origin master || exit 1
if [ ! -d "$o" ]; then
  git init -q --bare "$o" && echo "$common/objects" >"$o/objects/info/alternates" || exit 1
fi
git -C "$o" fetch -q "$common" "+refs/remotes/origin/master:refs/heads/master" || exit 1
git -C "$o" for-each-ref --format='%(refname)' refs/heads | grep -vx refs/heads/master | xargs -r -n 1 git -C "$o" update-ref -d
if [ ! -d "$co" ]; then
  git clone -q --shared "$o" "$co" || exit 1
fi
git -C "$co" config user.email mq@scratch && git -C "$co" config user.name mq-scratch
git -C "$co" config merge.regress.driver 'python3 -I tools/merge-regress.py %O %A %B'
git -C "$co" fetch -q --prune origin && git -C "$co" checkout -q -B master origin/master && git -C "$co" reset -q --hard origin/master || exit 1
mkdir -p "$co/out"
for p in "$shared"/*; do
  n=${p##*/}
  case $n in merge-wave | regress | wave-hashes | bin | gate | coord | prepush-*) mkdir -p "$co/out/$n"; continue ;; esac
  [ -e "$co/out/$n" ] || ln -s "$p" "$co/out/$n"
done
echo "$co"
