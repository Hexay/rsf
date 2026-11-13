# Electricity handover (fix-io8)

Branch `fix-io8` (worktree `/srv/agents/work/rf-io6`), from fix-io7 + master. Every port carries
`/// port:`; IO ports are checked by `cargo test -p rsf-io --test vectors` (dirs `data/vectors`,
`io-queues`, `io-logic`, `io-devices`, `io-kinetic`, `io-climate`; `RSF_IO_VECTORS=<dir>` runs
one, `RSF_WEATHER=<weather.json>` feeds the Climate port), CCTV identifiers by `cargo test -p
rsf-deploy --test vectors`, CCTV aim by `cargo test -p rsf-server --lib cctv_aim`. Earlier work:
git history of this file.

## Done (fix-io8)

1. **Climate weather state** (census #4–6, #22–23; docs/server/WEATHER.md): `rsf_io::climate`
   (Climate.Update preset pick/fade/override, getters), server `metabolism/weather.rs` (reads it
   at the live TOD clock) + `metabolism/rain_grace.rs` (Restore from EnvSync's
   `rainGraceStartTicks`, 10 s check). Presets: truth `weather.json` (tools/truth
   `WeatherDump.cs`). `env.time` now sets `Cycle.Hour` (`TodClock::set_hour`; it only replied
   before). Vectors `data/vectors/io-climate` 68/68 (GetFog/GetRain/GetSnow 51, CollectWater 17);
   world check `data/scenarios/io-climate.txt`: both catchers' water equal vanilla's.

## Open (next, by census calls; ModularCarGarage = vehicles agent)

- **BiofuelGenerator** (#31–35; scoped, not ported). ContainerIOEntity: 4 slots (0–2 food, 3
  lowgradefuel); truth entities.json has `processInterval` 36, `caloriesPerFuel` 40,
  `fuelPerStir` 150, `powerConsumption` 5, `wasteItems` (horsedung, spoiled.produce); items.json
  has `biofuelCalories`/`overrideBiofuelCalories`/`ItemModCompostable` (calories otherwise =
  ItemModConsumable's Calories effect). Pieces: rsf-io Kind (`ConsumptionAmount` 5,
  `DesiredPower` 0 unless Reserved3, passthrough slot 0 = 1 when powered and Reserved4,
  `UpdateHasPower` → `UpdateProcessingProgress`); `ProcessFood` invoke (`InvokeRandomized(1, 1,
  0.5)`: a Random draw per repeat), `OutputProcessedFuel`, `SetStirred`, item `cookTimeLeft` and
  `Cooking` flag, `OnItemAddedOrRemoved`/`OnFoodAdded`, `CanAcceptItem`; auto-saved sync vars
  StirCharge (0), ProcessedFuel (1); stir mount child (`biofuel_generator.stirmount.prefab`,
  spawned unless loading) and `RPC_Stir` (MaxDistance 3, mount, 10 s progress,
  `rpc_timer_forgiveness`, `HasStirFloor` trace mask 1503764737). Scenario: wire a generator,
  `rsf.give` food, `rsf.call SetStirred true` (skips the mount).
- **PowergridManager** (#7 `Server_GetPowerPlantInsertedFuses`; scoped, no server entity yet):
  a point entity; statics `insertedFuses` (fuse box + item, order saved as
  `powergridManager.fuseItemIds`, restored at PostServerLoad), `fuseSocketsCount` (sum of
  `PowergridFuseBox.GetMaxNoOfFuses`), `powergridEntities` sorted by distance to the power plant
  (`GetPowerPlantPosition`: mean of `MonumentInfo.IsPowerPlant` positions) feeding
  `PowergridStageChangeWorkQueue`. `ServerTick` every frame: stage =
  `PowergridStageConfig.GetStageForFuseCount(inserted + Powergrid.simulatePowerPlantFuses)`
  (needs the stage config in truth), `On` flag, restart the work queue, fuse boxes'
  `Server_OnPowergridStageChanged`. `ServerFuseDeteriorationTick` (`InvokeRandomized(1, 1,
  0.015)`): the `fuseFullDecayCount` lowest-condition fuses at full rate, the rest at
  `Lerp(slowMin, slowMax, Wanghash01(uid))`, × pop scale. `Server_GetCurrentPowerlineEnergy`
  (PowergridIOAccessPoint passthrough) = `Lerp(5, 50, (n − 1)/(sockets − 1))`; rsf-io's
  `powerline_energy` is the hook. ServerInit spawns the powerline access points on a fresh world.
  Readers: PowergridIOAccessPoint, Marketplace, ElectricGenerator stages. Decompile:
  PowergridManager.cs 696, PowergridFuseBox.cs 346, PowergridStageChangeWorkQueue.cs 161.
- **CCTV `ServerTick`** (#16–17, #19): `UpdateRotation` moves server-only transforms; observable
  only through `Locked` while viewed (`Reserved5`), which needs ComputerStation viewing. Also:
  `Hurt` → `TryDisableCamera`, CargoShip camera aim, AutoTurret/Drone registry members.
- **Splash**: trigger contents (players, `TriggerSplashable` LOS), torches, paddling pools,
  beehives, `CanEverSplashEntity`'s IO-connected test, `Hurt(DecayPerSplash)`, the save cache.
- Weather: DeepSea weather/portals, `InitRainGracePeriod` on a fresh world (no TOD clock without
  a save), the grace convar's cfg persistence.
- Not ported: `WaterCatcher.CheckPushLiquid`'s prefabID 2150367216 stop, crude limits, oil pump
  warm-up, `OpenTap`, `ConsiderConnectedTo`, WaterResourceLocation's offset.

## Gate state

`tools/fixgate.sh` green at b5cbc336 (out/gate/rf-io6-20261113-142257): porttags, tests,
clippy, regress 165/165 (ALL selected: the replay binary links rsf-io's `climate.rs`). That
gate ran on the installed truth (no weather.json: overrides-only weather), but with `env.time`
now live. Same binary with `RSF_REGRESS_TRUTH=out/truth-stage/io9/truth` (weather.json
installed): 165/165 pass, no entry moved (out/gate/rf-io6-weather-truth-regress.txt).

## Install at merge

- `out/truth-stage/io9/weather/weather.json` → `out/truth/26139947/weather.json` (new file; the
  full staged dir for `RSF_REGRESS_TRUTH` is `out/truth-stage/io9/truth`). Until installed the
  server keeps the overrides-only weather and the io-climate vectors skip.
- New vanilla captures (mine): `out/vectors/io-climate` (vectors), `out/vectors/io-climate-1`
  (world check reference). The `26139947-io6` install clone is deleted (reclone with
  `cp -a --reflink=always` for new captures).
