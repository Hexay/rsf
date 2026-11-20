#!/usr/bin/env bash
# npc-world.sh [tag] [-- extra test args]: the NPC world check (tests/npc_world.rs, with its navtiles
# and door-write checks) under nice, navbuild debug on, to out/npc-world/<tag>.log; prints only the
# score lines. Env passes through (RSF_WORLD_TRUTH, RSF_NPC_NAV, RSF_NPC_RANDLOG, ...).
set -uo pipefail
cd "$(dirname "$0")/.."
tag=${1:-run}
shift || true
[ "${1:-}" = "--" ] && shift
mkdir -p out/npc-world
log=out/npc-world/$tag.log
RUST_LOG=${RUST_LOG:-rsf_server::navbuild=debug} nice -n 10 \
    cargo test -q -j 4 -p rsf-server --profile sim --no-default-features --test server npc_world -- --ignored --nocapture "$@" > "$log" 2>&1
rc=$?
grep -v DEBUG "$log" | grep -E "navtiles check:|door writes:|world check over|pinned boot|^error|panicked|test result" | cut -c1-300
echo "exit $rc, log $log"
exit $rc
