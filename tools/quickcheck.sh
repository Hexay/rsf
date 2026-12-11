#!/usr/bin/env bash
# Prepush's fast checks with no build or gate lock: trailers, clampcheck, porttags lint/pins/tests, then the gate's
# level-1 clippy + floatcast on the touched packages (`tools/prepush.sh --pre`). Run it while iterating; ship.sh runs
# it before anything that waits.
# usage: tools/quickcheck.sh [--all]
exec "$(dirname "$0")/prepush.sh" --pre "$@"
