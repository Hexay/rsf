#!/bin/bash
# One det scenario (docs/net/replay/DET.md): tools/determinism-run.sh with the corpus settings
# (boundary end save, draw census, invoke list, spawn log), the console SCENARIO and optional bots
# whose input InputLock records (det-input.bin), plus det-meta.json for `replay regress pin-det`.
# usage (env, from the checkout root, backgrounded):
#   OUT=out/det/scen/<name> SCENARIO=<steps.txt> [BOTS="<script> …"] [FRAMES=4800] [DET_SEED=1]
#   [SAVE=out/det/world/proceduralmap.2000.2026.289.sav SEED=2026 SIZE=2000] [SERVER_DIR=…] [TAP_BIN=…]
#   [PROBES=<probes.toml> [PROBE_BOOT=1] [RSF_PROBE_TO=<det frame>]] [CLIENT=target/sim/rsf-client]
#   [INPUT=<det-input.bin> HOLDERS=<n>] [CONVARS="+<convar> <v> …" (both sides: det-meta.json → the entry's
#   replay.server; the quiet tier's are data/det/quiet.convars)] tools/locked.sh vanilla tools/det-record.sh
# Bot k (0-based) is SteamID 76561190000000000 + 1000k, an owner on both sides.
# INPUT re-runs a recording's input (InputLock replay) on n idle holder bots in place of BOTS: n = the
# recording's bot count (its entry's `moderators`).
set -u
die() { echo "det-record: $*" >&2; exit 2; }
[ -n "${OUT:-}" ] && [ -n "${SCENARIO:-}" ] || die "OUT and SCENARIO required"
[ -e "$OUT" ] && die "$OUT exists"
export SAVE=${SAVE:-out/det/world/proceduralmap.2000.2026.289.sav} SEED=${SEED:-2026} SIZE=${SIZE:-2000}
export FRAMES=${FRAMES:-4800} DET_SEED=${DET_SEED:-1} DT=${DT:-0.03125}
export SERVER_DIR=${SERVER_DIR:-/srv/agents/work/rust-builds/26139947-det}
# every UnityEngine.Random caller: boot pins need each site vanilla draws from
export RSF_TAP_RAND_SITES='*'
export RSF_DET_ENDSAVE=boundary RSF_DET_RANDLOG=1 RSF_DET_INVOKES=0-$FRAMES RSF_DET_SPAWNS=$FRAMES
export RSF_SCENARIO=$(realpath "$SCENARIO") || die "no scenario $SCENARIO"
CONVARS=$(echo ${CONVARS:-})
[[ "$CONVARS" != *[\"\\]* ]] || die "CONVARS: no quotes or backslashes"
# vanilla only: no live map upload, so Approved's levelUrl is "" as ours' (MapUploader.UploadMap)
export SERVER_ARGS="+server.autouploadmap false +server.autouploadmapimages false $CONVARS"
base=76561190000000000
bots=(${BOTS:-})
input=record
if [ -n "${INPUT:-}" ]; then
  [ -z "${BOTS:-}" ] || die "INPUT replays a recording: HOLDERS, not BOTS"
  input=replay:$(realpath "$INPUT") || die "no input $INPUT"
  # beside OUT: tap-run recreates OUT
  hold=$OUT.holder.txt
  mkdir -p "$(dirname "$OUT")" && echo 'wait 100000000' >"$hold" || exit 1
  for ((k = 0; k < ${HOLDERS:-0}; k++)); do bots+=("$hold"); done
fi
owners=()
for k in "${!bots[@]}"; do owners+=($((base + 1000 * k))); done
if [ ${#bots[@]} -gt 0 ]; then
  # bots need live pacing; the recording replays bit-identically at full speed (research/det-handover.md)
  export LOOPBACK_AUTH=1 OWNERS=$(IFS=,; echo "${owners[*]}") RSF_DET_INPUT=$input FPS=32
fi
if [ -n "${PROBES:-}" ]; then
  # the disk is shared with every build: a probe run may take its cap (RSF_PROBE_MAX_MB) and still leave 150 GB
  export RSF_PROBE_MAX_MB=${RSF_PROBE_MAX_MB:-1024}
  # PROBE_BOOT=1 records the boot too: once per (install, map, save) as the shared boot reference
  [ "${PROBE_BOOT:-}" = 1 ] || export RSF_PROBE_FROM=start
  free=$(df -BG --output=avail out | tail -n 1 | tr -dc 0-9)
  [ "$free" -ge $((150 + RSF_PROBE_MAX_MB / 1024)) ] || die "$free GB free < 150 + the probe cap; clear old probe runs (tools/rm-out.sh)"
fi
mkdir -p "$OUT" || exit 1
# one run per install: the vanilla lock has 2 slots; a second run here would hijack the first's tap and port
exec 8>"$SERVER_DIR/.det-record.lock"
flock -n 8 || die "$SERVER_DIR is in use by another det-record"
# everything that can die goes before vanilla starts
if [ ${#bots[@]} -gt 0 ]; then
  client=$(realpath "${CLIENT:-target/sim/rsf-client}") || die "no client"
  map=$(realpath "${SAVE%.sav}.map") || die "no map beside $SAVE"
fi
PORT=${PORT:-$(tools/det-port.sh "$SERVER_DIR")} || die "no free port block"
export PORT
# its own process group, so a die below takes RustDedicated with it (orphans ran ~40 min, 2026-12-10)
OUT=$OUT setsid sh tools/determinism-run.sh 8>&- &
run=$!
trap 'kill -- -$run 2>/dev/null' EXIT
pids=()
if [ ${#bots[@]} -gt 0 ]; then
  live=$SERVER_DIR/HarmonyMods/rsf-tap/det.jsonl
  until grep -qs '"start"' "$live" || ! kill -0 $run 2>/dev/null; do sleep 1; done
  kill -0 $run 2>/dev/null || { wait $run; die "vanilla ended before its start frame ($OUT.log)"; }
  mkdir -p "$OUT/bots"
  for k in "${!bots[@]}"; do
    "$client" bot --server 127.0.0.1:$PORT --auth loopback --bots 1 --id-base $((1000 * k)) --duration 100000 \
      --map "$map" --script "${bots[$k]}" --out "$OUT/bots" >"$OUT/bots/bot$k.log" 2>&1 &
    pids+=($!)
    sleep 4
  done
fi
wait $run
rc=$?
for p in "${pids[@]}"; do kill $p 2>/dev/null; wait $p 2>/dev/null; done
# after the run: tap-run recreates OUT
cp "$SCENARIO" "$OUT/scenario.txt"
[ -n "${PROBES:-}" ] && cp "$PROBES" "$OUT/probes.toml"
# navmesh: "none" when vanilla had no default navmesh at the start frame (tap DetNav.SaveCache), else the save's cache
nav=cache
grep -qs '\[rsf-det\] boot.navmesh none' "$OUT/server.log" && nav=none
# rand_sites: "*" when RandTap patched every UnityEngine.Random caller (pin-det refuses anything else)
sites=curated
grep -aqs '\[rsf-tap\] rand \*:' "$OUT/server.log" && sites='*'
printf '{"frames":%d,"seed":%d,"dt":%s,"endsave":"boundary","owners":[%s],"convars":"%s","navmesh":"%s","rand_sites":"%s"}\n' \
  "$FRAMES" "$DET_SEED" "$DT" "$(IFS=,; echo "${owners[*]:-}")" "$CONVARS" "$nav" "$sites" >"$OUT/det-meta.json"
[ -s "$OUT/det-end.sav" ] || { echo "det-record: no det-end.sav (rc=$rc)"; exit 1; }
echo "det-record: $OUT rc=$rc"
exit $rc
