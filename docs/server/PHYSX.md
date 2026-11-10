# Dropped bodies with PhysX (`item_physics::physx`, `+rsf.physx 1`, cargo feature `physx`)

Off by default. The default build does not compile PhysX: rsf-physx is excluded from the
workspace, and the feature needs `out/physx/src` (`tools/physx-fetch.sh`). Build with
`--features physx` on rsf-server (`rsf-server/physx` from tools/replay). The C++ PhysX core
compiles once per OUT_DIR (~1 min); after that, a shim change rebuilds only the shim.

With the flag on, these are PhysX 4.1.2 bodies instead of the sphere
(docs/server/METABOLISM.md § Dropped items), with vanilla's Rigidbody and colliders (`kinds`):
- a `WorldItem` launch: `DroppedItem.SetupRigidbody` over the item's world model, layer 31;
- a `DroppedItemContainer` (bag): the prefab's Rigidbody (mass 1, damping 1/3, ContinuousDynamic)
  over its library colliders;
- a `BaseCorpse` with a `corpses.json` box: `SetupRigidBody`'s box, mass 10, damping 0.5/0.5.
  Its launch draws (`Vector3Ex.Range`) are not recorded: it starts at their mean, `(0, 1, 0)`.

Saved bodies of these types join asleep, where they lie, once their cell is loaded.

The scene follows research/physx-spike.md (§ Facts, § Sleep rule) and is created at the first
fixed step that has a body. It holds:
- the terrain heightfield and this map's world-generation meshes,
- map placements, loaded per 32 m cell around each body,
- entity colliders (`EntityColliders`) inside loaded cells, synced every step. A moved entity's
  actors get `setGlobalPose`, as Unity syncs a moved static collider (no wake).

Only layers that collide with layer 31 are added: Unity suppresses every other pair, so those
neither touch nor count toward sleep.

World models come from `out/physics/<build>/worldmodels.bin`, baked from every
`*.worldmodel.prefab` and generic_world.prefab (`task physics:worldmodels`), looked up through
items.json's `worldModelPrefab`. An item without a world model uses generic_world.prefab; one
without colliders is left where it is (`PhysxBody::Left`). The scene steps at `FIXED_DT` on
`PhysicsClock`. An awake body's pose goes into `Transform` (rotation through
`Quaternion.eulerAngles`), and its position tick sends it.

## Buoyancy wakes (`buoyancy`)

`Buoyancy.CheckSleepState` runs on bags and corpses every 5 ± 1 s. It puts a sleeping body to
sleep and disables itself; at the next check, with a player within 100 m, it calls
`Rigidbody.WakeUp`. So a resting bag stirs about every 10 s, and so does whatever touches it.
That is why vanilla's bodies keep moving to a window's end. The interval draws are unrecorded:
a replay wakes a bag or corpse where its recorded track starts moving after ≥ 0.6 s at rest.
Without a replay, wakes are not modelled.

## Replay reference

In a replay, a body's recorded track (`item_tracks`) is kept as a reference and not followed
(a saved body's from when PhysX takes it). When our body falls asleep, one `physx-rest` log line
compares its pose and time with vanilla's last recorded pose. Target `physx_trace` (debug) logs
each add, each awake body's step and each entity's statics.

### Results (2026-11-10; `replay` with `--server "+rsf.physx 1"`, pins on)

Dropped items (generic_world) per window, last rest against vanilla's last pose; c2c44b0 → now:

| Window | Items | Bit-exact | < 1 mm | < 1 cm | < 10 cm | Median miss |
|---|---|---|---|---|---|---|
| itemphys-poses-s10 | 16 | 0 → 0 | 1 → 0 | 2 → 3 | 5 → 7 | 0.255 → 0.215 m |
| itemphys-poses-s40 | 16 | 0 → 0 | 1 → 1 | 4 → 5 | 10 → 9 | 0.061 → 0.061 m |
| deaths-woundroll-s15 | 13 | 0 → 0 | 2 → 2 | 4 → 4 | 6 → 5 | 0.140 → 0.140 m |
| combat-kill-s3 | 18 → 20 | 0 → 0 | 0 → 0 | 9 → 9 | 14 → 16 | 0.015 → 0.015 m |
| drops-backpack-s9 | 0 → 2 | – → 0 | – → 1 | – → 2 | – → 2 | – → 0.003 m |

Bags (new): s10 12 (median 2 mm, 9 < 1 cm), s15 8 (median 2 mm), s9 2 (1 bit-exact).
Corpses (new): s9 6 (5 < 1 cm), s10 4, s3 13 (median ~0.5 m: the launch draws).

Where paths split (s10, research/physx-spike.md § Stage 6): the window's first drops leave
with the wrong yaw (hidden `eyes.bodyRotation`), and every later item lands on a pile shaped by
them, by corpses with unrecorded launches, and by saved bags whose exact quaternions the save
does not hold.

## Not done

- Contacts drive no `PhysicsEffects` and no merges. Replays pin both.
- Water drag and `CheckValidPosition` are not modelled.
- `AdjustCenterOfMassOnDrop` is not applied.
- Staged entity colliders use stage 0.
- Monument entities can be added twice: once as a placement part, once as an entity.
- Vehicles are not bodies. Entity colliders under a kinematic Rigidbody are statics here.
- A degenerate convex part fails to cook and is left out. Build 26139947's scrap heli has one.
