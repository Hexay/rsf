#!/bin/bash
# Vanilla RenderDoc session in one command (docs/client/FIDELITY.md § Vanilla session):
# rsf-server + director -> RenderDoc trigger -> [user: RustClient.exe under RenderDoc, connect] ->
# one capture per scene and tier (later tiers: user's F1 switch, then a director re-run on the same
# client) -> our side on the same scenes (--dump-passes) -> export -> fidelity passes -> runtime
# values -> SUMMARY.md per tier. Leaves no server running; restores the client's client.cfg.
#
#   tools/fidelity/rdc/vanilla-session.sh [--tiers tier1[,tier2...] | --scenes FILE] [--run DIR]
#     [--port N] [--fov DEG] [--hold-ms MS] [--switch-s S] [--target DIR] [--keep-rdc]
#     [--skip-vanilla] [--skip-ours] [--stand-in] [--replay] [--dump-state]
#
# --tiers: data/fidelity/<tier>.toml each (default tier1); client convars = that file's preset in
#   presets.toml (`fidelity client-args`). One tier: outputs in <run>/; several: <run>/<tier>/.
# --switch-s: time the user gets to type the next tier's F1 lines (default 120; Enter = go now).
# --stand-in: rsf-game under renderdoccmd plays the vanilla client (pipeline dry run, no user).
# --skip-vanilla / --skip-ours reuse an earlier --run's captures / dump (re-processing only).
# --replay: our side renders offline from the captures' inputs (rsf-game --replay-capture) into
#   <run>/ours-replay, diffs in export/<scene>/passdiff-replay (FIDELITY.md § Capture replay).
# --dump-state: our render steps also write out/state/<build>/<run name>/rsf/<scene>.json
#   (docs/client/STATE-DUMP.md).
set -u
cd "$(dirname "$0")/../../.." || exit 2
BASE=out/fidelity/vanilla-$(date +%Y%m%d-%H%M)
TIERS="" SCENES="" PORT=28015 TARGET=target-capture
# Holds after each capture: a RenderDoc capture freezes the real client for many seconds.
HOLD_MS=20000
SWITCH_S=120
FOV="" KEEP_RDC=0 SKIP_VANILLA=0 SKIP_OURS=0 STAND_IN=0 REPLAY=0 DUMP_STATE=0
while [ $# -gt 0 ]; do
  case $1 in
    --run) BASE=$2; shift ;;
    --tiers) TIERS=$2; shift ;;
    --scenes) SCENES=$2; shift ;;
    --port) PORT=$2; shift ;;
    --fov) FOV=$2; shift ;;
    --hold-ms) HOLD_MS=$2; shift ;;
    --switch-s) SWITCH_S=$2; shift ;;
    --target) TARGET=$2; shift ;;
    --keep-rdc) KEEP_RDC=1 ;;
    --skip-vanilla) SKIP_VANILLA=1 ;;
    --skip-ours) SKIP_OURS=1 ;;
    --stand-in) STAND_IN=1 ;;
    --replay) REPLAY=1 ;;
    --dump-state) DUMP_STATE=1 ;;
    *) echo "unknown option $1"; exit 2 ;;
  esac
  shift
done
[ -n "$TIERS" ] && [ -n "$SCENES" ] && { echo "--tiers and --scenes exclude each other"; exit 2; }
SCENE_FILES=() RUN_DIRS=()
if [ -n "$SCENES" ]; then
  SCENE_FILES=("$SCENES")
else
  IFS=, read -ra tiers <<< "${TIERS:-tier1}"
  for t in "${tiers[@]}"; do SCENE_FILES+=("data/fidelity/$t.toml"); done
