#!/usr/bin/env bash
# Emit every rsf-server `/// port:` body (out/emit/rsf-server, untracked; the previous run is replaced) and
# type-check it against its generated traits (tools/emit-check, built in out/emit/check). Summary on stdout; logs in out/emit/.
# NOCHECK=1 skips the cargo check.
set -uo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
cd "$root"
tools/rm-out.sh out/emit/rsf-server
task rsre -- emit 26139947 --crate rsf-server --to out/emit/rsf-server > out/emit/server-run.log 2>&1 || { tail -n 20 out/emit/server-run.log; exit 1; }
grep -E '^emit:|FAILED' out/emit/server-run.log | head -n 5
[ "${NOCHECK:-0}" = 1 ] && exit 0
mkdir -p out/emit/check
cp tools/emit-check/Cargo.toml tools/emit-check/lib.rs out/emit/check/
# local, not tools/locked.sh: a remote slot lacks the untracked out/emit (and this doesn't build rsf-server)
nice -n 10 cargo check --manifest-path out/emit/check/Cargo.toml -j 4 > out/emit/server-check.log 2>&1
echo "check exit $? errors $(grep -cE '^error(\[E[0-9]+\])?: ' out/emit/server-check.log)"
grep -E '^error(\[E[0-9]+\])?: ' out/emit/server-check.log | sort | uniq -c | sort -rn | head -n "${TAIL:-25}" || true
