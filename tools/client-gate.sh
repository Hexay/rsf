#!/bin/bash
# task client:gate: every offline client check, judged against data/client-gate/*.toml
# (docs/client/CLIENT-AGENT-BRIEF.md § Gate).
#   tools/client-gate.sh [--update] [--only build,clippy,test,assets,ui,msg,sweep,xlate,xmesh,xfwd,statediff] [--no-render]
# Builds into CARGO_TARGET_DIR (default target/); logs and reports under out/client/gate/.
set -u
cd "$(dirname "$0")/.." || exit 2
UPDATE= ONLY= RENDER=1
while [ $# -gt 0 ]; do
  case $1 in
    --update) UPDATE=--update ;;
    --only) ONLY=",$2,"; shift ;;
    --no-render) RENDER=0 ;;
    *) echo "unknown argument $1"; exit 2 ;;
  esac
  shift
done
OUT=out/client/gate
M=$OUT/measured.tsv
T=${CARGO_TARGET_DIR:-target}
BUILD=26140533
MAP=out/m2-26139947/proceduralmap.1000.12345.289.map
LLD="target.x86_64-pc-windows-msvc.linker='rust-lld.exe'"
# Gotcha: one feature set for build, clippy and test, or each step rebuilds rsf-game; clouds is the superset.
FEATURES="--features rsf-game/clouds"
mkdir -p "$OUT"
: > "$M"

want() { [ -z "$ONLY" ] || case $ONLY in *",$1,"*) true ;; *) false ;; esac; }
put() { printf '%s\t%s\t%s\t%s\n' "$1" "$2" "$3" "$4" >> "$M"; }
skip() { put "$1" - skip "$2"; }
say() { echo "[client-gate $(date +%H:%M:%S)] $*"; }

# passed/failed over every `test result:` line; a run that died before any result counts as one failure.
put_tests() {
  local check=$1 log=$2 rc=$3 passed failed
  read -r passed failed < <(awk '/^test result:/ { p += $4; f += $6 } END { print p + 0, f + 0 }' "$log")
  [ "$rc" != 0 ] && [ "$failed" = 0 ] && failed=1
  put "$check" passed floor "$passed"
  put "$check" failed ceiling "$failed"
  grep -q SKIPPED "$log" && put "$check" - note "$(grep -c SKIPPED "$log") tests SKIPPED for missing data: grep SKIPPED $log"
}

check_clippy() {
  say "cargo fid-clippy"
  cargo fid-clippy $FEATURES --message-format short > "$OUT/clippy.log" 2>&1
  local rc=$? errors
  errors=$(grep -cE '^[^ ].*: error(\[[A-Za-z0-9_:]+\])?: ' "$OUT/clippy.log")
  [ $rc != 0 ] && [ "$errors" = 0 ] && errors=1
  put clippy errors ceiling "$errors"
  put clippy warnings ceiling "$(grep -cE '^[^ ].*: warning: ' "$OUT/clippy.log")"
}

check_test() {
  say "cargo fid-test"
  cargo fid-test $FEATURES > "$OUT/test.log" 2>&1
  put_tests test "$OUT/test.log" $?
}

check_assets() {
  say "rsf-assets tests"
  cargo test --config "$LLD" --profile iter -j 4 -p rsf-assets > "$OUT/assets.log" 2>&1
  put_tests assets "$OUT/assets.log" $?
}

# UI crates: rsf-flexbox + rsf-ugui*. A vector suite prints `<name> vectors: N scenarios, ... D differ`.
check_ui() {
  local pkgs= d
  for d in crates/rsf-flexbox crates/rsf-leantween crates/rsf-ugui* crates/rsf-tmp crates/rsf-uiload; do [ -f "$d/Cargo.toml" ] && pkgs="$pkgs -p ${d##*/}"; done
  say "UI tests:$pkgs"
  cargo test --config "$LLD" --profile iter -j 4 $pkgs -- --nocapture > "$OUT/ui.log" 2>&1
  put_tests ui "$OUT/ui.log" $?
  sed -nE 's/^(.+) vectors: ([0-9]+) scenarios,.* ([0-9]+) differ.*/\1\t\2\t\3/p' "$OUT/ui.log" |
    while IFS=$'\t' read -r name scenarios differ; do
      put ui "$name.scenarios" floor "$scenarios"
      put ui "$name.differ" ceiling "$differ"
    done
}

