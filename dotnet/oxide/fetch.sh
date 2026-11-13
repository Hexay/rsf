#!/usr/bin/env bash
# Fetches Oxide's MIT sources at the commits Oxide.Rust 2.0.7900 shipped (research/plugins-oxide-recon.md § 1)
# into out/oxide-src/<repo>. Not vendored: third-party, rebuilt from source per pin. Idempotent.
set -euo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd)
dst=$root/out/oxide-src
pins=(
  "Oxide.Common a9da442"
  "Oxide.Core e29afa6"
  "Oxide.CSharp 8c599ee"
  "Oxide.MySql 611f50e"
  "Oxide.Rust 5a033c3"
)
mkdir -p "$dst"
for pin in "${pins[@]}"; do
  read -r repo commit <<<"$pin"
  dir=$dst/$repo
  [ -d "$dir/.git" ] || git clone -q --filter=blob:none --no-checkout "https://github.com/OxideMod/$repo.git" "$dir"
  if [ "$(git -C "$dir" rev-parse --short=7 HEAD 2>/dev/null)" != "$commit" ]; then
    git -C "$dir" fetch -q origin
    git -C "$dir" checkout -q --force "$commit"
  fi
  # Our net9/Cecil-0.11 fixes (dotnet/oxide/patches/<repo>.patch): reset, then apply.
  patch=$root/dotnet/oxide/patches/$repo.patch
  git -C "$dir" checkout -q -- .
  [ -f "$patch" ] && git -C "$dir" apply "$patch"
  echo "$repo $(git -C "$dir" rev-parse --short=7 HEAD)"
done
