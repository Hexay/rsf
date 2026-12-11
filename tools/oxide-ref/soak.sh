#!/usr/bin/env bash
# Reference run of our plugin soak (docs/server/PLUGINS-SOAK.md) on vanilla 26139947 + Oxide (build.sh):
# same plugin set (load.json `ok` + transitive `// Requires:`), world (bigmap 2026/2000 save), grants,
# bots (3 auto + scripted passes of data/plugins/soak.txt, ids 10-11) and length. Loopback auth and the
# server come from tools/tap-run.sh. Output in $RUN: report.md/json (oxide-report.py), hook-counts.tsv
# ($RSF_HOOK_COUNTS, patches/Oxide.Core.hook-counts.patch), outbound.txt (non-loopback sockets of the
# server and Oxide.Compiler), server/bot logs.
#   tools/oxide-ref/soak.sh     env: LOAD PLUGINS RSF_PLUGIN_DEPS CLIENT SOAK_SECONDS PORT RUN
set -euo pipefail
T=$(cd "$(dirname "$0")" && pwd)
ROOT=$(cd "$T/../.." && pwd)
cd "$ROOT"
O=out/oxide-ref
SERVER=$ROOT/$O/26139947
LOAD=${LOAD:-out/plugins19/load500/load.json}
PLUGINS=${PLUGINS:-out/plugins20/top100}
CLIENT=${CLIENT:-out/plugins36/bin/rsf-client}
SECS=${SOAK_SECONDS:-240}
PORT=${PORT:-28975}
RUN=$ROOT/${RUN:-$O/run1}
PW=oxide-ref
MAP=out/m2-26139947-2000/proceduralmap.2000.2026.289.map
SAVE=out/m2-26139947-2000/proceduralmap.2000.2026.289.sav
RALLIES=out/botfarm/rallies-proceduralmap.2000.2026.289.json
SURFACE=data/surface/26139947/surface.json
COVERAGE=out/botfarm/coverage.json
BOT_ID=76561190000000000
IDS=$(for i in 0 1 2 10 11; do echo $((BOT_ID + i)); done | paste -sd,)

say() { printf '%s %s\n' "$(date +%T)" "$*"; }
die() { say "FAILED: $*"; exit 1; }
[ -x "$CLIENT" ] || die "no rsf-client at $CLIENT"
# rsf-client needs libsteam_api.so (RUNPATH $ORIGIN); take cargo's copy instead of writing beside $CLIENT.
STEAM_LIB=${STEAM_LIB:-$(ls -t "$ROOT"/target/*/build/steamworks-sys-*/out/libsteam_api.so \
  "$(realpath out/..)"/target/*/build/steamworks-sys-*/out/libsteam_api.so 2>/dev/null | head -1 || true)}
[ -f "$STEAM_LIB" ] || die "no libsteam_api.so (set STEAM_LIB)"
export LD_LIBRARY_PATH=$(dirname "$STEAM_LIB")${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}
! ldd "$CLIENT" | grep "not found" >/dev/null || die "$CLIENT: $(ldd "$CLIENT" | grep "not found" | head -1)"
[ -x "$SERVER/RustDedicated" ] || die "no install at $SERVER (tools/oxide-ref/build.sh)"

