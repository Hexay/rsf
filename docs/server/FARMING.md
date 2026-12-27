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
| `PickFruit`, `GiveFruit`, `RandomItemDispenser.DistributeItems` (worm/grub, chances from truth components.json via `Plants::add_dispensers`), `TakeClones`, `RemoveDying`, `ForceRemove`, `CanPick` / `CanClone` | `harvest` |
| PlanterBox: `ConsumeWater`, `RefreshGrowables`, the update queue (`RunJob`), `FertilizeGrowables`, `CalculateRainFactor`, splashes, `KillAllPlants` | `planter` |
| `ServerInit`, `OnParentChanging`, `PostServerLoad`, `Load` / `Save` | `lifecycle` |

Server: `RunUpdate` on `InvokeRandomized(planttick, planttick, planttick × 0.1)` and
`CalculateRainFactor` on `(20, 30, 15)` (`deployable::farm::Timer`), the queue drained every frame,
the RPCs (pick/eat/clone/remove-dying and their `*All`, `RPC_RequestQualityUpdate`,
`RPC_RequestSaturationUpdate`), `server.plant*` convars, save/load of `growableEntity` and the
planter's `resource.stage`. Farm draws use the farm's own stream; a replay's gene and dispenser
draws run on vanilla's recorded states (`farming::recorded`).

Server-side inputs and entry points:

- Seeds: `Planner.DoBuild` spawns, then `SetParent`s onto a planter (`farming::parent`; a
  `base::slots::Child`, parent-local pose on the wire), then `ReceiveInstanceData` (genes), then
  `OnDeployed`'s `Farming_BetterGenes` (a tea: `GenerateFavourableGenes` on the farm's stream when
  the seed had no instance data; `farming::on_deployed_genes`, not vector-checked).
- Sun: `metabolism::sun` ports `TOD_Sky.UpdateCelestials` (zenith/azimuth → `IsNight`, the sun's
  world position for `SunRaycast`) from truth `tod.json` (`TodDump.cs`: World lat/long/UTC, the
  dome pose, an oracle table; 572/576 samples bit-exact, see the module doc).
- Splashes: thrown water and water guns reach planters (`liquid/splash.rs`: salt water empties,
  radioactive kills every plant; LOS from the planter + up); not world-checked. Sprinklers wait on
  the fluid IO network.
- Artificial light: a ceiling light with `On` within `server.ceilinglightgrowablerange`, measured
  to the closest point of the light's world bounds (`SqrDistance`), no LOS;
  temperature: `GrowableHeatSource`s (plants.json `heatSources`) with `On`
  (`farming::artificial`; power itself is the IO layer's).
- Rain: `Climate.GetRain` from the `weather.rain` override only (weather presets not modelled).
- Fertilizer: the planter's loot inventory, synced before `OnParentChanging` and on a fertilizer
  deposit; `UseFertilizer` takes one from the slot (`farming::fertilizer`).
- `PlanterBoxStatic.CreateStaticPlants` every `respawnCheckTimer` (sockets: plants.json
  `staticPlanters`; spawnlist: entities.json); `growableentity.growall` / `killall`; damage
  (`combat::hurt::set_health`) mirrored into the farm.
- `+rsf.scenario <file>` (`crate::scenario`) runs data/scenarios/farming.txt on ours (with
  `+rsf.lockstep 0.03125` and `+rsf.persist`; `rsf.end` saves and exits) for a world compare
  against `tools/determinism-run.sh` with `RSF_SCENARIO`; diff with `replay statediff` and an
  idmap from both logs' `rsf.spawn|plant <tag> = <id>` (a stale `+rsf.persist` file is loaded:
  delete it first). 2026-11-11: survivors' poses within 8 ulps; genes (unpinned
  `GrowableGenes.GenerateRandom`), so yield/water/stage, differ; `totalAge` 2–5 runs behind
  (unpinned jitter). A plant's kill queues `NotifyNeighbours` over its bounds
  (`BaseCombatEntity.UpdateSurroundingsOnDestroy`); the planter's GroundWatch then fails (at
  the scenario spots; which check fails is not traced) and
  `DestroyOnGroundMissing` gibs it with its plants, as vanilla (frames 2600/5600). A planted
  seed's `Transform` holds its world pose (`entity::bounds::WorldTransform`), so its bounds are
  not re-parented. 2026-11-18 (gf11, master e21ff79b): farming.txt and farming-animals.txt world
  checks have no farm field in `replay statediff` (out/det/gf11/f1, f2).
- A restored plant's unsaved `terrainTypeValue`/`underWater` (`quality::restore_ground_caches`):
  vanilla's live plant holds them from its first check; without it a ground plant's
  GroundQuality used terrain 0 (deaths3-mountpickup-s33 corn: stageAge 165.7 vs 185.3). Probe:
  `data/repro/farm-ground.txt` with `data/probes-farmyield.toml`.
