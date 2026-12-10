#!/bin/sh
# One deterministic vanilla run (tap mod RSF_DETERMINISM mode): boots SAVE on the frame clock,
# runs FRAMES frames after start, saves, stops. Outputs in OUT: det.jsonl (per-frame Random state +
# entity hash), det-end.sav, rand.jsonl, server.log. See research/determinism-spike.md.
# PASSIVE=1: the same logging and end save on vanilla's own clock and RNG (the baseline).
# Diagnostics, passed through as env: RSF_DET_RANDLOG=1 (det-rand.jsonl draw census),
# RSF_DET_INVOKES=<f0>-<f1> (det-invokes.txt), RSF_DET_DUMP=1 (det-ents-<f>.txt),
# RSF_DET_START_SAVE=1 (det-start.sav), RSF_DET_INVOKEREG=1 (det-invokereg.txt), RSF_DET_NORMALIZE=0
# (no InvokeOrder/SpawnOrder at start), RSF_DET_ISOLATE=<types>|none (RandIsolate),
# RSF_DET_INPUT=record|replay:<det-input.bin> (InputLock: frame-locked client input),
# RSF_DET_STACK=<f0>-<f1> (det-stack.txt: who spawned each entity), RSF_DET_SPAWNS=<last frame>
# (det-spawns.jsonl: boot + frames' net-id takes, spawns and kills; `replay spawndiff`).
# Navmesh: NAVCACHE=0 (build, don't load <save>.navmesh), RSF_DET_NAVDEFER=0 (one tile at a time, as
# vanilla); RSF_DET_OFF=clock,queues,nav,hash drops det parts for cost bisection only (not
# deterministic). Costs: research/determinism-spike.md § Cost.
# usage (env): OUT=<dir> [DET_SEED=1] [DT=0.03125] [FRAMES=9600] [FPS=0 (vanilla's 256)] [HASH_EVERY=32]
#   [SERVER_DIR=…26139947-determinism] [SAVE=out/m2-26139947/proceduralmap.1000.12345.289.sav]
#   [PORT=SERVER_DIR's block (tools/det-port.sh)] [RELAY=0] [LOOPBACK_AUTH OWNERS RCON_PASSWORD: as tap-run.sh]
#   tools/locked.sh vanilla tools/determinism-run.sh   (from the checkout root; background it)
# The run's log is $OUT.log (tap-run's output; beside OUT, which tap-run recreates): this script owns it.
[ -n "$OUT" ] || { echo "$0: OUT=<dir> required" >&2; exit 2; }
export SERVER_DIR=${SERVER_DIR:-/srv/agents/work/rust-builds/26139947-determinism}
PORT=${PORT:-$(tools/det-port.sh "$SERVER_DIR")} || exit 2
export SAVE=${SAVE:-out/m2-26139947/proceduralmap.1000.12345.289.sav} SEED=${SEED:-12345} SIZE=${SIZE:-1000}
export TAP_BIN=${TAP_BIN:-out/tap-bin/determinism}
export PORT RELAY=${RELAY:-0} CAPTURE_SECONDS=1000000 TIMEOUT=${TIMEOUT:-7200} IDENTITY=rsf-det
export RSF_DETERMINISM=${DET_SEED:-1} RSF_DET_DT=${DT:-0.03125} RSF_DET_FRAMES=${FRAMES:-9600}
export RSF_DET_FPS=${FPS:-0} RSF_DET_HASH_EVERY=${HASH_EVERY:-32} RSF_DET_PASSIVE=${PASSIVE:-0}
mkdir -p "$OUT" || exit 1
t0=$(date +%s)
sh tools/tap-run.sh >"$OUT.log" 2>&1
rc=$?
echo "determinism-run: rc=$rc wall=$(($(date +%s) - t0))s $(cat "$OUT/det-done.json" 2>/dev/null || echo 'no det-done.json')"
exit $rc
