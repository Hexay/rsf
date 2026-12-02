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

## Still data-blocked or approximated (not extracted; candidates for a next batch)
- deep_sea_sync.rs: the prefab AnimationCurve. cargo sub_entities_port.rs: IOSubEntitySpawnPos local pose.
- vehicle_hurt.rs: engineLocalOffset (engineWorldCol BoxCollider pose). car_body_live.rs: convex hull cooking.
- io/queues.rs: WaterResourceLocation child offset. init_flags.rs: card reader scene `accessLevel`.
- rsf-ai predator: tiger/jellyfish/turtle state `_Name`s.
