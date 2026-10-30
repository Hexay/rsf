#!/bin/bash
# A state-dump session in one command (docs/client/STATE-DUMP.md § Session): rsf-server with the
# re-runnable director + gputap (attached before the client creates shaders) -> [user: start
# RustClient.exe directly, connect] -> object tracer attached once the player wakes. Runs until
# Ctrl-C; each further vanilla pass is tools/fidelity/state-vanilla.sh (no restart, no reconnect).
# Run it from your own terminal: Claude Code reaps its background shells under memory pressure.
#   tools/fidelity/state-session.sh [label] [scenes.toml]
set -u
cd "$(dirname "$0")/../.." || exit 2
LABEL=${1:-$(date +%Y%m%d-%H%M)}
SCENES=${2:-data/fidelity/state.toml}
PY=out/tools/frida/venv/Scripts/python.exe
# Own target dir: other sessions clean target-capture. Build: CARGO_TARGET_DIR=target-state cargo build -p rsf-server --release
SERVER=${RSF_SERVER:-target-state/release/rsf-server.exe}
ORACLE=${RSF_ORACLE:-target-state/release/shader-oracle.exe}
DIR=out/state/session-$LABEL
SIG=$(sed -nE 's/^signal_file = "(.*)"/\1/p' "$SCENES")
PIDS=()
cleanup() { for p in "${PIDS[@]}"; do kill "$p" 2>/dev/null; done; }
trap cleanup EXIT
trap 'exit 130' INT TERM
say() { printf '\n\033[1;36m==> %s\033[0m\n' "$*"; }

for f in "$SERVER" "$PY" "$SCENES"; do [ -f "$f" ] || { echo "missing $f"; exit 2; }; done
[ -f "$ORACLE" ] || echo "warning: $ORACLE missing; gputap decodes on exit, build it before then (state-build.sh)"
tasklist //fo csv //nh //fi "imagename eq RustClient.exe" | grep -qi rustclient \
  && { echo "RustClient.exe is already running: close it (gputap must attach before it creates shaders)"; exit 2; }
mkdir -p "$DIR" "$(dirname "$SIG")"

say "server + director ($SCENES, signals $SIG)"
"$SERVER" +rsf.map out/m2-26139947/proceduralmap.1000.12345.289.map \
  +rsf.save out/m2-26139947/proceduralmap.1000.12345.289.sav +server.ip 127.0.0.1 +server.port 28015 \
  +rsf.auth dev +rsf.director "$SCENES" > "$DIR/server.log" 2>&1 &
PIDS+=("$!")
SERVER_PID=$!
server_alive() { kill -0 "$SERVER_PID" 2>/dev/null || { echo "server exited:"; tail -n 5 "$DIR/server.log"; exit 1; }; }
until grep -q "director: [0-9]* scenes" "$DIR/server.log" 2>/dev/null; do server_alive; sleep 0.5; done

say "gputap (label $LABEL)"
"$PY" -u tools/il2cpp/gputap/gputap.py --label "$LABEL" --signals "$SIG" --decode --oracle "$ORACLE" \
  > "$DIR/gputap.log" 2>&1 &
PIDS+=("$!")

say "YOUR TURN: start RustClient.exe directly (not Steam), F1: connect 127.0.0.1:28015, Space, hands off"
until grep -q "join: woke up" "$DIR/server.log" 2>/dev/null; do server_alive; sleep 1; done

say "player awake: attaching the object tracer"
"$PY" -u tools/il2cpp/tracer/trace.py --label "$LABEL" --signals "$SIG" > "$DIR/state.log" 2>&1 &
PIDS+=("$!")
say "session up. Logs: $DIR. Next passes: tools/fidelity/state-vanilla.sh  (Ctrl-C ends the session)"
tail -n 0 -F "$DIR/server.log" "$DIR/gputap.log" "$DIR/state.log" 2>/dev/null \
  | grep -E --line-buffered "director: (Capture|Done|rerun)|^gputap: [a-z_]+: [0-9]+ draws|^state: |Traceback|refusing"
