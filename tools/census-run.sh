#!/usr/bin/env bash
# One long vanilla census session (tools/rsre/README.md § census): a warm `botfarm repro` vanilla
# with RSF_TAP_CENSUS=1, cycling every bot template, data/repro scripts and data/census scripts
# (events, all deployables) for MINUTES, then census.json -> out/census/<build>.raw.json.
# Prints the server's CPU seconds and peak RSS per window: CENSUS=0 runs the same windows without the counter.
# PROBES=<toml>: vector probes armed in the first window, windows not replayed (docs/net/PASSIVE-CAPTURE.md § Queue probes).
# MAX_MB: stop before a window once the server's probe.jsonl holds more (the run dir also gets a copy of each window).
# usage (env, all optional): SERVER_DIR=<install clone> PORT=29240 MINUTES=60 BOTS=2 CENSUS=1 PROBES=
#   BIN=target/sim (botfarm, replay, rsf-client) CENSUS_RUN=census
# Run from the checkout root, in the background, under `tools/locked.sh vanilla`.
set -u
build=$(basename "${SERVER_DIR:?SERVER_DIR=<install clone>}" | cut -d- -f1)
port=${PORT:-29240}
minutes=${MINUTES:-60}
bin=${BIN:-target/sim}
probes=${PROBES:-}
unset PROBES # tap-run would inherit it and arm at boot (PASSIVE-CAPTURE.md § Gotchas)
export BOTFARM_REPRO_RUN=${CENSUS_RUN:-census} RSF_TAP_CENSUS=${CENSUS:-1}
exe=$(realpath "$SERVER_DIR/RustDedicated")
tck=$(getconf CLK_TCK)
server() {
  local p
  for p in /proc/[0-9]*; do
    [ "$(readlink "$p/exe" 2>/dev/null)" = "$exe" ] && { echo "$p"; return; }
  done
}
cpu() {
  local p
  p=$(server)
  [ -n "$p" ] && awk -v t="$tck" '{printf "%.1f", ($14 + $15) / t}' "$p/stat" || echo 0
}
rss() {
  local p
  p=$(server)
  [ -n "$p" ] && awk '/^Vm(HWM|RSS)/ {printf "%s %d MB ", $1, $2 / 1024}' "$p/status"
}
records_mb() {
  local f=$SERVER_DIR/HarmonyMods/rsf-tap/probe.jsonl
  [ -f "$f" ] && echo $(($(stat -c %s "$f") / 1048576)) || echo 0
}
run_dir=out/botfarm/$BOTFARM_REPRO_RUN
scripts=$run_dir/scripts
mkdir -p "$scripts" out/census
for t in box_loot lock_box try_lock craft melee shoot duel_revive sleep loot_sleeper deploy_pickup siege mutate; do
  echo "template $t" >"$scripts/t-$t.txt"
done
list=(data/census/deployables.txt data/census/events.txt "$scripts"/t-*.txt data/repro/herd.txt data/repro/relations.txt data/repro/drops.txt)

"$bin/botfarm" repro up --bots "${BOTS:-2}" --server-dir "$SERVER_DIR" --port "$port" --bin-dir "$bin" --tap-mb 8192 ||
  { echo "census: repro up failed" >&2; exit 1; }
end=$(($(date +%s) + 60 * minutes))
i=0
while [ "$(date +%s)" -lt "$end" ]; do
  s=${list[$((i % ${#list[@]}))]}
  # Events every fourth window after the first pass, so the long ones recur.
  [ $i -ge ${#list[@]} ] && [ $((i % 4)) = 0 ] && s=data/census/events.txt
  if [ -n "${MAX_MB:-}" ] && [ "$(records_mb)" -gt "$MAX_MB" ]; then
    echo "census: probe.jsonl over MAX_MB=$MAX_MB, stopping before run $i"
    break
  fi
  echo "census: run $i $s"
  c0=$(cpu) t0=$(date +%s)
  # PROBES: armed after load (never at boot: docs/net/PASSIVE-CAPTURE.md § Gotchas), kept by later runs
  "$bin/botfarm" repro run "$s" --reset --duration 300 ${probes:+--no-replay $([ $i = 0 ] && echo --probes "$probes")} >"$run_dir/run-$i.log" 2>&1
  tail -n 3 "$run_dir/run-$i.log"
  echo "census: cpu $i $(awk -v a="$c0" -v b="$(cpu)" 'BEGIN {printf "%.1f", b - a}') s over $(($(date +%s) - t0)) s, $(rss)"
  i=$((i + 1))
  [ -n "$(server)" ] || { echo "census: the server is gone, stopping after run $((i - 1))"; break; }
done
# The r<n> slices start at each window's mark and `down` deletes the rest: records between arming and r1's mark.
if [ -n "$probes" ]; then
  for f in "$SERVER_DIR/HarmonyMods/rsf-tap/probe.jsonl" "$run_dir/vanilla/probe.jsonl"; do
    [ -f "$f" ] && cp --reflink=auto "$f" "$run_dir/probe-all.jsonl" && break
  done
fi
"$bin/botfarm" repro down
[ "$RSF_TAP_CENSUS" = 1 ] || exit 0
census=$(ls -t "$run_dir"/vanilla/census.json 2>/dev/null | head -n 1)
[ -n "$census" ] || { echo "census: no census.json under $run_dir/vanilla" >&2; exit 1; }
cp "$census" "out/census/$build.raw.json"
echo "census: $i windows -> out/census/$build.raw.json"
