# Events handover (fix-events14)

This is the state of the scheduled-events port (research/porting-plan.md system 6).

Docs:
- docs/server/EVENTS.md: cargo ship, CH47.
- docs/server/BRADLEY.md.
- docs/server/HELI.md.
- docs/physics/PHYSICS.md § Load-time destroys, § Sphere sweeps, § Native oracle.

## Done

- Cargo ship (`events/cargo/`) and CH47 (`events/ch47/`): see EVENTS.md.
- fix-events10: load-time destroys in the bake, the PhysX capsule scene layer, `scene-diff`.
- fix-events11: the Bradley (`events/bradley/`, BRADLEY.md).
- fix-events12: `RoadBradleys.RunEvent`, `AvoidObstacles`, Bradley scientists (Bradley side), the
  native PhysX oracle.
- fix-events13: static capsules bit-exact (live PxShapes), Bradley road 880/880.
- fix-events14:
  - **Sphere-vs-box sweeps are PhysX-exact** (`narrow::sphere_box`, `aos`, `simplex`).
    - `sweepCapsule_BoxGeom` → `gjkRaycastPenetration` transcribed with SSE semantics.
    - `rsf-physics box-sweep-check --oracle out/unity-native/physx_oracle` runs UnityPlayer.so's
      own function (0x203a660): 20,000 cases, 0 diffs.
    - Static boxes sit on the actor pose like static capsules (caps set 91.16 → 91.96 % exact).
  - **bradley_crew root cause.** Restored ResourceEntity/BushEntity get their decor scale
    (`populate::apply_restored_scale`, now in `Sim::new` with or without spawn populations). The
    event world checks boot on the real m2 map (`Harness::on_map`); the harness's synthetic seed
    4242 gave the wrong scale. Tree 2340 now = vanilla's 0.7666, and the coax matches.
  - Terrain sweeps vs vanilla measured (PHYSICS.md § Native oracle, terrain vs vanilla). They
    are the strafe/flee first diffs.
  - Cargo `spawnGroups` dumped (`CargoDump.cs`) and staged.

## World checks

| Check | Score |
|---|---|
| bradley / guns | 2065/2065, 429/429 |
| bradley road | 880/880 |
| bradley crew | 67/730; was 36/761 (first diff: NPC brain, frame 225) |
| airdrop, cargo, ch47 | exact (67/67, 11763/11763, 6081/6081) |
| heli main / guns / strafe / flee | 1868/2660, 166/166, 186/314, 249/482 |

## Install at merge

- out/truth-stage/events14/cargo.json → out/truth/26139947/cargo.json. It adds `spawnGroups`;
  nothing reads them yet.

## Next

1. **Terrain sweeps (heli strafe dump 18, flee dump 11, main's seabed cast).**
   - `GetAppropriatePosition`'s cast hits terrain. Ours equals PhysX 4.1.2 source
     (`hf-sweep-check --one "ox oy oz dx dy dz r max"`), but vanilla doesn't.
   - The oracle set is out/events14/hf (`rsf-physics compare --probes … --answers …`): 51 % exact
     as is, 62.7 % without the `tnear > 10` shift (strafe cast probe 0 exact then).
   - Suspect the heightfield's world bounds in `scene_clip`: Unity may create the PxHeightField
     and then `modifySamples` without shrinking bounds, or pad them.
   - Fit the bounds top/bottom on the down probes, or build a native oracle (slot 6 of the capsule
     sweep table, needs a Gu::HeightField).
2. **Bradley crew**: from frame 225 ours draws `ScientistNPC.EquipWeapon` and vanilla doesn't
   (NPC brain, NPC agent's area).
3. **Cargo-ship scientists**: spawn groups as staged (EVENTS.md § Cargo ship): NPCSpawner per
   layout on activation, `SpawnInitial` at 1 s, `GenericSpawnPoint.dropToGround` onto the hull,
   `TriggerParent` local space. Needs a new cargo capture with the scientists in the dumps.
4. Remaining capsule misses (12 of 3,041): our lossyScale on mirrored chains.
5. `scene-diff` ours-only: vine trees, oil-rig groups, harbor parts, `autoFindMonument` names.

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
- `tools/physics-oracle.sh` takes `SAVE=<.sav>` to boot vanilla on a save.
- World seed: anything seeded by World.Seed (decor, spawns) at boot needs the real map's
  WorldInfo before `Sim::new`, not after.
