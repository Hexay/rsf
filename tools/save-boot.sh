#!/bin/sh
# Save-then-boot vector capture (docs/net/PROBES.md § Vectors): vanilla runs a repro script and saves,
# then boots that save with other probes armed, so each Load, InitLoad and PreServerLoad runs on what the script built.
# usage (env): RUN=<repro run name> SERVER_DIR=<clone> PORT=<port> OUT=<dir>
#   [SCRIPT=data/repro/save-boot.txt] [WORLD=bigmap] LIVE=<probes.toml> LOAD=<probes.toml>
#   tools/locked.sh vanilla tools/save-boot.sh   (from the checkout root, botfarm built; background it)
# Outputs: $OUT/live.jsonl, $OUT/load.jsonl (probe records), $OUT/world.sav + .map (what the second boot loaded).
set -u
: "${RUN:?}" "${SERVER_DIR:?}" "${PORT:?}" "${OUT:?}" "${LIVE:?}" "${LOAD:?}"
export BOTFARM_REPRO_RUN=$RUN
script=${SCRIPT:-data/repro/save-boot.txt}
bot=target/sim/botfarm
dir=out/botfarm/$RUN
mkdir -p "$OUT"
die() { echo "save-boot: $1" >&2; $bot repro down >/dev/null 2>&1; exit 1; }
[ "$(awk '/MemAvailable/ { print int($2 / 1048576) }' /proc/meminfo)" -ge 12 ] || die "under 12 GB available"
[ -d "$SERVER_DIR" ] || cp -a --reflink=always /srv/agents/work/rust-builds/26139947 "$SERVER_DIR" || die "no clone"

$bot repro up --world "${WORLD:-bigmap}" --server-dir "$SERVER_DIR" --port "$PORT" >"$OUT/up.log" 2>&1 || die "first boot: $OUT/up.log"
$bot repro run "$script" --no-replay --probes "$LIVE" >"$OUT/run.log" 2>&1
r=$(ls -td "$dir"/r[0-9]* | head -n 1)
[ -s "$r/window.end.sav" ] || die "no end save in $r"
cp "$r/probe.jsonl" "$OUT/live.jsonl" || die "no live records in $r"
$bot repro down >"$OUT/down.log" 2>&1
map=$(find "$dir" "$r" -name '*.map' -newer "$OUT/up.log" | head -n 1)
[ -n "$map" ] || map=$(find "$SERVER_DIR/server" -name '*.map' | head -n 1)
[ -n "$map" ] || die "no .map"
base=$OUT/$(basename "$map" .map)
cp "$r/window.end.sav" "$base.sav" && cp "$map" "$base.map" || die "copy"

$bot repro up --world "${WORLD:-bigmap}" --save "$base.sav" --probes "$LOAD" --server-dir "$SERVER_DIR" --port "$PORT" >"$OUT/up2.log" 2>&1 || die "second boot: $OUT/up2.log"
$bot repro down >>"$OUT/down.log" 2>&1
load=$(find "$dir" -name 'probe.jsonl' -newer "$OUT/down.log" -size +0 | head -n 1)
[ -n "$load" ] || load=$(find "$dir" -name 'probe.jsonl' -newer "$base.map" -size +0 | head -n 1)
cp "$load" "$OUT/load.jsonl" || die "no load records"
echo "save-boot: $(wc -l <"$OUT/live.jsonl") live, $(wc -l <"$OUT/load.jsonl") load records in $OUT"