# requires <plugin.cs>: its `// Requires:` closure (plugin-load/deps.rs), from its dir then $RSF_PLUGIN_DEPS.
requires() {
  local top=$1 f n p d found=() queue=("$1")
  local dirs=("$(dirname "$top")")
  IFS=: read -r -a extra <<<"${RSF_PLUGIN_DEPS:-}"
  dirs+=("${extra[@]}")
  while [ ${#queue[@]} -gt 0 ]; do
    f=${queue[-1]}; unset 'queue[-1]'
    while read -r n; do
      p=
      for d in "${dirs[@]}"; do [ -n "$d" ] && [ -f "$d/$n.cs" ] && { p=$d/$n.cs; break; }; done
      [ -n "$p" ] && [ "$p" != "$top" ] && ! printf '%s\n' "${found[@]}" | grep -xF "$p" >/dev/null && { found+=("$p"); queue+=("$p"); }
    done < <(sed -e 's/^\xef\xbb\xbf//' -e 's/\r$//' "$f" | sed -n 's,^[[:space:]]*//[[:space:]]*Requires:[[:space:]]*,,p' \
      | sed -e 's/[[:space:]]*$//' -e 's/\.cs$//' | grep -v '^$' || true)
  done
  [ ${#found[@]} -eq 0 ] || printf '%s\n' "${found[@]}"
}

server_pids() {
  local exe p
  for exe in "$SERVER/RustDedicated" "$SERVER/Oxide.Compiler"; do
    exe=$(realpath "$exe")
    for p in /proc/[0-9]*; do [ "$(readlink "$p/exe" 2>/dev/null)" = "$exe" ] && echo "${p#/proc/}"; done
  done
}

rcon() { node "$T/rcon.mjs" $((PORT + 1)) "$PW" "$@" >>"$RUN/rcon.log" 2>&1; }

bot() { # name seconds extra-args...
  local name=$1 secs=$2; shift 2
  local cov=(); [ -f "$COVERAGE" ] && cov=(--coverage "$COVERAGE")
  mkdir -p "$RUN/bots-$name"
  "$CLIENT" bot --server "127.0.0.1:$PORT" --auth loopback --seed 1 --duration "$secs" --surface "$SURFACE" \
    --map "$MAP" --rallies "$RALLIES" --out "$RUN/bots-$name" "${cov[@]}" "$@" >"$RUN/bots-$name.log" 2>&1
}

[ -z "$(server_pids)" ] || die "a server from $SERVER already runs: $(server_pids)"
rm -rf "$RUN" "$SERVER/oxide" && mkdir -p "$RUN" "$SERVER/oxide/plugins"
names=()
while read -r name; do
  f=$PLUGINS/$name.cs
  [ -f "$f" ] || continue
  cp "$f" "$SERVER/oxide/plugins/"
  while read -r dep; do [ -n "$dep" ] && cp "$dep" "$SERVER/oxide/plugins/"; done < <(requires "$f")
  names+=("$name")
done < <(jq -r '.plugins[] | select(.status == "ok") | .name' "$LOAD")
printf '%s\n' "${names[@]}" >"$RUN/plugins.txt"
say "staged ${#names[@]} plugins ($(ls "$SERVER/oxide/plugins" | wc -l) files)"

export RSF_HOOK_COUNTS=$RUN/hook-counts.tsv
SERVER_DIR=$SERVER SEED=2026 SIZE=2000 SAVE=$SAVE IDENTITY=oxide-ref PORT=$PORT LOOPBACK_AUTH=1 RELAY=0 \
  RCON_PASSWORD=$PW MODERATORS=$IDS CAPTURE_SECONDS=$((SECS + 1800)) TIMEOUT=$((SECS + 1800)) MAX_MB=64 \
  STOP_FILE=$RUN/stop.flag OUT=$RUN/tap TAP_BIN=$O/tap-bin tools/tap-run.sh >"$RUN/tap-run.log" 2>&1 &
tap=$!
log=$RUN/tap/server.log

# Outbound watch: every non-loopback TCP/UDP socket of the server or the compiler, sampled every 5 s.
(
  while kill -0 "$tap" 2>/dev/null; do
    for p in $(server_pids); do
      ss -tunpH 2>/dev/null | grep "pid=$p," | grep -v -E '127\.0\.0\.1:[0-9]+ +(127\.0\.0\.1|0\.0\.0\.0|\*):' \
        | sed "s/^/$(date +%T) pid $p: /" || true
    done
    sleep 5
  done
) >"$RUN/outbound-raw.txt" &

deadline=$((SECONDS + 900))
until grep -q "Server startup complete" "$log" 2>/dev/null; do
  kill -0 "$tap" 2>/dev/null || die "tap-run exited during boot (see $RUN/tap-run.log)"
  [ $SECONDS -lt $deadline ] || die "boot timeout"
  sleep 2
done
loaded() { cat "$SERVER"/oxide/logs/oxide_*.txt 2>/dev/null | grep -c "\[Info\] Loaded plugin " || true; }
t0=$SECONDS
until [ "$(loaded)" -ge "${#names[@]}" ] || [ $((SECONDS - t0)) -gt 150 ]; do sleep 2; done
sleep 10
say "server up; $(loaded) plugins loaded; pids $(server_pids | paste -sd' ')"
grants=(); for id in ${IDS//,/ }; do grants+=("oxide.grant user $id *"); done
rcon "${grants[@]}" || die "rcon grants failed (see $RUN/rcon.log)"
[ "$(grep -c "Player '.*' granted\|granted permission\|Granted" "$RUN/rcon.log")" -gt 0 ] || say "WARNING: no grant confirmation in rcon.log"

start=$SECONDS
bot auto "$SECS" --bots 3 --scenario auto &
auto=$!
pass=0
while [ $((SECONDS - start + 20)) -lt "$SECS" ]; do
  pass=$((pass + 1))
  t0=$SECONDS
  bot "script-$pass" $((SECS - (SECONDS - start))) --bots 2 --id-base 10 --script data/plugins/soak.txt || true
  [ $((SECONDS - t0)) -ge 5 ] || { say "scripted pass $pass ended in <5 s; see $RUN/bots-script-$pass.log"; break; }
done
wait "$auto" || true
say "bots done ($pass scripted passes)"

# Graceful stop as the soak's SIGINT: OnServerShutdown, every plugin's Unload, final hook-count dump.
rcon "quit"
t0=$SECONDS
while kill -0 "$tap" 2>/dev/null && [ $((SECONDS - t0)) -lt 180 ]; do sleep 2; done
if kill -0 "$tap" 2>/dev/null; then touch "$RUN/stop.flag"; kill "$tap"; wait "$tap" || true; fi
wait || true
[ -z "$(server_pids)" ] || say "WARNING: still running: $(server_pids)"

cp -r "$SERVER/oxide/logs" "$RUN/oxide-logs"
grep -v "Steam\|steam" "$RUN/outbound-raw.txt" | sort -u -k2 >"$RUN/outbound.txt" || true
grep -h "\[rsf\] outbound" "$RUN"/oxide-logs/*.txt >"$RUN/refused.txt" || true
python3 -I "$T/oxide-report.py" "$RUN/oxide-logs" "$log" "$RUN" "$RUN/plugins.txt"
say "refused HTTP: $(wc -l <"$RUN/refused.txt"); outbound socket lines: $(wc -l <"$RUN/outbound-raw.txt");" \
  "hook counts: $(wc -l <"$RUN/hook-counts.tsv" 2>/dev/null || echo 0) hooks; out: $RUN"
