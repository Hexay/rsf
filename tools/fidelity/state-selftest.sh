#!/bin/bash
# Director re-run self-test, no user: rsf-server + rsf-game --connect as the player run the state
# scenes, then tools/fidelity/state-vanilla.sh re-runs them on the same connection. Prints each
# pass's duration; exit 0 when both passes reach `done`.
#   tools/fidelity/state-selftest.sh [rsf-game.exe]
set -u
cd "$(dirname "$0")/../.." || exit 2
GAME=${1:-target-state/iter/rsf-game.exe}
SCENES=data/fidelity/state.toml
DIR=out/state/selftest
SIG=$(sed -nE 's/^signal_file = "(.*)"/\1/p' "$SCENES")
mkdir -p "$DIR"
rm -f "$SIG" "$SIG.rerun"
PIDS=()
trap 'for p in "${PIDS[@]}"; do kill "$p" 2>/dev/null; done' EXIT
"${RSF_SERVER:-target-state/release/rsf-server.exe}" +rsf.map out/m2-26139947/proceduralmap.1000.12345.289.map \
  +rsf.save out/m2-26139947/proceduralmap.1000.12345.289.sav +server.ip 127.0.0.1 +server.port 28015 \
  +rsf.auth dev +rsf.director "$SCENES" > "$DIR/server.log" 2>&1 &
PIDS+=("$!")
until grep -q "director: [0-9]* scenes" "$DIR/server.log" 2>/dev/null; do sleep 0.5; done
"$GAME" --connect 127.0.0.1:28015 --auth dev --fidelity "$SCENES" --shot-dir "$DIR/shots" > "$DIR/game.log" 2>&1 &
PIDS+=("$!")
t0=$(date +%s)
until grep -q '"event":"done"' "$SIG" 2>/dev/null; do
  [ $(( $(date +%s) - t0 )) -gt 600 ] && { echo "selftest: pass 1 no done in 600 s"; exit 1; }
  sleep 1
done
echo "selftest: pass 1 (join + start delay + scenes) $(( $(date +%s) - t0 ))s"
bash tools/fidelity/state-vanilla.sh "$SCENES" 300 | grep -E "done in|no done" || exit 1
grep -cE "director: rerun" "$DIR/server.log" | sed 's/^/selftest: reruns logged: /'
