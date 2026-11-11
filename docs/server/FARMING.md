# Farming

Growables (`GrowableEntity`, `GrowableGenes`, `GrowableGenetics`) and planters (`PlanterBox`,
`PlanterBoxStatic`), build 26139947. Two halves:

- `crates/rsf-farm` — the port, engine- and server-free: a `Farm` of growables and planters by
  net id, the clock, `Random`, convars and the water-quality queue. Engine reads go through
  `model::Env` (sun raycast, artificial light/heat, climate temperature and rain, outside test,
  splat, biome, water level); what the farm asks of the world comes back as `model::Effect`s.
  Checked bit for bit against vanilla by the trace oracle (`tests/vectors.rs`, `task vectors`).
- `crates/rsf-server/src/farming/` — the server's side: `install` (truth plants.json),
  `server_init` registration, the invokes, `frame` (the queue), `on_kill`, `effects`, `env`,
  `rpc`, `save`.

Data: `out/truth/<build>/plants.json` (`tools/truth` `PlantDump.cs`); planters'
`soilSaturationMax` from entities.json (`truth::base_fields`).

## Ported

| Vanilla | rsf-farm |
|---|---|
| `RunUpdate`, `UpdateAge`, `UpdateHealthAndYield` (non-planter death draw, `ApplyDeathRate`), `UpdateState`, `ChangeState`, `ConsumeWater`, `Fertilize`, `ResetSeason`, `Die` (unparent → `OnParentChanging`) | `growth` |
| `CalculateQualities` (+ `_Water`), light/water/ground/temperature/overall quality, water consumption, `SetMaxGrowingConditions` (god plants) | `quality` |
| `TimeCachedValue` exposures, `GetPlanter`, `PlanterBox.GetSunExposure` / `GetArtificialLightExposure` / `GetPlantTemperature` | `exposure`, `cache` |
| Genes: `GenerateRandom`, `GenerateFavourableGenes`, encoding, `CrossBreed` / `GetDominantGeneWeighting` | `genes`, `growth::cross_breed` |
| `PickFruit`, `GiveFruit`, `TakeClones`, `RemoveDying`, `ForceRemove`, `CanPick` / `CanClone` | `harvest` |
| PlanterBox: `ConsumeWater`, `RefreshGrowables`, the update queue (`RunJob`), `FertilizeGrowables`, `CalculateRainFactor`, splashes, `KillAllPlants` | `planter` |
| `ServerInit`, `OnParentChanging`, `PostServerLoad`, `Load` / `Save` | `lifecycle` |

Server: `RunUpdate` on `InvokeRandomized(planttick, planttick, planttick × 0.1)` and
`CalculateRainFactor` on `(20, 30, 15)` (`deployable::farm::Timer`), the queue drained every frame,
the RPCs (pick/eat/clone/remove-dying and their `*All`, `RPC_RequestQualityUpdate`,
`RPC_RequestSaturationUpdate`), `server.plant*` convars, save/load of `growableEntity` and the
planter's `resource.stage`. Farm draws use one site, `GrowableEntity` (a pinned replay's Unity
state, else the farm's own stream).

## Vectors

`data/vector-probes/farming.toml` + `data/scenarios/farming.txt` (planters large/small/pot, hemp
crossbreeding, corn/potato/pumpkin/berry/sunflower, ground plants, a campfire, waterings,
harvests, forced Dying); capture: `SYSTEM=farming RSF_PROBE_MAX_MB=8000 tools/vectors-run.sh`.
Oracle gotchas:

- Entities are pooled: a destroyed planter is never Unity-null, so `GetPlanter`'s cache sticks; a
  killed entity's net is freed, so vanilla's exit snapshot has no node for it.
- A harvest's `Item.Drop` (no receiver) spawns a `DroppedItem` whose draws and `WaterLevel.Test`s
  are the host's: the oracle replays them (`Env::dropped`).
- Skipped: entities before their Spawn (no net id: the `rsf.plant` parenting runs
  `OnParentChanging` pre-Spawn) and ground plants whose `GetBiomeMaxType` went over its cap.

## Deferred

- Seed placement into planters: `setSocketParent` deployables are not parented
  (`building::build` TODO), so a planted seed grows as a ground plant. Restored saves keep
  their parents.
- `TOD_Sky` sun: `IsNight` is always false and the sun raycast points straight up (needs
  TOD_Sky's latitude/longitude/UTC in truth + `UpdateCelestials`' zenith/azimuth).
- Ceiling lights and `GrowableHeatSource`s (artificial light/temperature = 0); weather rain (0);
  planter fertilizer from its inventory; `PlanterBoxStatic.CreateStaticPlants`; `OnDeployed`'s
  better-genes modifier; admin `GrowAll`/`KillAll`; damage to plants not mirrored into the farm.
- Chicken coops / hatching: not in the farming packet.
