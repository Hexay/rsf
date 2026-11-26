# Deployables: fluid network and kinetic path

Index and graph core: DEPLOYABLES.md § IO graph. Electrical devices: DEPLOYABLES-DEVICES.md.

## Fluid network

- Fluid network (rsf-io `liquid*.rs`, `fluid.rs`, `catcher.rs`, `pump.rs`, `sprinkler.rs`):
  LiquidContainer / WaterCatcher / WaterPump are `Kind::Liquid` nodes holding their one-slot
  inventory (`Liquid::item`; liquids stack to the container's `maxStackSize`; `Item.Remove` is
  deferred to `liquid::do_removes` at frame start). Drains (`UpdateDrainAmount` → `DeductFuel`
  1/s onto On consumers via `SetFuelType`), autofill pushes (`UpdatePushLiquidTargets`, every
  `autofillTickRate` ± 20 %, 10 s after an item arrives), the catcher's push-first `AddResource`
  and climate collect (`Env::climate`, `is_outside`; rates 0.25/2/500/0.5 × `maxItemToCreate`),
  the pump (`OnFlagsChanged` on HasPower → `CreateWater`, `Env::water_at`), the sprinkler
  (`RefreshSprinklerState`, `DoSplash` over `Env::splash_candidates` / `wants_splash` /
  `do_splash`). Fluid outputs pass nothing uphill of their handle (`AllowLiquidPassthrough`,
  threshold 1 m; powered containers disregard gravity). A FluidSplitter is a `Splitter`.
  Server (`io/liquid.rs`): `Liquid::item` and the `LootInventory` slot 0 are kept equal — graph
  changes written back after each graph call (a new item takes its uid there), player moves
  polled per frame into `liquid::set_item`; a restored container seeds the node silently, a fresh
  one's `startingAmount` item runs `OnItemAddedOrRemoved`. Oil pumps save/load
  `savedOilProductionWarmUp` (genericFloat1; the warm-up is not ported). The server `Env` answers
  `Climate.GetFog/GetRain/GetSnow` (docs/server/WEATHER.md), `TestIsOutside` (SphereCast up, mask 161546513) and `water_at` (the pump's
  origin). Sprinkler splash targets (`io/splash.rs`): `SplashableGrid` (planters, and
  `io/splash_targets.rs`: BaseOven, Candle, DeployableSiegeExplosive, SprayCanSpray, which join
  only on OnDeployed / PostServerLoad — a bare spawn never does) around the
  moved `DynamicSplashTrigger` (capsule r 3, h 1; Eyes (0, 0.5, 0); both from io-kinetic's
  recorded state), kept when the trigger's OBB meets their `WorldSpaceBounds`; planters take
  `PlanterBox.WantsSplash/DoSplash` (rsf-farm); `IsVisible` resolves non-IO targets by net id.
  `Sprinkler.Save/Load` keep `currentFuelType`. Not modelled: the trigger's contents (players),
  torches, paddling pools, beehives, a tilted sprinkler's trigger bounds. `LiquidContainer`
  writes its `WaterLevel` auto-save sync var (`io/liquid.rs` `refresh_water_level`); the
  scenario's `rsf.wire` is `ConnectTo`'s 3-argument overload (`wire::connect_plain`: origin and
  line-end rotation saved).
- Splash world check: `data/scenarios/io-splash.txt` (`rsf.wire` runs under
  `+rsf.scenario` too) on vanilla (`OUT=out/vectors/io-splash FRAMES=1600 RSF_SCENARIO=…
  tools/locked.sh vanilla sh tools/determinism-run.sh`) and ours (`+rsf.lockstep 0.03125
  +rsf.detfill/detids out/vectors/io-splash +rsf.scenario … +rsf.persist <f>`), then
  `replay statediff <det-end.sav> <f> --show <id>`: the in-reach planter 285 (19 splashes of 15)
  on both, the edge and far ones 0, sprinklers equal. Vanilla's disk save reuses the save cache, so
  the scenario calls `SendNetworkUpdate` on the planters first (see the scenario header).
  `data/scenarios/io-splash2.txt` (vanilla `out/vectors/io-splash2`, FRAMES=1200, with
  `RSF_DET_RANDLOG=1`): the registered campfire, candle and siege explosive put out,
  the unregistered campfire still cooking, the catcher (syncVars, output origin and rotation) and
  sprinkler equal vanilla's; only the charcoal's item uid differs.
- WaterTreatmentWaterTank (`rsf_io::tank`, `Kind::Tank`): the gearbox's kinetic IOInput raises
  Pressure up to `maximumPressure`, and it decays 10 s after the last rise. TickWaterPressure
  (5 s) sets the flow rate and On, and the broadcast Refresh (`rsf_io::treatment`) sums the tanks'
  flow rates for the WaterTreatmentWaterCatchers. Pressure is an auto-saved sync var
  (`io/tank.rs`). Vectors: `data/vectors/io-tank`. Not ported: the `force_pressure`,
  `debug_wtp_pressure` and `force_flow_rate` commands, and the tank and broadcast ServerVars
  (defaults only).