- Under `+rsf.lockstep` the farm draws from the shared stream (`farming::draws` lends it with a
  seeker): each draw is keyed by vanilla's method (`GrowableEntity.UpdateHealthAndYield`,
  `GrowableGenes.Pick*GeneType`, `RandomItemDispenser.TryAward`), so `+rsf.detfill` positions it
  on vanilla's census state; `TimeCachedValue.Get` draws are unkeyed (the census can't patch the
  generic method: its draws sit in the caller's span, after the jitter). RunUpdate and
  CalculateRainFactor run on lockstep's `InvokeHandler` (vanilla's due grid, keyed DoTick jitter;
  `farming::invokes`), ours' timers otherwise. 2026-11-13 (out/det/gf6-farm-vanilla): every one of
  vanilla's 371 farm draws made on its state. 2026-11-14 (vanilla out/det/gf8-farm-vanilla with
  `data/probes-farmyield.toml`, ours out/det/gf8/c5): every growable's per-tick
  `UpdateHealthAndYield` inputs bit-exact, no farm field in `replay statediff`. What it took:
  - A fresh growable's `Restored` is its network template, not a restore (`save::saved_growable`
    needs the growable message): ServerInit's `CalculateQualities` (own caches) runs before
    `OnParentChanging`'s (the planter's), so each unkeyed TCV draw lands on vanilla's cache.
  - The growable queue (`farming::frame`) runs in ServerMgr.Update's slot (after ServerCycle's
    `RefreshColliderSize`, before LateUpdate's invokes): its `CalculateWaterConsumption` refreshes
    the planter's `plantTemperature` there. Its unkeyed TCV draws take the frame's last run of
    untaken `ServerMgr.Update`-keyed census draws (`rand::shared::queue_draws`): the queue runs
    after the AI / turret / FSM queues, so an animal or dropped item nearby no longer shifts them
    (`data/scenarios/farming-animals.txt`, 2026-11-16: farm bit-exact). Open: the queue's TCV
    refresh frames differ from vanilla's (2 of 22 coincide); no output effect seen.
  - `Climate.GetTemperature`'s hour: lockstep starts `TOD_Time.timeFraction` at vanilla's
    (det.jsonl start `todfrac`) and steps it with dt 0 on the start frame, so the 1-in-16 frames
    without a TOD step are vanilla's. Same-frame RunUpdates take vanilla's list order
    (`InvokeOrder` from det-invokes.txt), so a planter's water goes to its plants in vanilla's order.

## Pins

A restored plant's `RunUpdate` phase is not saved. A replay pins it (`rsf.pins` `plant_ticks`,
tools/replay plant_ticks.rs → `farming::pins`): per plant uid, the times its snapshot's
`totalAge` moved. When the pins' clock starts, and after each run, ours schedules the next run at
the first recorded one past its own age, 62.5 ms ahead of the snapshot (half an update batch);
past the recording it keeps `planttick` + jitter.

A restored `FarmableAnimal`'s 1 s `QueueHappinessTick` phase and health check are not saved
either (`rsf.pins` `chicken_ticks`, tools/replay chicken_ticks.rs → `deployable::farm::pins`):
per animal uid, its snapshots whose stats moved, `[t, health, hunger, thirst, love, sunlight]`.
Each snapshot's hunger gives the seconds deducted since the first snapshot's last tick, so
`t − deducted` is that tick plus the snapshot's lag behind a tick; its minimum is the grid, and
the first snapshot on it went out in a tick's frame (the health check's `Heal`/`Hurt` update).
When the pins' clock starts, ours' repeat moves onto that grid, `lastHappinessTick` onto the grid
point at or before it, and the health check onto that tick. A fit stops at the first rise
(eating, petting); an animal no client saw keeps the load's phase, and so does an ambiguous fit:
a minimum no second estimate confirms within a tick frame, or one after the first snapshot
(drops-backpack-s9 chicken 33699: every snapshot ~70 ms behind its tick, so the minimum was
late and 184 ulps off; sja2-firespread-s35 36149: one estimate, 1 ulp off). New captures also record each
`TickHappiness` job (ClockTap `happiness`, `lastHappinessTick`), not consumed yet.

## Vectors

`data/vector-probes/farming.toml` + `data/scenarios/farming.txt` (planters large/small/pot, hemp
crossbreeding, corn/potato/pumpkin/berry/sunflower, ground plants, a campfire, waterings,
harvests, forced Dying); capture: `SYSTEM=farming RSF_PROBE_MAX_MB=8000 tools/vectors-run.sh`.
Oracle gotchas:

- Entities are pooled: a destroyed planter is never Unity-null, so `GetPlanter`'s cache sticks; a
  killed entity's net is freed, so vanilla's exit snapshot has no node for it.
- A harvest's `Item.Drop` (no receiver) spawns a `DroppedItem` whose draws and `WaterLevel.Test`s
  are the host's: the oracle replays them (`Env::dropped`).
- Skipped: ground plants whose `GetBiomeMaxType` went over its cap. (Captures before
  `rsf.plant` spawned before parenting also skip pre-Spawn entities.)

## Deferred

- Weather presets (`Climate.WeatherState` without an override), deep-sea static planters,
  `IOEntity.IsPowered` for heat sources (the `On` flag stands in).
- `SetParent` of other `setSocketParent` deployables onto building blocks (`building::build`).
- Chicken coops / hatching: not in the farming packet.
