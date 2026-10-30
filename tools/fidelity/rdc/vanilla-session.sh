#!/bin/bash
# Vanilla RenderDoc session in one command (docs/client/FIDELITY.md § RenderDoc path):
# rsf-server + director -> RenderDoc trigger -> [user: RustClient.exe under RenderDoc, connect] ->
# one capture per scene -> our side on the same scenes (--dump-passes) -> export -> fidelity
# passes -> runtime values -> <run>/SUMMARY.md. Leaves no server running.
#
#   tools/fidelity/rdc/vanilla-session.sh [--run DIR] [--scenes FILE] [--port N] [--fov DEG]
#     [--hold-ms MS] [--target DIR] [--keep-rdc] [--skip-vanilla] [--skip-ours] [--stand-in]
#     [--replay] [--dump-state]
#
# --stand-in: rsf-game under renderdoccmd plays the vanilla client (pipeline dry run, no user).
# --skip-vanilla / --skip-ours reuse an earlier --run's captures / dump (re-processing only).
# --replay: our side renders offline from the captures' inputs (rsf-game --replay-capture) into
#   <run>/ours-replay, diffs in export/<scene>/passdiff-replay (FIDELITY.md § Capture replay).
# --dump-state: our render steps also write out/state/<build>/<run name>/rsf/<scene>.json
#   (docs/client/STATE-DUMP.md).
set -u
cd "$(dirname "$0")/../../.." || exit 2
RUN=out/fidelity/vanilla-$(date +%Y%m%d-%H%M)
SCENES=data/fidelity/tier1.toml
PORT=28015
TARGET=target-capture
# Holds after each capture: a RenderDoc capture freezes the real client for many seconds.
HOLD_MS=20000
FOV="" KEEP_RDC=0 SKIP_VANILLA=0 SKIP_OURS=0 STAND_IN=0 REPLAY=0 STATE_ARGS=()
while [ $# -gt 0 ]; do
  case $1 in
    --run) RUN=$2; shift ;;
    --scenes) SCENES=$2; shift ;;
    --port) PORT=$2; shift ;;
    --fov) FOV=$2; shift ;;
    --hold-ms) HOLD_MS=$2; shift ;;
    --target) TARGET=$2; shift ;;
    --keep-rdc) KEEP_RDC=1 ;;
    --skip-vanilla) SKIP_VANILLA=1 ;;
    --skip-ours) SKIP_OURS=1 ;;
    --stand-in) STAND_IN=1 ;;
    --replay) REPLAY=1 ;;
    --dump-state) STATE_ARGS=(--dump-state) ;;
    *) echo "unknown option $1"; exit 2 ;;
  esac
  shift
