# truthdata handover

Task: truth still blocking ported fns (port queue `--ready --top 80`, research/queue-handover.md § Skipped).
Data only; fix-queue ports and wires.

## Added (tools/truth, docs/truth/TRUTH-EXTRACTOR.md § Files)
- `spawnpoints.<size>.<seed>.json` → `truth::spawn_points::SpawnPointRegistry` (ConvarControlledSpawnPointPopulation).
- `envvolumes.<size>.<seed>.json`, `envvolumes.json` → `truth::env_volumes` (EnvironmentManager.Check).
- `colorswap.json` → `truth::color_swap::ColorSwapLookup` (SprayCanColorChangeEntityComponent.Server_UpdateColor).
- `monumenttags.<size>.<seed>.json` gains `displayToken`/`displayEnglish` → `MonumentTags.display`.

## Findings
- Sidings (`TrainTrackSpline.SidingSplines`, above-ground rail): empty on both dumped worlds, so
  ConvarControlledSpawnPopulationRail.GetSpawnPosOverride is false there (no data needed).
- Typed spawn points: 2000/2026 has 21 Motorbike VehicleSpawnPoints (boot = dump order); 1000/12345 none.
- HumanNPC display name is code (static Phrases on ScientistNPC/TunnelDweller/UnderwaterDweller), not data.
- Stale "truth lacks X" TODOs (data already in entities/items/gen2.json): `faction`, `eyeCenterOverride`,
  `canBeUsedWithShield`, ItemModContainer `worldWeightScale`/`maxWeight`, `preventsMounting`, Scientist2 senses.

## Held: trains.2000.2026.json
Staged at out/truth-stage/truthdata/trains.2000.2026.json.held (369 splines). Installing it turns 2–4
train_signal_lights_b from Red (vanilla) to Yellow on 202 entries (A/B: out/truth-stage/truthdata/ab-data-trains):
vanilla's signals are occupied by underground workcarts spawned at boot and never saved (fix-queue); ours
spawns none. Install with that spawn path, after a re-A/B.
A/B of everything else staged (trial out/truth-stage/truthdata/26139947, no trains file): 232/232 same.

## Batch 2 (fix-truthdata2)
- `basefields.json` → `truth::prefab_base::PrefabBaseFields`: BaseEntity/BaseNetworkable fields per prefab
  (`syncPosition`; `enableSaving` = unsaved.json on all 334). workcart.entity.prefab: enableSaving false, syncPosition true.
- `fieldposes.json` → `truth::field_poses::FieldPoses`: Component-typed fields' root-relative poses + collider shapes.
  Covers vehicle_hurt.rs `engineWorldCol` (engineLocalOffset), cargo `IOSubEntitySpawnPos` (local y 0.02),
  ConstructableEntity `trigger` (a box; repair_construct.rs), HBHFSensor `myTrigger` (sphere r 13 = detector.rs's
  constant). io/queues.rs: `WaterResourceLocation` is the pump root itself (offset 0; the TODO is moot).
- `clothingmovement.json` → `truth::clothing_movement::ClothingMovements` (fix-queue's UpdateMoveSpeedFromClothing):
  DivingFins 0.35/1.5, HeavyArmor Chest 0.2, Head 0.1, Legs 0.1 (speedReduction/waterSpeedBonus).
- More stale TODOs: deep_sea_sync.rs `EndWipeProgressToWeatherLerp` (entities.json), predator tiger/jellyfish/
  turtle `_Name`s (gen2.json), player_clothing.rs ItemModWearable / ItemModContainerArmorSlot (items.json).

## Still data-blocked (not extracted)
- car_body_live.rs: a convex MeshCollider's cooked hull (needs a PhysX cooking oracle).
- init_flags.rs card reader `accessLevel`: served by mapspawn.json flags already.
