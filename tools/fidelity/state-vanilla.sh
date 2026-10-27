#!/bin/bash
# One vanilla state pass on the already-connected client, no restart or reconnect: asks the
# director (rsf-server +rsf.director data/fidelity/state.toml) to re-run, waits for its `done`,
# and lists the dumps the attached tracer/gputap wrote (docs/client/STATE-DUMP.md).
#   tools/fidelity/state-vanilla.sh [scenes.toml] [timeout-s]
set -u
cd "$(dirname "$0")/../.." || exit 2
SCENES=${1:-data/fidelity/state.toml}
TIMEOUT=${2:-300}
SIG=$(sed -nE 's/^signal_file = "(.*)"/\1/p' "$SCENES")
[ -n "$SIG" ] || { echo "no signal_file in $SCENES"; exit 2; }
before=$(grep -c '"event":"done"' "$SIG" 2>/dev/null || echo 0)
started=$(date +%s)
touch "$SIG.rerun"
echo "state-vanilla: re-run requested ($SIG.rerun)"
until [ "$(grep -c '"event":"done"' "$SIG" 2>/dev/null || echo 0)" -gt "$before" ]; do
  [ $(( $(date +%s) - started )) -ge "$TIMEOUT" ] && { echo "state-vanilla: no done within ${TIMEOUT}s (server running? client awake?)"; exit 1; }
  sleep 1
done
echo "state-vanilla: done in $(( $(date +%s) - started ))s"
find out/state -newermt "@$started" -name '*.json' ! -name '*.meta.json' 2>/dev/null | sort