done
RUST_DIR="C:/Program Files (x86)/Steam/steamapps/common/Rust"
if [ ${#STATE_ARGS[@]} -gt 0 ]; then
  BUILD=$(grep -E '"buildid"' "$RUST_DIR/../../appmanifest_252490.acf" 2>/dev/null | tr -dc 0-9)
  STATE_ARGS=(--dump-state "out/state/${BUILD:-unknown}/$(basename "$RUN")")
fi
RUST_ARGS="-logfile output_log.txt -timestamps -disable-gpu-skinning -rrp.enabled 1 +effects.antialiasing 0 +effects.sharpen False +graphics.hud False"
RDOC_DIR="${RENDERDOC_DIR:-/c/Program Files/RenderDoc}"
MAP=out/m2-26139947/proceduralmap.1000.12345.289.map
SAVE=out/m2-26139947/proceduralmap.1000.12345.289.sav
BIN=$TARGET/iter
SERVER=$TARGET/release/rsf-server.exe
# Full draw dumps are ~0.3 GB each (textures with mips, targets): few; constants-only for the rest.
EXPORT_DRAWS=top:3,instanced:3,consts-instanced:24,consts:400
JOIN_TIMEOUT=1800
PIDS=()

say() { printf '\n\033[1;36m==> %s\033[0m\n' "$*"; }
die() { printf '\n\033[1;31mvanilla-session: %s\033[0m\n' "$*"; exit 1; }
cleanup() { for p in "${PIDS[@]}"; do kill "$p" 2>/dev/null; done; }
trap cleanup EXIT
trap 'exit 130' INT TERM

# Polls until grep -E "$2" matches file $1, at most $3 s; fails if pid $4 (optional) exits first.
wait_for() {
  local t=0
  until grep -qE "$2" "$1" 2>/dev/null; do
    [ -n "${4:-}" ] && ! kill -0 "$4" 2>/dev/null && return 2
    [ "$t" -ge "$3" ] && return 1
    sleep 1; t=$((t + 1))
  done
}
count() { grep -cE "$2" "$1" 2>/dev/null || true; }

preflight() {
  local server=$SERVER
  [ "$SKIP_VANILLA" = 1 ] && { [ "$SKIP_OURS" = 1 ] || [ "$REPLAY" = 1 ]; } && server=""
  for f in $server "$BIN/fidelity.exe" "$BIN/shader-oracle.exe" "$BIN/rsf-game.exe" \
    "$RDOC_DIR/qrenderdoc.exe" "$RDOC_DIR/renderdoccmd.exe" "$MAP" "$SAVE" "$SCENES"; do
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

make_scenes() {
  mkdir -p "$RUN"
  if [ -z "$FOV" ]; then
    FOV=$(sed -nE 's/^graphics\.fov "?([0-9.]+)"?.*/\1/p' "$RUST_DIR/cfg/client.cfg" 2>/dev/null)
    FOV=${FOV:-$(sed -nE 's/^fov *= *([0-9.]+).*/\1/p' "$SCENES")}
  fi
  sed -e "s|^map = .*|map = \"$MAP\"|" -e "s|^signal_file = .*|signal_file = \"$RUN/signal.jsonl\"|" \
    -e "s|^hold_ms = .*|hold_ms = $HOLD_MS|" -e "s|^fov = .*|fov = $FOV|" "$SCENES" > "$RUN/scenes.toml"
  "$BIN/fidelity.exe" check "$RUN/scenes.toml" > "$RUN/check.log" 2>&1 || die "scene file: $(tail -n 3 "$RUN/check.log")"
  NSCENES=$(grep -c '^\[\[scene\]\]' "$RUN/scenes.toml")
}

# $1 = log name. Starts rsf-server with the director on the 26139947 world; sets SERVER_PID.
start_server() {
  "$SERVER" +rsf.map "$MAP" +rsf.save "$SAVE" +server.ip 127.0.0.1 +server.port "$PORT" \
    +rsf.auth dev +rsf.director "$RUN/scenes.toml" > "$RUN/$1" 2>&1 &
  SERVER_PID=$!; PIDS+=("$SERVER_PID")
  wait_for "$RUN/$1" "listening on 127.0.0.1:$PORT" 120 "$SERVER_PID" || die "server did not start: $(tail -n 5 "$RUN/$1")"
  wait_for "$RUN/$1" "director: $NSCENES scenes" 30 "$SERVER_PID" || die "director not running: $(grep director "$RUN/$1")"
}
stop_server() { kill "$SERVER_PID" 2>/dev/null; wait "$SERVER_PID" 2>/dev/null; }

# Follows the run's signal file until `done` (or $1 s): one console line per event.
follow_director() {
  local seen=0 t=0 lines
  while [ "$t" -lt "$1" ]; do
    lines=$(wc -l < "$RUN/signal.jsonl" 2>/dev/null || echo 0)
    if [ "$lines" -gt "$seen" ]; then
      tail -n "+$((seen + 1))" "$RUN/signal.jsonl" | head -n "$((lines - seen))" |
        sed -E 's/.*"event":"([a-z]+)".*"scene":"([^"]*)".*/  director: \1 \2/'
      seen=$lines
      grep -q '"event":"done"' "$RUN/signal.jsonl" && return 0
    fi
    sleep 1; t=$((t + 1))
  done
  return 1
}

vanilla_phase() {
  say "vanilla: server + director on 127.0.0.1:$PORT ($NSCENES scenes, fov $FOV, hold ${HOLD_MS} ms)"
  rm -rf "$RUN/rdc"
  start_server server-vanilla.log
  "$BIN/fidelity.exe" rdc trigger --signals "$RUN/signal.jsonl" --out "$RUN/rdc" \
    --timeout 1800 --connect-timeout "$JOIN_TIMEOUT" > "$RUN/trigger.out" 2>&1 &
  local trig=$!; PIDS+=("$trig")
  if [ "$STAND_IN" = 1 ]; then
    WGPU_BACKEND=dx12 "$RDOC_DIR/renderdoccmd.exe" capture -w -d "$PWD" "$PWD/$BIN/rsf-game.exe" \
      --connect "127.0.0.1:$PORT" --auth dev --fidelity "$RUN/scenes.toml" --fov "$FOV" \
      --shot-dir "$RUN/standin" > "$RUN/standin.log" 2>&1 &
    PIDS+=("$!")
  else
    say "YOUR TURN (the script waits up to $((JOIN_TIMEOUT / 60)) min)"
    cat <<EOF
  1. RenderDoc (qrenderdoc) > File > Launch Application:
       Executable Path:        ${RUST_DIR//\//\\}\\RustClient.exe
       Working Directory:      ${RUST_DIR//\//\\}
       Command-line Arguments: $RUST_ARGS
     then Launch. (RustClient.exe directly = Facepunch's documented EAC-disabled mode.)
  2. Rust main menu: F1, type   connect 127.0.0.1:$PORT   Enter.
     In the world: close F1, press Space once, then hands off; keep the window visible.
EOF
  fi
  wait_for "$RUN/server-vanilla.log" "join: EnterGame" "$JOIN_TIMEOUT" "$SERVER_PID" \
    || die "no client joined within $JOIN_TIMEOUT s (server log: $RUN/server-vanilla.log)"
  wait_for "$RUN/rdc/trigger.log" "^connected to" 120 "$trig" \
    || die "the client is not running under RenderDoc (trigger: $(tail -n 2 "$RUN/rdc/trigger.log" 2>/dev/null)); quit Rust and launch it from RenderDoc"
  say "client joined under RenderDoc ($(grep -m1 '^connected to' "$RUN/rdc/trigger.log")); waiting for it to wake (Space), then ~30 s and $NSCENES scenes"
  follow_director $((JOIN_TIMEOUT + NSCENES * 120)) || die "director did not finish (see $RUN/server-vanilla.log)"
  say "director done; waiting for RenderDoc to hand over the captures"
  local t=0
  while kill -0 "$trig" 2>/dev/null && [ "$t" -lt 900 ]; do sleep 1; t=$((t + 1)); done
  tail -n 4 "$RUN/rdc/trigger.log" 2>/dev/null
  stop_server
  [ "$(ls "$RUN"/rdc/*.rdc 2>/dev/null | wc -l)" -gt 0 ] || die "no capture arrived (see $RUN/rdc/trigger.log)"
}

close_client() {
  if [ "$STAND_IN" = 1 ]; then
    for p in "${PIDS[@]}"; do kill "$p" 2>/dev/null; done; PIDS=(); return
  fi
  cp "$RUST_DIR/output_log.txt" "$RUN/client-output_log.txt" 2>/dev/null
  say "vanilla captures done: QUIT RUST NOW (F1: quit). Our side renders once its window is gone."
  local t=0
  while "$BIN/fidelity.exe" windows 2>/dev/null | grep -q 'UnityWndClass'; do
    [ "$t" -ge 900 ] && die "Rust still open after 15 min; re-run with --skip-vanilla --run $RUN"
    sleep 2; t=$((t + 2))
  done
}

ours_phase() {
  say "ours: rsf-game on the same scenes (--dump-passes)"
  rm -rf "$RUN/ours"
  start_server server-ours.log
  timeout $((600 + NSCENES * 90)) "$BIN/rsf-game.exe" --connect "127.0.0.1:$PORT" --auth dev \
    --fidelity "$RUN/scenes.toml" --shot-dir "$RUN/ours" --dump-passes "${STATE_ARGS[@]}" --fov "$FOV" \
    > "$RUN/game.log" 2>&1 || echo "warning: rsf-game exit $? (see $RUN/game.log)"
  stop_server
}

# Offline, no server: camera, sky, exposure, grading and animation time from runtime.json.
replay_phase() {
  say "ours: rsf-game replaying the captures' inputs (--replay-capture)"
  rm -rf "$RUN/ours-replay"
  timeout $((600 + NSCENES * 90)) "$BIN/rsf-game.exe" --map "$MAP" --replay-capture "$RUN" \
    --shot-dir "$RUN/ours-replay" --dump-passes "${STATE_ARGS[@]}" > "$RUN/game-replay.log" 2>&1 \
    || echo "warning: rsf-game exit $? (see $RUN/game-replay.log)"
}

export_phase() {
  for cap in "$RUN"/rdc/*.rdc; do
    [ -f "$cap" ] || continue
    local scene; scene=$(basename "$cap" .rdc)
    say "export $scene ($EXPORT_DRAWS)"
    if timeout 3600 "$BIN/fidelity.exe" rdc export "$cap" --out "$RUN/export/$scene" \
      --draws "$EXPORT_DRAWS" > "$RUN/export-$scene.log" 2>&1; then
      grep -E "^exported|consts:" "$RUN/export-$scene.log" | tail -n 2
      [ "$KEEP_RDC" = 1 ] || rm -f "$cap"
    else
      echo "warning: export of $scene failed (kept $cap): $(tail -n 3 "$RUN/export-$scene.log")"
    fi
  done
}

runtime_phase() {
  local exports
  exports=$(ls -d "$RUN"/export/*/ 2>/dev/null | sed 's|/$||' | paste -sd, -)
  [ -n "$exports" ] || die "no exports under $RUN/export"
  say "runtime values (one identification pass over the install)"
  "$BIN/shader-oracle.exe" runtime --export "$exports" --out "$RUN/runtime.md" \
    --json "$RUN/runtime.json" > "$RUN/runtime.log" 2>&1 || echo "warning: runtime: $(tail -n 3 "$RUN/runtime.log")"
}

passes_phase() {
  local ours=$RUN/ours suffix=""
  [ "$REPLAY" = 1 ] && ours=$RUN/ours-replay suffix=-replay
  # Vanilla clip planes for the depth decode: _ProjectionParams = (flip, near, far, 1/far).
  local pp near far
  pp=$(grep -m1 -E '`_ProjectionParams` = ' "$RUN/runtime.md" 2>/dev/null | sed -E 's/.*= \(([^)]*)\).*/\1/')
  near=$(echo "$pp" | cut -d, -f2 | tr -d ' '); far=$(echo "$pp" | cut -d, -f3 | tr -d ' ')
  cp data/fidelity/passes.toml "$RUN/passes.toml"
  if [ -n "$near" ] && [ -n "$far" ]; then
    sed -i -e "s|^vanilla_near = .*|vanilla_near = $near|" -e "s|^vanilla_far = .*|vanilla_far = $far|" "$RUN/passes.toml"
  fi
  for d in "$RUN"/export/*/; do
    local scene; scene=$(basename "$d")
    say "passes $scene"
    "$BIN/fidelity.exe" passes "$RUN/export/$scene" "$ours" --scene "$scene" --map "$RUN/passes.toml" \
      --out "$RUN/export/$scene/passdiff$suffix" > "$RUN/passes$suffix-$scene.log" 2>&1
    grep -vE '^->|no-ours|no-vanilla' "$RUN/passes$suffix-$scene.log" | head -n 20
    "$BIN/shader-oracle.exe" scan --export "$RUN/export/$scene" --consts --shader Foliage \
      --field _BaseColor --reg ps:cb0:299 > "$RUN/foliage-$scene.txt" 2>&1
  done
}

summary() {
  local s=$RUN/SUMMARY.md
  {
    echo "# Vanilla RenderDoc session $(basename "$RUN")"
    echo
    echo "- client build $(grep -E '"buildid"' "$RUST_DIR/../../appmanifest_252490.acf" | tr -dc 0-9)," \
      "$(grep -m1 -aE 'Protocol: ' "$RUN/client-output_log.txt" 2>/dev/null | sed 's/.*|//')" \
      "$(grep -m1 -aE 'rrp.enabled' "$RUN/client-output_log.txt" 2>/dev/null | sed 's/.*|//')"
    grep -qa '\[EAC\] Loading' "$RUN/client-output_log.txt" 2>/dev/null &&
      echo "- client log has \"[EAC] Loading EasyAntiCheat\": RustClient.exe's bootstrap logs it in Facepunch's documented non-EAC mode too (informational)"
    echo "- server: rsf-server ($MAP), fov $FOV, scenes $NSCENES, captures exported:" \
      "$(ls -d "$RUN"/export/*/ 2>/dev/null | wc -l)"
    for d in "$RUN"/export/*/; do
      local sz aa; sz=$(tr -d ' \r\n' < "$d/passes.json" | grep -m1 -oE '"main_size":\[[0-9,]*\]')
      aa=$(grep -oiE '"label": "[^"]*(antialias|smaa|fxaa|taa|sharpen)[^"]*"' "$d/passes.json" | head -n 2 | tr '\n' ' ')
      echo "- $(basename "$d"): $sz${aa:+ — post AA/sharpen passes present: $aa}"
    done
    echo
    echo "## Per-pass diff (fidelity passes; reports in export/<scene>/passdiff or the logs)"
    for f in "$RUN"/passes-*.log; do
      echo; echo "### $(basename "$f" .log)"; echo '```'
      grep -vE '^->|no-ours|no-vanilla' "$f" | head -n 30; echo '```'
    done
    echo
    echo "## Foliage _BaseColor (shader-oracle scan, raw ps cb0[299])"
    for f in "$RUN"/foliage-*.txt; do
      echo; echo "### $(basename "$f" .txt)"; echo '```'; head -n 25 "$f"; echo '```'
    done
    echo
    sed 's/^# /## /' "$RUN/runtime.md" 2>/dev/null
  } > "$s"
  say "summary: $s"
}

[ "$STAND_IN" = 1 ] && [ "$JOIN_TIMEOUT" -gt 600 ] && JOIN_TIMEOUT=600
preflight
make_scenes
[ "$SKIP_VANILLA" = 1 ] || { vanilla_phase; close_client; }
[ "$SKIP_OURS" = 1 ] || [ "$REPLAY" = 1 ] || ours_phase
export_phase
runtime_phase
[ "$SKIP_OURS" = 1 ] || [ "$REPLAY" = 0 ] || replay_phase
passes_phase
summary
