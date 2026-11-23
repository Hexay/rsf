#!/usr/bin/env bash
# cargo for a job holding a tools/locked.sh build slot with LOCK_REMOTE_OK=1: on a buildbox slot
# (RBUILD_SLOT) it runs through tools/remote-build.sh, else plain cargo. Exit 74 there = buildbox lost:
# queue for a local slot instead.
# usage: tools/rcargo.sh <cargo build|test|check|clippy|doc args…>
[ -n "${RBUILD_SLOT:-}" ] || exec cargo "$@"
here=$(dirname "$0")
"$here/remote-build.sh" "$@"
rc=$?
[ $rc = 74 ] || exit $rc
echo "rcargo: buildbox unusable, cargo $1 queues for a local slot" >&2
REMOTE_SLOTS=0 exec "$here/locked.sh" build cargo "$@"