fi
if [ ${#SCENE_FILES[@]} -eq 1 ]; then
  RUN_DIRS=("$BASE")
else
  for f in "${SCENE_FILES[@]}"; do RUN_DIRS+=("$BASE/$(basename "$f" .toml)"); done
fi
SIG=$BASE/signal.jsonl
# The vanilla server's scene file: each tier's scenes.toml is copied here before its run.
DIRECTOR=$BASE/director.toml
CLIENT_LOG=$BASE/client-output_log.txt
RUST_DIR="C:/Program Files (x86)/Steam/steamapps/common/Rust"
CLIENT_CFG=$RUST_DIR/cfg/client.cfg
BUILD=$(grep -E '"buildid"' "$RUST_DIR/../../appmanifest_252490.acf" 2>/dev/null | tr -dc 0-9)
RDOC_DIR="${RENDERDOC_DIR:-/c/Program Files/RenderDoc}"
MAP=out/m2-26139947/proceduralmap.1000.12345.289.map
SAVE=out/m2-26139947/proceduralmap.1000.12345.289.sav
BIN=$TARGET/iter
SERVER=$TARGET/release/rsf-server.exe
# Full draw dumps are ~0.3 GB each (textures with mips, targets): few; constants-only for the rest,
# plus every post/SSAO/bloom draw (consts-blit) and their smaller targets (bloom pyramid).
EXPORT_DRAWS=top:3,instanced:3,consts-instanced:24,consts:400,consts-blit:256
EXPORT_TARGETS=main+smaller
JOIN_TIMEOUT=1800
PIDS=()
RUN="" NSCENES=0 STATE_ARGS=()

say() { printf '\n\033[1;36m==> %s\033[0m\n' "$*"; }
die() { printf '\n\033[1;31mvanilla-session: %s\033[0m\n' "$*"; exit 1; }
cleanup() { for p in "${PIDS[@]}"; do kill "$p" 2>/dev/null; done; }
trap cleanup EXIT
trap 'exit 130' INT TERM
source tools/fidelity/rdc/session-process.sh

# Polls until grep -E "$2" matches file $1, at most $3 s; fails if pid $4 (optional) exits first.
wait_for() {
  local t=0
  until grep -qE "$2" "$1" 2>/dev/null; do
    [ -n "${4:-}" ] && ! kill -0 "$4" 2>/dev/null && return 2
    [ "$t" -ge "$3" ] && return 1
    sleep 1; t=$((t + 1))
  done
}

preflight() {
  local server=$SERVER
  [ "$SKIP_VANILLA" = 1 ] && { [ "$SKIP_OURS" = 1 ] || [ "$REPLAY" = 1 ]; } && server=""
  [ "$STAND_IN" = 1 ] && [ ${#SCENE_FILES[@]} -gt 1 ] && die "--stand-in runs one tier (rsf-game cannot switch client convars)"
  for f in $server "$BIN/fidelity.exe" "$BIN/shader-oracle.exe" "$BIN/rsf-game.exe" \
    "$RDOC_DIR/qrenderdoc.exe" "$RDOC_DIR/renderdoccmd.exe" "$MAP" "$SAVE" "${SCENE_FILES[@]}"; do
    [ -f "$f" ] || die "missing $f (build: docs/client/FIDELITY.md § RenderDoc path)"
  done
  [ -f "$APPDATA/qrenderdoc/UI.config" ] || die "start qrenderdoc once and answer its first-run dialogs"
  netstat -ano -p UDP | grep -q "127.0.0.1:$PORT \|0.0.0.0:$PORT " && die "UDP port $PORT is in use"
  local free_gb
  free_gb=$(df -BG --output=avail /c | tail -n 1 | tr -dc 0-9)
  [ "$free_gb" -lt 15 ] && die "only ${free_gb} GB free on C: (captures are GBs each)"
  [ "$free_gb" -lt 40 ] && echo "warning: ${free_gb} GB free on C:; captures of the real client may need 20+ GB"
  powershell -NoProfile -Command '$o = Get-CimInstance Win32_OperatingSystem;
    "free memory {0:N1} GB, free commit {1:N1} GB" -f ($o.FreePhysicalMemory/1MB), ($o.FreeVirtualMemory/1MB);
    Get-Process rsf-game,rsf-server,cargo,rustc,qrenderdoc,shader-oracle,RustDedicated -ErrorAction SilentlyContinue |
      ForEach-Object { "  running: {0} (pid {1}, {2:N1} GB)" -f $_.Name, $_.Id, ($_.PagedMemorySize64/1GB) }'
}

# RUST_ARGS = fixed client flags + the first tier's preset; F1_FIRST = preset lines a command line
# cannot carry that client.cfg does not already hold.
client_launch() {
  local out k v
  out=$("$BIN/fidelity.exe" client-args "${SCENE_FILES[0]}" 2>&1) \
    || die "fidelity client-args: $out (rebuild: CARGO_TARGET_DIR=$TARGET cargo fid)"
  RUST_ARGS="-logfile output_log.txt -timestamps -disable-gpu-skinning -rrp.enabled 1 $(head -n 1 <<< "$out") +graphics.hud False"
  F1_FIRST=$(tail -n +2 <<< "$out" | while read -r k v; do
    grep -qiE "^$k \"?$v\"?\s*$" "$CLIENT_CFG" 2>/dev/null || echo "$k $v"
  done)
}

# Writes every tier's <run>/scenes.toml: the 26139947 map, the shared signal file, hold_ms, fov
# (client.cfg's graphics.fov unless --fov).
make_scenes() {
  local i
  if [ -z "$FOV" ]; then
    FOV=$(sed -nE 's/^graphics\.fov "?([0-9.]+)"?.*/\1/p' "$CLIENT_CFG" 2>/dev/null)
    FOV=${FOV:-$(sed -nE 's/^fov *= *([0-9.]+).*/\1/p' "${SCENE_FILES[0]}")}
  fi
  for i in "${!RUN_DIRS[@]}"; do
    local run=${RUN_DIRS[$i]}
    mkdir -p "$run"
    sed -e "s|^map = .*|map = \"$MAP\"|" -e "s|^signal_file = .*|signal_file = \"$SIG\"|" \
      -e "s|^hold_ms = .*|hold_ms = $HOLD_MS|" -e "s|^fov = .*|fov = $FOV|" "${SCENE_FILES[$i]}" > "$run/scenes.toml"
    "$BIN/fidelity.exe" check "$run/scenes.toml" > "$run/check.log" 2>&1 || die "scene file: $(tail -n 3 "$run/check.log")"
  done
}

# Points RUN, SCENES, NSCENES and STATE_ARGS at tier $1.
select_tier() {
  RUN=${RUN_DIRS[$1]} SCENES=${SCENE_FILES[$1]}
  NSCENES=$(grep -c '^\[\[scene\]\]' "$RUN/scenes.toml")
  local label; label=$(basename "$BASE")
  [ "$RUN" = "$BASE" ] || label=$label-$(basename "$RUN")
  STATE_ARGS=()
  [ "$DUMP_STATE" = 1 ] && STATE_ARGS=(--dump-state "out/state/${BUILD:-unknown}/$label")
}

# $1 = log, $2 = director scene file. Starts rsf-server with the director on the 26139947 world.
start_server() {
  "$SERVER" +rsf.map "$MAP" +rsf.save "$SAVE" +server.ip 127.0.0.1 +server.port "$PORT" \
    +rsf.auth dev +rsf.director "$2" > "$1" 2>&1 &
  SERVER_PID=$!; PIDS+=("$SERVER_PID")
  wait_for "$1" "listening on 127.0.0.1:$PORT" 120 "$SERVER_PID" || die "server did not start: $(tail -n 5 "$1")"
  wait_for "$1" "director: $NSCENES scenes" 30 "$SERVER_PID" || die "director not running: $(grep director "$1")"
}
stop_server() { kill "$SERVER_PID" 2>/dev/null; wait "$SERVER_PID" 2>/dev/null; }

# Follows the signal file from line $2 until a new `done` (or $1 s): one console line per event.
follow_director() {
  local seen=$2 t=0 lines new
  while [ "$t" -lt "$1" ]; do
    lines=$(wc -l < "$SIG" 2>/dev/null || echo 0)
    if [ "$lines" -gt "$seen" ]; then
      new=$(tail -n "+$((seen + 1))" "$SIG" | head -n "$((lines - seen))")
      sed -E 's/.*"event":"([a-z]+)".*"scene":"([^"]*)".*/  director: \1 \2/' <<< "$new"
      seen=$lines
      grep -q '"event":"done"' <<< "$new" && return 0
    fi
    sleep 1; t=$((t + 1))
  done
  return 1
}

# First tier: the user launches the client under RenderDoc and joins.
await_join() {
  local trig=$1
  if [ "$STAND_IN" = 1 ]; then
    WGPU_BACKEND=dx12 "$RDOC_DIR/renderdoccmd.exe" capture -w -d "$PWD" "$PWD/$BIN/rsf-game.exe" \
      --connect "127.0.0.1:$PORT" --auth dev --fidelity "$RUN/scenes.toml" --fov "$FOV" \
      --shot-dir "$RUN/standin" > "$RUN/standin.log" 2>&1 &
    PIDS+=("$!")
  else
    cp "$CLIENT_CFG" "$BASE/client.cfg.before" 2>/dev/null
    say "YOUR TURN (the script waits up to $((JOIN_TIMEOUT / 60)) min)"
    cat <<EOF
  1. RenderDoc (qrenderdoc) > File > Launch Application:
       Executable Path:        ${RUST_DIR//\//\\}\\RustClient.exe
       Working Directory:      ${RUST_DIR//\//\\}
       Command-line Arguments: $RUST_ARGS
     then Launch. (RustClient.exe directly = Facepunch's documented EAC-disabled mode.)
  2. Rust main menu: F1, type   connect 127.0.0.1:$PORT   Enter.
EOF
    [ -n "$F1_FIRST" ] && { echo "     In the world, F1 again, type each line + Enter:"; sed 's/^/       /' <<< "$F1_FIRST"; }
    echo "     In the world: close F1, press Space once, then hands off; keep the window visible."
  fi
  wait_for "$BASE/server-vanilla.log" "join: EnterGame" "$JOIN_TIMEOUT" "$SERVER_PID" \
    || die "no client joined within $JOIN_TIMEOUT s (server log: $BASE/server-vanilla.log)"
  wait_for "$RUN/rdc/trigger.log" "^connected to" 120 "$trig" \
    || die "the client is not running under RenderDoc (trigger: $(tail -n 2 "$RUN/rdc/trigger.log" 2>/dev/null)); quit Rust and launch it from RenderDoc"
  say "client joined under RenderDoc ($(grep -m1 '^connected to' "$RUN/rdc/trigger.log")); waiting for it to wake (Space), then ~30 s and $NSCENES scenes"
}

# Later tiers: the user switches the client's convars (not server-settable); returns on Enter,
# a $BASE/go file, or after SWITCH_S s.
await_switch() {
  say "YOUR TURN: switch Rust to $(basename "$RUN") (the run starts in $SWITCH_S s, or press Enter here)"
  echo "  In Rust: F1, type each line + Enter, then F1 to close the console; hands off again:"
  "$BIN/fidelity.exe" client-args "$SCENES" --from "$1" | sed 's/^/      /'
  local t=0
  rm -f "$BASE/go"
  while [ "$t" -lt "$SWITCH_S" ] && [ ! -f "$BASE/go" ]; do
    if [ -t 0 ]; then read -r -t 1 _ && break; else sleep 1; fi
    t=$((t + 1))
  done
}

# $1 = tier index. Captures one tier's scenes on the client under RenderDoc.
vanilla_tier() {
  say "vanilla $(basename "$RUN"): $NSCENES scenes on 127.0.0.1:$PORT, fov $FOV, hold ${HOLD_MS} ms"
  rm -rf "$RUN/rdc"
  if [ "$1" = 0 ]; then
    cp "$RUN/scenes.toml" "$DIRECTOR"
    start_server "$BASE/server-vanilla.log" "$DIRECTOR"
  fi
  "$BIN/fidelity.exe" rdc trigger --signals "$SIG" --out "$RUN/rdc" \
    --timeout 1800 --connect-timeout "$JOIN_TIMEOUT" > "$RUN/trigger.out" 2>&1 &
  local trig=$! from=0; PIDS+=("$trig")
  if [ "$1" = 0 ]; then
    await_join "$trig"
  else
    wait_for "$RUN/rdc/trigger.log" "^connected to" 120 "$trig" \
      || die "trigger did not reconnect to the client: $(tail -n 2 "$RUN/rdc/trigger.log" 2>/dev/null)"
    await_switch "${SCENE_FILES[$(($1 - 1))]}"
    cp "$RUN/scenes.toml" "$DIRECTOR"
    from=$(wc -l < "$SIG")
    touch "$SIG.rerun"
    say "director re-run requested ($NSCENES scenes)"
  fi
  follow_director $((JOIN_TIMEOUT + NSCENES * 120)) "$from" || die "director did not finish (see $BASE/server-vanilla.log)"
  say "director done; waiting for RenderDoc to hand over the captures"
  local t=0
  while kill -0 "$trig" 2>/dev/null && [ "$t" -lt 900 ]; do sleep 1; t=$((t + 1)); done
  tail -n 4 "$RUN/rdc/trigger.log" 2>/dev/null
  [ "$(ls "$RUN"/rdc/*.rdc 2>/dev/null | wc -l)" -gt 0 ] || die "no capture arrived (see $RUN/rdc/trigger.log)"
}

close_client() {
  if [ "$STAND_IN" = 1 ]; then
    for p in "${PIDS[@]}"; do kill "$p" 2>/dev/null; done; PIDS=(); return
  fi
  cp "$RUST_DIR/output_log.txt" "$CLIENT_LOG" 2>/dev/null
  say "vanilla captures done: QUIT RUST NOW (F1: quit). Our side renders once its window is gone."
  local t=0
  while "$BIN/fidelity.exe" windows 2>/dev/null | grep -q 'UnityWndClass'; do
    [ "$t" -ge 900 ] && die "Rust still open after 15 min; re-run with --skip-vanilla --run $BASE"
    sleep 2; t=$((t + 2))
  done
}

# Launch `+` convars and F1 changes are saved into client.cfg on quit: put the user's back.
restore_client_cfg() {
  [ -f "$BASE/client.cfg.before" ] || return 0
  cp "$CLIENT_CFG" "$BASE/client.cfg.session" 2>/dev/null
  cp "$BASE/client.cfg.before" "$CLIENT_CFG" && echo "restored $CLIENT_CFG (session's copy: $BASE/client.cfg.session)"
}

[ "$STAND_IN" = 1 ] && [ "$JOIN_TIMEOUT" -gt 600 ] && JOIN_TIMEOUT=600
preflight
client_launch
make_scenes
if [ "$SKIP_VANILLA" = 0 ]; then
  for i in "${!RUN_DIRS[@]}"; do select_tier "$i"; vanilla_tier "$i"; done
  stop_server
  close_client
  restore_client_cfg
fi
for i in "${!RUN_DIRS[@]}"; do
  select_tier "$i"
  [ "$SKIP_OURS" = 1 ] || [ "$REPLAY" = 1 ] || ours_phase
  export_phase
  runtime_phase
  [ "$SKIP_OURS" = 1 ] || [ "$REPLAY" = 0 ] || replay_phase
  passes_phase
  summary
done
