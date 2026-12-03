#!/bin/bash
# One fidelity iteration: build (cargo fid) -> rsf-game offline dump -> shader-oracle reference
# (only when its inputs changed) -> fidelity passes, with a one-screen summary.
# docs/client/FIDELITY.md § Iteration loop. Run from the repo root.
#
#   tools/fidelity/loop.sh [--watch] [--stop] [--no-build] [--scene NAME] [--out DIR]
#                          [--target DIR] [--sun-scale K] [-- extra rsf-game args]
#
# --watch keeps one rsf-game alive per --out (assets stay loaded): a shader edit is re-rendered
# without rebuild or restart; a rebuilt rsf-game.exe restarts it. --stop ends it.
set -u
SCENE=spawn_square
SCENES=data/fidelity/tier1.toml
OUT=out/fidelity/loop
TARGET=${CARGO_TARGET_DIR:-target-rdc}
SUN=3.14159
MAP=out/m2/proceduralmap.1000.12345.289.map
BUILD=1 WATCH=0 STOP=0
EXTRA=()
while [ $# -gt 0 ]; do
  case $1 in
    --watch) WATCH=1 ;;
    --stop) STOP=1 ;;
    --no-build) BUILD=0 ;;
    --scene) SCENE=$2; shift ;;
    --scenes) SCENES=$2; shift ;;
    --out) OUT=$2; shift ;;
    --target) TARGET=$2; shift ;;
    --sun-scale) SUN=$2; shift ;;
    --) shift; EXTRA=("$@"); break ;;
    *) echo "unknown option $1"; exit 2 ;;
  esac
  shift
done
BIN=$TARGET/iter
OURS=$OUT/ours
REF=$OUT/reference/$SCENE
REFLOG=$OUT/reference-$SCENE.log
mkdir -p "$OURS" "$REF"
T0=$(date +%s%N)
LAST=$T0
STEPS=()
ms() { echo $(( ($(date +%s%N) - $1) / 1000000 )); }
step() { STEPS+=("$(printf '%-10s %6d ms  %s' "$1" "$(ms "$LAST")" "$2")"); LAST=$(date +%s%N); }
fail() { echo "loop: $1"; [ -n "${2:-}" ] && tail -n 15 "$2"; exit 1; }

watcher_alive() { [ -f "$OUT/watch.pid" ] && kill -0 "$(cat "$OUT/watch.pid")" 2>/dev/null; }
stop_watcher() {
  watcher_alive || { rm -f "$OUT/watch.pid"; return 0; }
  touch "$OURS/quit"
  for _ in $(seq 100); do watcher_alive || break; sleep 0.1; done
  watcher_alive && kill "$(cat "$OUT/watch.pid")"
  rm -f "$OUT/watch.pid"
}
stamp() { cat "$OURS/watch.txt" 2>/dev/null || echo 0; }
# Waits until watch.txt exceeds $1 (the watcher died: fail).
wait_run() {
  while [ "$(stamp)" -le "$1" ]; do
    watcher_alive || fail "rsf-game --watch exited" "$OUT/game.log"
    sleep 0.1
  done
}

if [ $STOP = 1 ]; then stop_watcher; echo "loop: watcher stopped"; exit 0; fi

# Shaders are compiled into rsf-game, but a watcher reloads them from disk: with --watch only a
# Rust/manifest change is worth a build (and the restart it brings).
rust_changed() {
  [ Cargo.lock -nt "$BIN/rsf-game.exe" ] || [ -n "$(find crates tools \( -name bin -o -name obj \
    -o -name node_modules -o -name 'target*' -o -name assets -o -name data \) -prune -o \
    \( -name '*.rs' -o -name Cargo.toml \) -newer "$BIN/rsf-game.exe" -print -quit)" ]
}
if [ $BUILD = 1 ] && [ $WATCH = 1 ] && [ -f "$BIN/rsf-game.exe" ] && ! rust_changed; then
  BUILD=0
  step build "skipped (no Rust change; shaders hot-reload)"
