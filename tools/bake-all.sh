#!/bin/sh
# Every per-build out/ artifact rsf-server's default world reads (config::DEFAULT_*,
# occlusion::convars::DEFAULT_GRID_DIR), baked from a Linux vanilla install with placebake and
# rsf-physics. Bakes run one at a time: each holds the install's bundles in memory.
# Needs out/truth/<build>/ (tools/truth-run.sh) and out/m2-<build>/*.map (tools/map-sav.sh).
# usage: [SERVER_DIR=<install>] [FORCE=1] tools/bake-all.sh   (from the checkout root)
. tools/vanilla-lib.sh
build=26139947
[ "$(vanilla_build)" = "$build" ] || die "$SERVER_DIR is build $(vanilla_build), want $build"
[ -d "$SERVER_DIR/Bundles" ] || die "no Bundles in $SERVER_DIR"
truth=out/truth/$build
for f in stringpool.json entities.json building.json; do
  [ -f "$truth/$f" ] || die "no $truth/$f (tools/truth-run.sh)"
done

colliders=out/physics/$build/colliders5.bin
bv4=out/physics/$build/colliders5.bv4
hull=out/physics/$build/colliders5.hull
toggled=out/physics/$build/colliders5.togl
# `task physics:scene` (boots vanilla per world): the road meshes no bundle holds.
scenes="out/m2-$build/proceduralmap.1000.12345.289.map=out/physics/$build/scene.1000.12345.txt
out/m2-$build-2000/proceduralmap.2000.2026.289.map=out/physics/$build/scene.2000.2026.txt"
for s in $scenes; do
  [ -s "${s#*=}" ] || die "no ${s#*=} (task physics:scene)"
done
placement=out/building/$build/placement.json
extra=out/building/$build/extra.json
combat=out/combat/$build/combat.json
explosives=out/combat/$build/explosives.json
corpses=out/combat/$build/corpses.json
climate=out/climate/$build/climate.json
unsaved=$truth/unsaved.json
npczones=$truth/npczones.json
npcshooting=$truth/npcshooting.json
spawnerpaths=$truth/spawnerpaths.json
cargoprefabs=$truth/cargoprefabs.json
trainprefabs=$truth/trainprefabs.json
conversations=$truth/conversations.json
grids=out/occlusion/$build

# Taskfile physics:bake's list: runtime-spawned entity prefixes, baked as dynamic colliders.
prefixes="assets/bundled/prefabs/autospawn/,assets/bundled/prefabs/radtown/,assets/prefabs/player/player.prefab,assets/prefabs/misc/burlap sack/,assets/prefabs/misc/item drop/,assets/prefabs/misc/orebonus/,assets/prefabs/building boat/,assets/prefabs/building core/,assets/prefabs/building/,assets/prefabs/debris/,assets/prefabs/deployable/,assets/prefabs/plants/"
# docs/server/BASE.md: the locks' Deployable, door.key's ItemBlueprint, the fires' heat triggers.
extras="assets/prefabs/locks/keypad/lock.code.prefab,assets/prefabs/locks/keylock/lock.key.prefab,assets/prefabs/locks/keylock/door_key.item.prefab,assets/prefabs/deployable/campfire/campfire.prefab,assets/prefabs/deployable/furnace/furnace.prefab,assets/prefabs/deployable/furnace.large/furnace.large.prefab,assets/prefabs/deployable/playerioents/app/storagemonitor/storagemonitor.deployed.prefab,assets/prefabs/misc/xmas/snow_machine/models/snowmachine.prefab"

# fresh FILE... — every FILE exists and FORCE is unset.
fresh() {
  [ -z "$FORCE" ] || return 1
  for f; do [ -s "$f" ] || return 1; done
}
# step FILE... — starts a bake of FILE... from scratch; made checks it wrote them all (the bakers
# write only on success, and a pipe would hide their exit status).
step() { echo "=== $*"; rm -f "$@"; }
made() { for f; do [ -s "$f" ] || die "$f was not written"; done; }

cargo build --release -j 4 -p placebake -p rsf-physics -p rsf-assets --bin placebake --bin rsf-physics --bin rsf-assets-scan || die "cargo build failed"
bin=${CARGO_TARGET_DIR:-target}/release
placebake() { "$bin/placebake" --bundles "$SERVER_DIR/Bundles" "$@"; }

set -- out/m2-$build/proceduralmap.1000.12345.*.map
map=$1
[ -f "$map" ] || die "no out/m2-$build/proceduralmap.1000.12345.*.map (tools/map-sav.sh)"
grid=$grids/$(basename "$map" .map)_occlusion_3.dat

if ! fresh "$colliders"; then
  step "$colliders"
  "$bin/rsf-physics" bake --install "$SERVER_DIR" --build $build --map "$map" \
    --stringpool "$truth/stringpool.json" --out "$colliders" \
    --entity-prefixes "$prefixes" --entities "$truth/entities.json" \
    $(for s in $scenes; do printf -- '--scene %s ' "$s"; done) | tail -n 7
  made "$colliders"
fi

