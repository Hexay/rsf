# Events handover (fix-events15)

This is the state of the scheduled-events port (research/porting-plan.md system 6).

Docs:
- docs/server/EVENTS.md: cargo ship, CH47.
- docs/server/BRADLEY.md.
- docs/server/HELI.md.
- docs/physics/PHYSICS.md § Load-time destroys, § Sphere sweeps, § Native oracle.

## Done

- Cargo ship (`events/cargo/`) and CH47 (`events/ch47/`): see EVENTS.md.
- fix-events10–13: load-time destroys, capsule scene layer, `scene-diff`, the Bradley, its road,
  static capsules bit-exact, the native PhysX oracle.
- fix-events14: sphere-vs-box sweeps PhysX-exact (`box-sweep-check`), restored decor scale.
- fix-events15:
  - **Terrain sweeps vs vanilla** (PHYSICS.md § Native oracle, terrain vs vanilla): Unity's live
    `Gu::HeightField` (tools/truth `PxTerrain.cs`, read from the oracle run) keeps height bounds
    [0, max] (flat field + `modifySamples` without shrinking). Ours does the same: hf set 51 % →
    3505/3510 terrain hits exact. `rsf-physics terrain-sweep-check` runs UnityPlayer.so's
    `sweepCapsule_HeightFieldGeom` (0x209df60) on the live heightfield: 0 diffs on 100,000.
  - Heli: `GetThrottleForDistance` widens the `0.05f` constant (flee's last diff).
  - `rsf-physics compare` normalises like `PhysicsOracle` (`new Ray`, then the query).
  - tools/truth references Rust.Localization (MonumentDump didn't build without it).

## World checks

| Check | Score |
|---|---|
| bradley / guns / road | 2065/2065, 429/429, 880/880 |
| bradley crew | 67/730 (first diff: NPC brain, frame 225; NPC agent's) |
| airdrop, cargo, ch47 | exact (67/67, 11763/11763, 6081/6081) |
| heli main / guns / strafe / flee | 1947/2660, 166/166, 313/314, 482/482 |

## Install at merge

- out/truth-stage/events15/cargo.json → out/truth/26139947/cargo.json. It adds `triggerParents`
  (`CargoDump.cs` via `ParentDump`); nothing reads them yet.

## Next

1. **Cargo-ship scientists** (EVENTS.md § Cargo ship). Findings so far:
   - out/events8/cargo1 already dumps them (`ScientistNPC … local`, ship-local poses); the check
     skips them (`event_world.rs` `ship_npc`) and takes them off the ship's `children=`.
   - Vanilla draws: `CargoShip.Spawn` (layout) at f32, then at f64 (1 s, the `SpawnInitial`
     invoke) 15 spawns = layout 1's 15 `NPCSpawner`s (`GetPrefab`, `GetSpawnPoint`,
     `BasePlayer.ServerInit`, `EquipLoadout`, `NPCPlayer.ServerInit`, `QueueRadioChatter`); no
     `GenericSpawnPoint.GetRandomRotation` (randomRot off).
   - Data: cargo.json `spawnGroups` (28 = 13 layout 0 + 15 layout 1; each maxPopulation 1,
     `temporary`, forceInitialSpawn, shouldFillOnSpawn, `$points` chains from `Ship`).
   - Port shape: `spawn_group::npc::dwelling_awake` is the model (groups live per entity, queue
     `SpawnGroup.SpawnInitial` at 1 s), but points must be placed from the ship's pose at
     SpawnInitial time, not at awake (the ship moves). `NPCSpawner.SpawnInitial` returns early
     for `ai.npc_spawn_on_cargo_ship` false; `WaitingForNavMesh` → `LateSpawn` 10 s otherwise
     (check the capture: f64 = no wait).
   - `DropToGround` (terrain clamp, then `GetGroundInfo` 20 m, mask 1235288065) must hit the
     ship's deck: the ship's library colliders (454 parts, `cargoshiptest.prefab`) as entity
     colliders, moved with it. Layout objects are inactive in the prefab, so their colliders
     are not baked.
   - Parenting: `SpawnGroup.Spawn` does not parent; the ship's `TriggerParent`s do (on trigger
     enter). The ship is not in components.json; cargo.json `triggerParents` (staged) has its
     three: `Server/TriggerMain` (MeshCollider trigger, `ParentNPCPlayers`), `TriggerVehicle`,
     `TriggerVehicleBelow` (`Server` is inactive in the prefab).
2. **Terrain sweep order** (PHYSICS.md, shrunk distance): 5 hf probes need the terrain after
   layer-16 statics, the heli main check needs it first (h2 dump 37). Model PhysX's pruner order
   (AABB tree, then the bucket of recently added objects?) before changing `World::cast`.
3. **Heli strafe box**: one dump; vanilla's box takes ≥ 300 from rockets 4786–4788, ours ~118
   (HELI.md known gaps). Per-frame dumps f673–f689 would name the rocket.
4. Heli main from dump 124: h1 `rot.y`/`rot.w` 3 ulps.
5. Remaining capsule misses (12 of 3,041): our lossyScale on mirrored chains.
6. `scene-diff` ours-only: vine trees, oil-rig groups, harbor parts, `autoFindMonument` names.

## Gotchas

- Per-frame dumps: a scenario range needs the step (`33-370/1`).
- Captures need `RSF_DET_RANDLOG=1`, and `RSF_DET_INVOKES=0-<frames>` when invoke order matters.
- The event world checks replay the scenario lines vanilla's log ran, not data/scenarios: a new
  command needs a new capture.
- `rsf.call #<netid> Kill` works in both (save entities keep their net ids).
- `rsf.hit … Explosion` on the Bradley deals 35 % (its protection): 600 raw is 210.
- `tools/fixgate.sh` builds the working tree once it gets the build lock, which can be many
  minutes after you start it. Don't edit crates while it waits.
- A body with interpolation (Bradley): `Update` sees the interpolated pose (BRADLEY.md § Pins).
- The native `sweepCapsuleCapsule`'s first capsule is the shape, the second the swept sphere.
- The native box sweep's distance-0 hits are initial overlaps: Unity drops them.
- `tools/physics-oracle.sh` takes `SAVE=<.sav>` to boot vanilla on a save; each oracle run boots
  fresh dive sites (random junkpiles), so answers near them differ between runs.
- PhysX registers the heightfield sweeps at runtime: the static sweep tables hold an
  "unregistered" stub in the heightfield slot; the real function is in the GOT slot the
  registration function copies from.
- World seed: anything seeded by World.Seed (decor, spawns) at boot needs the real map's
  WorldInfo before `Sim::new`, not after.
