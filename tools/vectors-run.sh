#!/bin/sh
# Trace-oracle capture (docs/net/PROBES.md § Vectors): one deterministic vanilla run
# (tools/determinism-run.sh) with a directed scenario (data/scenarios/$SYSTEM.txt) and vector probes
# (data/vector-probes/$SYSTEM.toml), then `vectors` → data/vectors/. Check ours: `task vectors`.
# usage (env): SYSTEM=electricity [OUT=out/vectors/$SYSTEM] [FRAMES=2600|auto] [PORT=29320]
#   [PROBES=data/vector-probes/$SYSTEM.toml] (turrets: electricity's, the IO probes cover them)
#   [VEC_OUT=data/vectors]
#   [SERVER_DIR=…/rust-builds/26139947-oracle] [CAP=24] [PER_SHAPE=2]
#   tools/locked.sh vanilla tools/vectors-run.sh   (from the checkout root; background it)
[ -n "$SYSTEM" ] || { echo "$0: SYSTEM=<name> required" >&2; exit 2; }
# FRAMES=auto: the scenario's `rsf.end` frame, else its last step + 64. Opt-in: world checks read
# these runs' det-end.sav and probe.jsonl, so a shorter run can change what they compare.
if [ "${FRAMES:-}" = auto ]; then
  FRAMES=$(awk '$1 ~ /^[0-9]+$/ { last = $1; if ($2 == "rsf.end") end = $1 } END { print (end != "" ? end : last + 64) }' "data/scenarios/$SYSTEM.txt")
  echo "vectors-run: FRAMES=auto → $FRAMES"
fi
out=${OUT:-out/vectors/$SYSTEM}
export OUT=$out FRAMES=${FRAMES:-2600} PORT=${PORT:-29320}
export SERVER_DIR=${SERVER_DIR:-/srv/agents/work/rust-builds/26139947-oracle}
export PROBES=${PROBES:-data/vector-probes/$SYSTEM.toml}
RSF_SCENARIO=$(realpath "data/scenarios/$SYSTEM.txt") || exit 2
export RSF_SCENARIO
[ -d "$SERVER_DIR" ] || cp -a --reflink=always /srv/agents/work/rust-builds/26139947 "$SERVER_DIR" || exit 1
sh tools/determinism-run.sh || exit 1
echo "--- scenario steps that failed"
grep -a 'rsf-tap\] scenario' "$out/server.log" | grep 'rsf\.[a-z]*: no\|: not \|Exception' | head -n 20
cargo run -q --release -p rsf-vectors --bin vectors -- "$out/probe.jsonl" --out "${VEC_OUT:-data/vectors}" \
  --cap "${CAP:-24}" --per-shape "${PER_SHAPE:-2}" | tail -n 80
