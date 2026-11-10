# Dropped items with PhysX (`item_physics::physx`, `+rsf.physx 1`, cargo feature `physx`)

Off by default. The default build does not compile PhysX: rsf-physx is excluded from the
workspace, and the feature needs `out/physx/src` (`tools/physx-fetch.sh`). Build with
`--features physx` on rsf-server (`rsf-server/physx` from tools/replay). The C++ PhysX core
compiles once per OUT_DIR (~1 min); after that, a shim change rebuilds only the shim.

With the flag on, a fresh `WorldItem` launch becomes a PhysX 4.1.2 body instead of the sphere
(docs/server/METABOLISM.md § Dropped items). Corpses and bags keep the sphere. The scene follows
research/physx-spike.md (§ Facts, § Sleep rule) and is created at the first fixed step that has
a body. It holds:
- the terrain heightfield and this map's world-generation meshes,
- map placements, loaded per 32 m cell around each body,
- entity colliders (`EntityColliders`) inside loaded cells, synced every step.

Only layers that collide with layer 31 are added: Unity suppresses every other pair, so those
neither touch nor count toward sleep.

The body is `DroppedItem.SetupRigidbody`'s rigidbody over the item's world model colliders.
Those come from `out/physics/<build>/worldmodels.bin`, baked from every `*.worldmodel.prefab` and generic_world.prefab
(`task physics:worldmodels`), looked up through items.json's `worldModelPrefab`. An item without a world model uses generic_world.prefab. The
scene steps at `FIXED_DT` on `PhysicsClock`. An awake body's pose goes into `Transform`
(rotation through `Quaternion.eulerAngles`), and its position tick sends it.

## Replay reference

In a replay, a fresh item's recorded track (`item_tracks`) is kept as a reference and not
followed. When our body falls asleep, one `physx-rest` log line compares its pose and time
with vanilla's last recorded pose.

### Results (2026-11-10; `replay` with `--server "+rsf.physx 1"`, pins on)

Each window has 16 tracked items:

| Window | Bit-exact rest | < 1 mm | < 1 cm | < 10 cm | Median miss |
|---|---|---|---|---|---|
| itemphys-poses-s10 | 0 | 1 | 2 | 6 | 0.22 m |
| itemphys-poses-s40 | 0 | 1 | 4 | 10 | 0.06 m |

Flight is bit-exact: at the start, every item shares 1–22 of vanilla's samples (median 4–5),
and the paths split at the first contact. Most items land in one pile around (701, -678) and
touch each other. The windows also drop bags and corpses, which are PhysX bodies in vanilla but
spheres here. It is not yet verified whether they touch the pile. Bodies also sleep earlier than vanilla's, which keep
moving until the window's end.

## Not done

- Contacts drive no `PhysicsEffects` and no merges. Replays pin both.
- Water drag and `CheckValidPosition` are not modelled.
- `AdjustCenterOfMassOnDrop` is not applied.
- Staged entity colliders use stage 0.
- Monument entities can be added twice: once as a placement part, once as an entity.
- A saved item gets no body.
- Corpses, bags and vehicles are not bodies. Moving entities are removed and re-added as
  statics, which wakes the bodies that touch them.
- A degenerate convex part fails to cook and is left out. Build 26139947's scrap heli has one.
