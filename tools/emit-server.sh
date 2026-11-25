#!/usr/bin/env bash
# Emit every rsf-server `/// port:` body (out/emit/rsf-server, untracked; the previous run is replaced) and
# type-check it against its generated traits (`rsf-emit --features check`). Summary on stdout; logs in out/emit/.
# NOCHECK=1 skips the cargo check.
set -uo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
cd "$root"
rm -rf out/emit/rsf-server
task rsre -- emit 26139947 --crate rsf-server --to out/emit/rsf-server > out/emit/server-run.log 2>&1 || { tail -n 20 out/emit/server-run.log; exit 1; }
grep -E '^emit:|FAILED' out/emit/server-run.log | head -n 5
[ "${NOCHECK:-0}" = 1 ] && exit 0
# local, not tools/locked.sh: a remote slot lacks the untracked out/emit (and rsf-emit doesn't build rsf-server)
nice -n 10 cargo check -p rsf-emit --features check -j 4 > out/emit/server-check.log 2>&1
echo "check exit $? errors $(grep -cE '^error(\[E[0-9]+\])?: ' out/emit/server-check.log)"
grep -E '^error(\[E[0-9]+\])?: ' out/emit/server-check.log | sort | uniq -c | sort -rn | head -n "${TAIL:-25}" || true
