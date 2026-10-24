#!/bin/bash
# RenderDoc self-capture of rsf-game offline (docs/client/FIDELITY.md § Self-capture validation):
# trigger.py on rsf-game's own signals, export each scene with its heaviest draws, then the
# per-pass self-check (capture vs --dump-passes of the same run). Run from the repo root.
#   tools/fidelity/rdc/selfcapture.sh [target-dir/profile] [extra rsf-game args...]
# e.g. after `cargo fid`: tools/fidelity/rdc/selfcapture.sh target/iter --world-radius 250
set -u
BIN=${1:-target/iter}; shift || true
O=out/fidelity/rdc-self
RDOC="${RENDERDOC_DIR:-/c/Program Files/RenderDoc}/renderdoccmd.exe"
# wgpu's default DX12 compiler (FXC) made an offline one-scene run 27 s vs 7.5 s with DXC
# (2026-10-24): use the Windows SDK's DXC when present (captured shaders are then DXIL).
DXC_DIR=$(ls -d "/c/Program Files (x86)/Windows Kits/10/bin/"*/x64 2>/dev/null | sort -V | tail -n 1)
if [ -z "${WGPU_DX12_COMPILER:-}" ] && [ -f "$DXC_DIR/dxcompiler.dll" ]; then
  export WGPU_DX12_COMPILER=dxc PATH="$DXC_DIR:$PATH"
fi
[ -f "$O/scenes.toml" ] || { echo "need $O/scenes.toml (a scene file with hold_ms)"; exit 2; }
rm -rf "$O/rdc" "$O/ours" "$O/export"
"$BIN/fidelity.exe" rdc trigger --signals "$O/signal.jsonl" --out "$O/rdc" --timeout 300 > "$O/trigger.out" 2>&1 &
TP=$!
WGPU_BACKEND=${WGPU_BACKEND:-dx12} "$RDOC" capture -w -d "$PWD" "$PWD/$BIN/rsf-game.exe" \
  --map out/m2/proceduralmap.1000.12345.289.map --fidelity "$O/scenes.toml" \
  --shot-dir "$O/ours" --dump-passes --signals "$@" > "$O/game.log" 2>&1
wait $TP; echo "trigger exit $?"; tail -n 3 "$O/trigger.out"
for cap in "$O"/rdc/*.rdc; do
  scene=$(basename "$cap" .rdc)
  "$BIN/fidelity.exe" rdc export "$cap" --out "$O/export/$scene" --draws top:3 | tail -n 2
  [ -f "$O/passes-self.toml" ] && "$BIN/fidelity.exe" passes "$O/export/$scene" "$O/ours" \
    --scene "$scene" --map "$O/passes-self.toml"
done
