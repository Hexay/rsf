#!/usr/bin/env bash
# Compiles and links one overlay crate against an artifact (docs/net/FN-CHECK.md).
# usage: tools/fastloop/ov-build.sh <artifact dir> <checkout> <overlay.rs> <out bin>
# Goes through the checkout's rustc-wrap.sh under its own crate name: a 0.5 GB rustc takes no heavy slot.
set -eu
art=$1 tree=$2 src=$3 bin=$4
export FASTLOOP_TOOL=$art/tool
# bevy's derives read the manifest for their crate paths
export CARGO_MANIFEST_DIR=$tree/crates/rsf-server
ext=()
while IFS=$'\t' read -r name file; do ext+=(--extern "$name=$art/deps/$file"); done <"$art/externs.tsv"
mkdir -p "$bin.inc"
"$tree/tools/rustc-wrap.sh" "$(cd "$tree" && rustup which rustc)" --crate-name rsf_overlay --edition=2024 --crate-type bin "$src" -o "$bin" \
  --cfg 'feature="emit"' -C opt-level=2 -C debug-assertions=on -C codegen-units=256 -C lto=off -C incremental="$bin.inc" \
  -C linker=clang -C link-arg=-fuse-ld=mold -L "dependency=$art/deps" "${ext[@]}"
# which registration each node is (unlink.rs)
grep -q '__DROPS: .*"' "$src" || exit 0
nm "$bin" | grep '11___INVENTORY$' | c++filt >"$bin.nodes"