# Before the .bv4: its trees cover this sidecar's meshes too.
if ! fresh "$toggled" || [ "$colliders" -nt "$toggled" ]; then
  step "$toggled"
  "$bin/rsf-physics" toggles --install "$SERVER_DIR" --library "$colliders" --components "$truth/components.json" --out "$toggled" | tail -n 1
  made "$toggled"
fi

# PhysX's cooked BV4 trees: mesh sphere sweeps visit triangles in their order (docs/physics/PHYSICS.md).
if ! fresh "$bv4" || [ "$colliders" -nt "$bv4" ]; then
  step "$bv4"
  cargo run -q --release -j 4 --manifest-path crates/rsf-physx/Cargo.toml --bin bv4-bake -- --library "$colliders" --out "$bv4" || die "bv4-bake failed"
  made "$bv4"
fi

if ! fresh "$hull" || [ "$colliders" -nt "$hull" ] || [ "$toggled" -nt "$hull" ]; then
  step "$hull"
  cargo run -q --release -j 4 --manifest-path crates/rsf-physx/Cargo.toml --bin hull-bake -- --install "$SERVER_DIR" --library "$colliders" --out "$hull" || die "hull-bake failed"
  made "$hull"
fi

if ! fresh "$placement" "$combat"; then
  step "$placement" "$combat"
  placebake --building "$truth/building.json" --out "$placement" --combat-out "$combat" | cut -c1-300
  made "$placement" "$combat"
fi

if ! fresh "$extra"; then
  step "$extra"
  placebake --extra "$extras" --out "$extra"
  made "$extra"
  grep -q '"missing": \[\]' "$extra" || die "$extra: prefabs missing from the bundles"
fi

if ! fresh "$unsaved"; then
  step "$unsaved"
  "$bin/rsf-assets-scan" "$SERVER_DIR/Bundles" --unsaved "$truth/prefabs.json" --unsaved-out "$unsaved"
  made "$unsaved"
fi

if ! fresh "$npczones"; then
  step "$npczones"
  "$bin/rsf-assets-scan" "$SERVER_DIR/Bundles" --npc-zones "$npczones"
  made "$npczones"
fi

if ! fresh "$npcshooting"; then
  step "$npcshooting"
  "$bin/rsf-assets-scan" "$SERVER_DIR/Bundles" --npc-shooting "$npcshooting"
  made "$npcshooting"
fi

if ! fresh "$spawnerpaths"; then
  step "$spawnerpaths"
  "$bin/rsf-assets-scan" "$SERVER_DIR/Bundles" --spawner-paths "$spawnerpaths"
  made "$spawnerpaths"
fi

if ! fresh "$cargoprefabs"; then
  step "$cargoprefabs"
  "$bin/rsf-assets-scan" "$SERVER_DIR/Bundles" --cargo-prefabs "$cargoprefabs"
  made "$cargoprefabs"
fi

if ! fresh "$trainprefabs"; then
  step "$trainprefabs"
  "$bin/rsf-assets-scan" "$SERVER_DIR/Bundles" --train-prefabs "$trainprefabs"
  made "$trainprefabs"
fi

# the mod's own file: completed in place
if [ -n "$FORCE" ] || ! grep -q '"resultingNodeOptions"' "$conversations"; then
  step "$conversations.new"
  "$bin/rsf-assets-scan" "$SERVER_DIR/Bundles" --conversations "$conversations" --conversations-out "$conversations.new"
  made "$conversations.new"
  mv "$conversations.new" "$conversations"
fi

if ! fresh "$climate"; then
  step "$climate"
  placebake --climate --out "$climate"
  made "$climate"
fi

if ! fresh "$explosives" "$corpses"; then
  step "$explosives" "$corpses"
  placebake --entities "$truth/entities.json" --weapons-out "$explosives" --corpses-out "$corpses" | cut -c1-300
  made "$explosives" "$corpses"
fi

# Vanilla writes the grid at boot into its identity (map-sav.sh's included); we cannot generate it
# (docs/server/OCCLUSION.md), so take it from any identity of this install that has one; FORCE
# never drops it.
if [ ! -s "$grid" ]; then
  echo "=== $grid"
  found=$(ls -t "$SERVER_DIR"/server/*/"$(basename "$grid")" 2>/dev/null | head -n 1)
  if [ -n "$found" ]; then
    mkdir -p "$grids" && cp "$found" "$grid" || die "copy $found failed"
  fi
fi

echo "--- artifacts"
status=0
for f in "$colliders" "$bv4" "$hull" "$placement" "$extra" "$combat" "$explosives" "$corpses" "$climate" "$unsaved" "$npczones" "$npcshooting" "$spawnerpaths" "$cargoprefabs" "$trainprefabs" "$grid"; do
  if [ -s "$f" ]; then
    printf '%-64s %12s bytes\n' "$f" "$(stat -c %s "$f")"
  else
    printf '%-64s %12s\n' "$f" MISSING
    status=1
  fi
done
[ $status -eq 0 ] || die "missing artifacts (occlusion: boot vanilla on $map, see docs/server/OCCLUSION.md)"