# rsf-client's message layer (docs/client/MESSAGES.md § Gate); sim profile: it runs rsf-server in-process.
check_msg() {
  say "rsf-client msg tests"
  cargo test --profile sim -j 4 -p rsf-client --no-default-features \
    --test msg_registry --test msg_taps --test msg_send --test msg_server -- --nocapture > "$OUT/msg.log" 2>&1
  local rc=$?
  py -3 tools/client-gate/msg.py "$OUT/msg.log" > "$OUT/msg.rows"
  if grep -q $'\tskip\t' "$OUT/msg.rows"; then cat "$OUT/msg.rows" >> "$M"; return; fi
  put_tests msg "$OUT/msg.log" $rc
  cat "$OUT/msg.rows" >> "$M"
}

check_sweep() {
  local so=$T/iter/shader-oracle.exe family slug
  [ -x "$so" ] || { skip sweep "no $so (Windows + D3D11 only)"; return; }
  rm -rf "$OUT/sweep"
  while IFS= read -r family; do
    [ -n "$family" ] || continue
    slug=$(printf %s "$family" | tr -c 'A-Za-z0-9' _)
    say "sweep $family"
    "$so" sweep --family "$family" --sample 10 --out "$OUT/sweep/$slug" > "$OUT/sweep-$slug.log" 2>&1
  done < <(grep -v '^#' data/client-gate/sweep-families.txt)
  if ls "$OUT"/sweep/*/summary.md > /dev/null 2>&1; then
    py -3 tools/client-gate/sweep.py "$OUT/sweep" >> "$M"
  else
    skip sweep "no sweep ran (client install not found?): $(tail -n 1 "$OUT"/sweep-*.log | tail -n 1)"
  fi
}

# Unported deferred shaders drawn through their translated vanilla passes (docs/client/MATERIALS-XLATE.md).
check_xlate() {
  local so=$T/iter/shader-oracle.exe
  [ -x "$so" ] || { skip xlate "no $so (Windows + D3D11 only)"; return; }
  rm -rf "$OUT/xlate"
  say "xlate-sweep"
  "$so" xlate-sweep --sample 10 --out "$OUT/xlate" > "$OUT/xlate.log" 2>&1
  if ls "$OUT"/xlate/*/summary.md > /dev/null 2>&1; then
    py -3 tools/client-gate/sweep.py "$OUT/xlate" --check xlate >> "$M"
  else
    skip xlate "no xlate-sweep ran (client install not found?): $(tail -n 1 "$OUT/xlate.log")"
  fi
}

# The same passes on install meshes, fed what rsf-game feeds them (MATERIALS-XLATE.md § Verification).
check_xmesh() {
  local so=$T/iter/shader-oracle.exe
  [ -x "$so" ] || { skip xmesh "no $so (Windows + D3D11 only)"; return; }
  rm -rf "$OUT/xmesh"
  say "xlate-mesh"
  "$so" xlate-mesh --sample 4 --out "$OUT/xmesh" > "$OUT/xmesh.log" 2>&1
  if ls "$OUT"/xmesh/*/summary.md > /dev/null 2>&1; then
    py -3 tools/client-gate/sweep.py "$OUT/xmesh" --check xmesh >> "$M"
  else
    skip xmesh "no xlate-mesh ran (client install not found?): $(tail -n 1 "$OUT/xmesh.log")"
    return
  fi
  rm -rf "$OUT/xskin"
  say "xlate-mesh --skinned"
  "$so" xlate-mesh --skinned --sample 4 --out "$OUT/xskin" > "$OUT/xskin.log" 2>&1
  if ls "$OUT"/xskin/*/summary.md > /dev/null 2>&1; then
    py -3 tools/client-gate/sweep.py "$OUT/xskin" --check xskin >> "$M"
  else
    skip xskin "no skinned xlate-mesh ran: $(tail -n 1 "$OUT/xskin.log")"
  fi
}

