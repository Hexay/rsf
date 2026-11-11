#!/bin/sh
# Fetches NVIDIA PhysX 4.1.2 (branch 4.1, the version in Unity 6000.3's UnityPlayer) into
# out/physx/src for crates/rsf-physx (sparse: sources and headers only, ~22 MB).
set -eu
dst=${1:-out/physx/src}
[ -d "$dst/physx/source" ] && { echo "$dst already present"; exit 0; }
git clone -q --depth 1 --filter=blob:none --sparse -b 4.1 https://github.com/NVIDIAGameWorks/PhysX.git "$dst"
git -C "$dst" sparse-checkout set physx/source physx/include pxshared/include
grep -q 'PX_PHYSICS_VERSION_BUGFIX 2' "$dst/physx/include/PxPhysicsVersion.h" || { echo "not PhysX 4.1.2" >&2; exit 1; }
echo "PhysX 4.1.2 at $dst ($(git -C "$dst" rev-parse HEAD))"