fi
if [ $BUILD = 1 ]; then
  CARGO_TARGET_DIR=$TARGET cargo fid > "$OUT/build.log" 2>&1 || fail "build failed" "$OUT/build.log"
  step build "$(grep -c Compiling "$OUT/build.log") crates"
fi

GAME_ARGS=(--map "$MAP" --fidelity "$SCENES" --scenes "$SCENE" --shot-dir "$OURS" --dump-passes "${EXTRA[@]}")
if [ $WATCH = 1 ]; then
  # A rebuilt binary (or other arguments) needs a fresh process.
  key="$(stat -c %Y "$BIN/rsf-game.exe") ${GAME_ARGS[*]}"
  if watcher_alive && [ "$(cat "$OUT/watch.key" 2>/dev/null)" != "$key" ]; then stop_watcher; fi
  if watcher_alive; then
    LOG_FROM=$(wc -l < "$OUT/game.log")
    touch "$OURS/rerun"
    while [ -f "$OURS/rerun" ]; do
      watcher_alive || fail "rsf-game --watch exited" "$OUT/game.log"
      sleep 0.05
    done
    wait_run "$(stamp)"
    step render "watch rerun $(stamp)"
  else
    rm -f "$OURS/watch.txt"
    # Run a copy: Windows locks a running exe, and the next build must be able to relink it.
    cp "$BIN/rsf-game.exe" "$OUT/rsf-game-watch.exe"
    nohup "$OUT/rsf-game-watch.exe" "${GAME_ARGS[@]}" --watch > "$OUT/game.log" 2>&1 &
    echo $! > "$OUT/watch.pid"
    echo "$key" > "$OUT/watch.key"
    disown
    wait_run 0
    step render "watch start (pid $(cat "$OUT/watch.pid"))"
  fi
else
  "$BIN/rsf-game.exe" "${GAME_ARGS[@]}" > "$OUT/game.log" 2>&1 || fail "rsf-game failed" "$OUT/game.log"
  step render "one-shot"
fi
tail -n +$((${LOG_FROM:-0} + 1)) "$OUT/game.log" | grep -E "ERROR|panicked" | tail -n 5

# The reference depends on the scene's draws and lighting inputs and on the oracle itself, not
# on our shaders: re-render it only when one of those changed.
DUMP=$OURS/passes/$SCENE
key="$(sha1sum "$DUMP/drawlist.json" "$DUMP/inputs.json" "$DUMP/sky_cube.exr" \
  "$DUMP/ocean_waves.bin" "$DUMP/ocean_shore.bin" 2>&1)"
key="$key $(stat -c %Y "$BIN/shader-oracle.exe") $SUN"
RATIOS="ours / reference (shared surfaces)"
if [ -f "$REF/passes.json" ] && [ "$(cat "$REF/inputs.key" 2>/dev/null)" = "$key" ]; then
  step reference "cached"
  RATIOS="$RATIOS, from the last reference run: stale after a shader edit"
else
  # Split toning's grey uploaded raw: FIDELITY.md § Vanilla reference renderer (post).
  "$BIN/shader-oracle.exe" reference --passes "$DUMP" --sun-scale "$SUN" --out "$REF" \
    --raw-color _SplitToningShadows,_SplitToningHighlights \
    > "$REFLOG" 2>&1 || fail "reference failed" "$REFLOG"
  echo "$key" > "$REF/inputs.key"
  step reference "$(grep -m1 '^reference:' "$REFLOG" | cut -c12-60)"
fi

"$BIN/fidelity.exe" passes "$REF" "$OURS" --scene "$SCENE" > "$OUT/passes.log" 2>&1
rc=$?
step passes "exit $rc"

echo "== $SCENE ($(ms "$T0") ms) =="
printf '%s\n' "${STEPS[@]}"
echo "-- $RATIOS:"
grep -E "^ +(diffuse )?(foliage|standard)|on shared|RT0" "$REFLOG"
echo "-- passes:"
grep -vE "^->" "$OUT/passes.log" | grep -v "no-ours\|no-vanilla"
echo "report: $REF/passdiff/report.md"