# Fallback shaders' first forward pass, translated, on the oracle's quad (MATERIALS-XLATE.md § Forward).
check_xfwd() {
  local so=$T/iter/shader-oracle.exe
  [ -x "$so" ] || { skip xfwd "no $so (Windows + D3D11 only)"; return; }
  rm -rf "$OUT/xfwd"
  say "xlate-forward"
  "$so" xlate-forward --sample 4 --out "$OUT/xfwd" > "$OUT/xfwd.log" 2>&1
  if ls "$OUT"/xfwd/*/summary.md > /dev/null 2>&1; then
    py -3 tools/client-gate/sweep.py "$OUT/xfwd" --check xfwd --total >> "$M"
  else
    skip xfwd "no xlate-forward ran (client install not found?): $(tail -n 1 "$OUT/xfwd.log")"
  fi
}

# Ours rendered fresh at each surviving vanilla run's matched pose, then statediff per layer and scene.
check_statediff() {
  local game=$T/iter/rsf-game.exe fid=$T/iter/fidelity.exe run label dir scenes layer f scene
  ls -d out/state/$BUILD/run*/vanilla-objects > /dev/null 2>&1 || { skip statediff "no out/state/$BUILD/run* (vanilla state session, docs/client/STATE-DUMP.md)"; return; }
  [ -f "$MAP" ] || { skip statediff "no $MAP"; return; }
  [ $RENDER = 1 ] || { skip statediff "--no-render: ours not dumped"; return; }
  rm -rf "$OUT/state" "$OUT/statediff"
  for run in out/state/$BUILD/run*; do
    label=${run##*/} dir=$OUT/state/$label scenes=$OUT/state/$label/scenes.toml
    mkdir -p "$dir"
    say "statediff $label: render + dump"
    py -3 tools/fidelity/state_match.py data/fidelity/state.toml "$run/vanilla-objects" "$scenes" "$run/vanilla-gpu" > "$dir/match.log" 2>&1 ||
      { put statediff "$label.render_failed" ceiling 1; continue; }
    "$game" --map "$MAP" --fidelity "$scenes" --shot-dir "$dir/shots" --dump-state "$dir" --settle-ms 2000 > "$dir/ours.log" 2>&1 ||
      { put statediff "$label.render_failed" ceiling 1; echo "  rsf-game failed: $(tail -n 2 "$dir/ours.log")"; continue; }
    put statediff "$label.render_failed" ceiling 0
    sed -nE 's/^fidelity: (.+): fallback draws ([0-9]+), translated draws ([0-9]+), forward draws ([0-9]+)\r?$/\1\t\2\t\3\t\4/p' "$dir/ours.log" |
      while IFS=$'\t' read -r scene fallback translated forward; do
        put statediff "$label.$scene.fallback_draws" ceiling "$fallback"
        put statediff "$label.$scene.translated_draws" floor "$translated"
        put statediff "$label.$scene.forward_draws" floor "$forward"
      done
    for layer in objects gpu; do
      for f in "$run"/vanilla-$layer/*.json; do
        case $f in *.meta.json|*/manual-*) continue ;; esac
        scene=$(basename "$f" .json)
        [ -f "$dir/rsf/$scene.json" ] || continue
        "$fid" statediff "$f" "$dir/rsf/$scene.json" --allow data/fidelity/state-allow.toml \
          --out "$OUT/statediff/$label/$layer/$scene" > /dev/null 2>&1 &
      done
    done
    wait
  done
  py -3 tools/client-gate/statediff.py "$OUT/statediff" >> "$M"
}

if want build || want clippy || want test || want sweep || want xlate || want xmesh || want xfwd || want statediff; then
  say "cargo fid ($T)"
  if ! cargo fid $FEATURES > "$OUT/build.log" 2>&1; then
    grep -E '^error' -A 6 "$OUT/build.log" | head -n 30
    echo "client gate: REGRESSION (cargo fid failed: $OUT/build.log)"
    exit 1
  fi
fi
want clippy && check_clippy
want test && check_test
want assets && check_assets
want ui && check_ui
want msg && check_msg
want sweep && check_sweep
want xlate && check_xlate
want xmesh && check_xmesh
want xfwd && check_xfwd
want statediff && check_statediff
py -3 tools/client-gate/ratchet.py "$M" data/client-gate $UPDATE | tee "$OUT/summary.txt"
exit "${PIPESTATUS[0]}"
