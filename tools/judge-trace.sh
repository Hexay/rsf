#!/usr/bin/env bash
# Write-trace of a regress run for porttags' judged.rs (research/speed/gate-throughput.md § Judge modules): strace
# with stacks, reduced by tools/judge-trace.py to <out.json>. Run from a worktree root.
# usage: tools/judge-trace.sh <out.json> <replay bin> [regress run args…]
# Stacks (-k) make a replay ~4× slower alone and ~14× at -j 7 (one strace serves every child): trace ≤ 10 entries
# with them, and a full run without (STACKS=0: which process writes what), in the gate:
#   STACKS=0 LOCK_CLASS=full tools/locked.sh gate tools/judge-trace.sh <out.json> <replay bin> --fresh -j 7
set -uo pipefail
[ $# -ge 2 ] || { sed -n '2,7p' "$0" >&2; exit 2; }
out=$1 bin=$(realpath "$2"); shift 2
k=-k; [ "${STACKS:-1}" = 0 ] && k=
strace -f $k -ttt -y -qq -s 200 \
  -e trace=execve,clone,clone3,fork,vfork,openat,creat,write,writev,pwrite64,pwritev,pwritev2,ftruncate,copy_file_range,rename,renameat,renameat2,unlink,unlinkat,linkat,truncate \
  -o "|python3 -I $(dirname "$(realpath "$0")")/judge-trace.py $bin > $out" "$bin" regress run "$@"
rc=$?
echo "rc=$rc"
exit $rc
