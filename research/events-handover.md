# Events handover (fix-events16)

This is the state of the scheduled-events port (research/porting-plan.md system 6).

Docs:
- docs/server/EVENTS.md: cargo ship (+ scientists), CH47.
- docs/server/BRADLEY.md.
- docs/server/HELI.md.
- docs/physics/PHYSICS.md § Load-time destroys, § Sphere sweeps, § Native oracle.
- research/physx-pruner.md: Unity's scene-query pruners (BVHPruner for statics), order, port plan.

## Done

- Cargo ship (`events/cargo/`) and CH47 (`events/ch47/`): see EVENTS.md.
- fix-events10–15: load-time destroys, capsule scene layer, `scene-diff`, the Bradley, its road,
  static capsules / boxes / terrain sweeps bit-exact, the native PhysX oracle.
- fix-events16:
  - **Cargo-ship scientists** (`spawn_group::anchored`, EVENTS.md § Cargo ship): layout groups
    wake with the layout draw, spawn in reverse dump order at 1 s from the ship's pose, drop onto
    the hull (ship colliders moved there; `instantiate_moved_body`: shapes created at the origin),
    parented at the next fixed step. 5 of 15 local poses bit-exact, 10 ulps off: compared to 1 cm.
  - Event world checks load the building data (deployables' GroundWatch); the stability
    surroundings queue exists without socketed entities (vanilla's is static).
  - Strafe: recaptured as out/heli/strafe3 (per-frame dumps, `Explode`/`OnHealthChanged` probes).
  - Pruner research (goal 3): research/physx-pruner.md. Nothing ported yet.

## World checks

| Check | Score |
|---|---|
| bradley / guns / road | 2065/2065, 429/429, 880/880 |
| bradley crew | 70/726 (first diff: NPC brain) |
| airdrop, cargo, ch47 | 67/67, 19128/19128 (NPC poses to 1 cm), 6081/6081 |
| heli main / guns / strafe3 / flee | 1947/2660, 166/166, 671/677, 482/482 |

## Install at merge

- Nothing new (events15's cargo.json is installed).

## Next

1. **Heli strafe box** (HELI.md known gaps): the splash is exact; vanilla's box dies with no
   explosion the frame after the bot dies (`OnHealthChanged` 181.8 → 0 at depth 0, f700→f701),
   and the dead bot stays in vanilla's dump one frame longer (f700, health 0, lifestate 1). Find
   what notifies the box (probe `GroundWatch.OnPhysicsNeighbourChanged`,
   `DestroyOnGroundMissing.OnGroundMissing`, `BasePlayer` limbo switch at decomp line 11490), then
   match the dead bot's last dump frame.
2. **Pruner order** (research/physx-pruner.md § Port plan): dump the live BVHPruner from a truth
   run (confirm type 3 first), port the b2 tree and its traversal, walk statics in tree order in
   `World::cast`. Goal: the 5 hf probes without losing heli main (1947/2660, h2 dump 37).
3. Cargo NPC poses' last ulps: the deck hits on some hull shapes (pose of the moved body's
   shapes; normals differ at ~1e-9). Layout colliders (inactive in the prefab, not baked) may be
   what vanilla hits.
4. Heli main from dump 124: h1 `rot.y`/`rot.w` 3 ulps.
5. Remaining capsule misses (12 of 3,041): our lossyScale on mirrored chains.
6. `scene-diff` ours-only: vine trees, oil-rig groups, harbor parts, `autoFindMonument` names.

## Gotchas

- Per-frame dumps: a scenario range needs the step (`33-370/1`).
- Captures need `RSF_DET_RANDLOG=1`, and `RSF_DET_INVOKES=0-<frames>` when invoke order matters.
- The event world checks replay the scenario lines vanilla's log ran, not data/scenarios: a new
  command needs a new capture. `RSF_HELI_*` paths must be absolute (the test runs in the crate).
- A tap `ev` dump's lines print before its `scenario fN: rsf.dumpev` line.
- Ship riders appear in the tap dump only once parented (TriggerParent at the next physics step).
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