- PaddlingPool (`rsf_io::pool`; a `Kind::Liquid` with `pool`): ConsumptionAmount 0, FilledUp
  (Reserved4) + update after LiquidContainer's `OnItemAddedOrRemoved`, `WaterPool.fillAmount` in
  `Save`. Not ported: the splash grid (its only fill path besides a player's liquid item),
  `OnInventoryDirty`'s update.
- LiquidContainerCrude (`rsf_io::crude`; a `Kind::Liquid` with `crude`): the car's 2-module fuel
  tank. Its CanAcceptItem replaces LiquidContainer's (ValidItems; crude oil sets maxStackSize 2000
  and refuses more than 2000 or a car in an editable location, never in ours); crude arriving
  locks the item (host `io::liquid::crude_request`). Vectors `data/vectors/io-crude`. Not ported:
  player moves into any liquid container skip CanAcceptItem (no host gate), and
  `AllowWireConnections`' vehicle-module exception (`io/wire_check.rs`).
- WaterPurifier / PoweredWaterPurifier (rsf-io `purifier.rs`, a `Kind::Liquid` with `purifier`;
  host `io/purifier.rs`): the storage child comes from children.json and is linked at its spawn
  (`SpawnedBy`) or PostServerLoad; ConvertWater (waterToProcessPerMinute, freshWaterRatio,
  stopWhenOutputFull; another liquid in the storage is removed, vanilla's bug). Powered:
  `ConvertWater` every ConvertInterval ± 10 % while R8 and holding liquid, storage mirrors R8,
  PowerDrain. Campfire: the oven's FireMod slot `Cook(dt)` (`OvenEnv::fire_mod_cook`) → boiling
  R1 + `CheckCoolDown` every 2 s. `onlyAllowedItem` gates liquid pushes (`liquid::accepts`).
- FluidSwitch (`fluid_switch.rs`): ElectricSwitch plus IOStateChanged (slot 1 toggles, slot 2 =
  pump → R6, no gravity limit), SetSwitch → DelayedSendChanged, a gravity source, no liquid
  while off. `virt::set_switch` is the virtual SetSwitch.

## Kinetic path

- Kinetic path (`kinetic.rs`, `IOEntity.IOInput` float energy, not the power queue): WheelSwitch
  (BeginRotate/CancelRotate RPCs in `deployable/electric/kinetic.rs`, the rotator check a host
  invoke), ProgressDoor / SlidingProgressDoor (monument blast doors: 10 Hz `ServerUpdate`, bleeds
  `energyForOpen/secondsToClose` per real second back down its output). Save/Load:
  `sphereEntity.radius` (the door saves it, never loads it). Electric power on a wheel's slot 1
  reaches `IOInput` only through a kinetic chain (vanilla: a powered switch does not crank it).
  Vectors: `data/vectors/io-kinetic` (scenario `io-kinetic.txt`, also the fluid network).
- Water-treatment GearBox (`ItemRestrictedWheelSwitch`, rsf-io `gearbox.rs`; a
  `Kind::FlowRestrictor` with `gear`): BeginRotate/CancelRotate RPCs and the rotator check share
  the WheelSwitch's host code; RotateProgress pushes `powerOutput × 0.1` into its outputs' `IOInput`
  (own ioType) until `maxPowerOutputThreshold`, `DecayMaxPowerOutput` 10 s after a stop;
  ConsumptionAmount is `ceil(powerOutput)` only while Reserved10. `TickDestroyPassthroughItem`
  (1 s repeat) uses up the gears on the 30th turning tick: the graph does the
  `OnItemAddedOrRemoved` (stack of one), the host the `UseItem` (`io/fuse.rs`) and, at
  `DoRemoves`, the second callback (`Removal::Restrictor`). The gearbox's three sync vars
  (PassthroughItemId, rotateProgress, outputtedPower) are network-only — its `AutoSaveSyncVars`
  writes nothing — and go out from `GearBox::synced` (`io/gearbox.rs`, `sync_vars::NetOnly`); a
  fuse box's PassthroughItemId is its auto-saved `syncVars` (made at ServerInit). Both refresh in
  `fuse::poll`. Lockstep boots a gearbox's `TickDestroyPassthroughItem` from `determinism::start`
  TABLE. Not ported: the rotator's clan score (`AddClanScore`). Vectors `data/vectors/io-gearbox`
  (scenario `io-gearbox.txt`, vanilla `out/vectors/io-gearbox`); the io world check also diffs
  each tag's `PackedSyncVar` sends against the run's tap.jsonl.
- Water wheel mountable: `waterWheelMountableRef` (= the child's id, linked by `io/wheel.rs`
  once the child exists; sent as genericEntRef1), `wwm` cached by the getter; the seat
  (`vehicle/waterwheel.rs`: `PlayerServerInput` drains, toast, `Reserved11`; open-side mount
  check; dismount clears) answers `Env::wheel_mountable`.
  `Mathf.PerlinNoise` = `rsf_io::perlin` (read from UnityPlayer.so, checked against the native
  icall); it also drives the water wheel's ocean noise.
