# Deployable and electrical RPC families

`crates/rsf-server/src/deployable/`: client RPCs on deployables, IO entities and their held
tools that no other module handles. Citations: build 26139947 (`out/decomp/26139947/src/`).

Power flow is ported engine-free in `crates/rsf-io`, checked against vanilla vectors (`task
vectors`, docs/net/PROBES.md § Vectors) and end states (§ World check).

## IO graph (`crates/rsf-server/src/io/`)

- `IoState` holds the graph by net id. A node exists for a class `rsf_io::kind::of_type` ports
  (truth entities.json fields → `rsf_io::prefab`); other IO classes stay flag-only and their
  wires are invisible to the graph. Nodes are made from the truth `typeChain`
  (`kind::of_chain`): a subclass listed in `kind::INHERITS` (no IO override of its own, checked
  in the decompile) runs its nearest ported ancestor and `Node::ty` names that ancestor.
- Device classes (rsf-io `device/`, `Kind::Device`; `virt`'s default arms dispatch to
  `device::virt`, then the base): FuelGenerator (fuel slot mirrored like the fog machine's,
  `FuelConsumption` every 3 s, RPC_EngineSwitch), SmartAlarm (On follows input; no app push),
  SeismicSensor (`Notify` from landmines and timed explosives, range RPC/save), ReactiveTarget
  (inputs reset/lower, RPCs, hits via `io::device::reactive_on_attacked`; no turret collider
  path or colliders), ElectricFurnaceIO (parent oven's On mirrored for DesiredPower; Start/StopCooking),
  SamSite (power and outputs; ammo mirrored, no SAM targeting so never a target),
  DeployableBoomBox (`ServerTogglePlay`'s On and outputs in the graph, also for the RPC; the
  `DeductCondition` clock is the host's), Telephone (call state mirrored), ModularCarGarage (On),
  CableTunnel, CommandBlock (console run not ported). Host side: `io/device.rs` (`poll`,
  `host_invoke`), RPCs `deployable/electric/devices.rs`. Checked against vanilla (io12,
  probes-io.toml): `io-fuelgen-s10`, `io-devices-s10` (regress entries; scripts
  `data/repro/io-fuelgen.txt`, `io-devices.txt`). Vectors: `data/vectors/io-devices2` (scenario
  `io-devices2.txt`, probes `data/vector-probes/io-devices2.toml`; `vector::device_calls`).
- WaterTreatmentWaterTank (`rsf_io::tank`, `Kind::Tank`): the gearbox's kinetic IOInput raises
  Pressure up to `maximumPressure`, and it decays 10 s after the last rise. TickWaterPressure
  (5 s) sets the flow rate and On, and the broadcast Refresh (`rsf_io::treatment`) sums the tanks'
  flow rates for the WaterTreatmentWaterCatchers. Pressure is an auto-saved sync var
  (`io/tank.rs`). Vectors: `data/vectors/io-tank`. Not ported: the `force_pressure`,
  `debug_wtp_pressure` and `force_flow_rate` commands, and the tank and broadcast ServerVars
  (defaults only).
- RespawnableLootFridge (supermarket freezers; `rsf_io::fridge` is a 5 W Plain, the loot is in
  `loot/fridge.rs`): it refills every 900–1200 s. Each refresh is a reduced spawn, but only once
  someone has opened it since its full spawn; every 4th is full. It needs power to open
  (Reserved10), and losing power closes its looters. Vectors: `data/vectors/server/fridge{,-load}`,
  `data/vectors/io-fridge`.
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
- Life: `ServerInit` creates the node (+ `Load(fromDisk)`: outputs, generic fields) and runs
  `Init` unless a save loads (then `PostServerLoad` in net id order); a kill runs `Shutdown`.
  After a load `rsf_io::tick::settle` rebuilds the unsaved energies with saved flags kept.
  A fresh instance starts with its prefab's baked flags (truth `flags`). Monument generators
  take their scene instance's powergrid fields from truth `powergrid.json` (`io::powergrid`,
  by position; entities.json has only the prefab's).
- Doors (`io::door`): a door gets a target-only node. DoorManipulator `FindDoor` (1 m Vis,
  nearest), CustomDoorManipulator pairs with its parent door on deploy (lock permission, else
  toast), `DoActionDoorMissing` re-finds through `Io::find_door`.
- Fuse boxes (`io::fuse`): `HasPassthroughItem` from the `LootInventory`, polled per frame
  (`OnItemAddedOrRemoved` in the frame it changes); decay via rsf-io's invoke (lockstep: the
  boot list's), a broken fuse leaves at once (vanilla: at `DoRemoves`).
- Detonators (`deployable/electric/rf.rs`) broadcast on rsf-io's RFManager while pressed.
- Frame: discharge queue + `ProcessQueue` at the end of Inbound's update chain, IO invokes last
  (`LateUpdate`). Every `with_io` call ends by copying node flags onto the entity
  (`OnFlagsChanged`) and sending the graph's recorded sends (EntityFlags, queued or immediate
  updates); `base::flags::set_local` mirrors ECS flag changes back.
- Save: `io::save` writes `ioEntity` from the node plus `IoProto` (slot names, colours, lines).
- WireTool (`io/wire*.rs`): WireStarted, MakeConnection, RequestClear (+ reconnect message),
  CancelPendingWire, RequestChangeColor. Not ported: monument IO triggers, door line anchors,
  parenting/boat checks, industrial line of sight, RequestClear's LOS/visibility.
- Engine-input devices (rsf-io; engine answers through `rsf_io::env::Env`, `io::queues::ServerEnv`):
  ElectricWindmill (`windmill.rs`: WindUpdate invoke, AmIVisible, Perlin wind; `cachedHeight` =
  a 10 m ground trace at ServerInit), HBHFSensor (`detector.rs`; server `io/detector.rs`: the
  `PlayerDetectionTrigger` = a 13 m sphere on the root, from the client bundle — not in truth —,
  re-tested each Network run for OnObjects/OnEmpty; `CountDetectedPlayers` with privilege, flags,
  `IsVisible` + `CanSee`), CeilingLight (`lights.rs`; `RefreshGrowables` → host
  `farming::artificial::ceiling_light_refresh`: Vis.Entities on the growable layer, then
  `rsf_farm::planter::ceiling_light_refresh`).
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
  each tag's `PackedSyncVar` sends against the run's tap.jsonl (gearbox: 51 of 51 equal).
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
- Splash world check (2026-11-13): `data/scenarios/io-splash.txt` (`rsf.wire` runs under
  `+rsf.scenario` too) on vanilla (`OUT=out/vectors/io-splash FRAMES=1600 RSF_SCENARIO=…
  tools/locked.sh vanilla sh tools/determinism-run.sh`) and ours (`+rsf.lockstep 0.03125
  +rsf.detfill/detids out/vectors/io-splash +rsf.scenario … +rsf.persist <f>`), then
  `replay statediff <det-end.sav> <f> --show <id>`: the in-reach planter 285 (19 splashes of 15)
  on both, the edge and far ones 0, sprinklers equal. Vanilla's disk save reuses the save cache, so
  the scenario calls `SendNetworkUpdate` on the planters first (see the scenario header).
  `data/scenarios/io-splash2.txt` (vanilla `out/vectors/io-splash2`, FRAMES=1200, with
  `RSF_DET_RANDLOG=1`), 2026-11-13: the registered campfire, candle and siege explosive put out,
  the unregistered campfire still cooking, the catcher (syncVars, output origin and rotation) and
  sprinkler equal vanilla's; only the charcoal's item uid differs.
- Water wheel mountable: `waterWheelMountableRef` (= the child's id, linked by `io/wheel.rs`
  once the child exists; sent as genericEntRef1), `wwm` cached by the getter; the seat
  (`vehicle/waterwheel.rs`: `PlayerServerInput` drains, toast, `Reserved11`; open-side mount
  check; dismount clears) answers `Env::wheel_mountable`.
  `Mathf.PerlinNoise` = `rsf_io::perlin` (read from UnityPlayer.so, checked against the native
  icall); it also drives the water wheel's ocean noise. Engine-asking invokes (WindUpdate, the
  sensor's recount) run as host invokes with the env (`tick::run_host_invoke`).
- CCTV_RC (`deployable/electric/cctv.rs`): rcEntity aim/zoom always, the identifier on
  disk or for a static camera (`#ID` → net id at spawn), password "" (pooled message). A restart
  (any `.sav` but a window's live one, `SpawnPins::live_save`) applies vanilla's Load clamp
  (`Mathf.Clamp(int)`, no fovScales: 0 → -1, -1 → 0, so a static camera flips per restart, as
  the m2 save → det-end.sav shows); a window replay keeps the raw zoom (static cameras end
  windows at -1). Identifiers on `rsf_deploy::cctv` (`electric/cctv_rpc.rs`: Server_SetID,
  Server_AdminUpdateIdentifier, SERVER_RequestOpenRCPanel): `IDInUse` sees installed cameras
  only (static ones from ServerInit, deployed ones while powered; unpowered deployed cameras may
  share an id, as vanilla's do). Vectors:
  `data/vector-probes/cctv.toml` + `data/scenarios/cctv.txt` (`SYSTEM=cctv FRAMES=640`).
  Aim (`electric/cctv_aim.rs`): `SetLookingAtPoint` and `Server_SetDir` (non-static, CanBuild +
  IsBuildingAuthed, from the eyes); the yaw transform's local chain is read off the bundles
  (`rsf-assets-scan --prefab`: CCTVArm/CCTV_YAW, PTZ CameraMechanism_helper), checked by the
  recorded `yaw.position` in `CCTV_RC.SetLookingAtPoint.jsonl` (unit test `cctv_aim`). Power:
  rsf-io `Kind::Cctv` (consumption 3); its UpdateHasPower asks the host for
  `UpdateRCAccess(IsPowered())`, so a powered deployed camera joins the registry.
  World check (2026-11-13, `rsf.call` on cameras in `electric/cctv_scenario.rs`): c1–c3 and the
  static cameras' `rcEntity` (aim bits, identifier, zoom) equal vanilla's det-end.sav.
  No `Hurt` → `TryDisableCamera` (no captured prefab has `disableWhenShot`), no CargoShip camera
  aim. `ServerTick` (`electric/cctv_tick.rs`, per frame before the IO queues; only PTZ cameras,
  static ones too: fixed ones have `rcControls` None → `skipMoveUpdate`, never queued; state in
  `Camera::tick`, not a component: a new one moves the archetype): the yaw/pitch lerp
  (`Mathx.Lerp`, server/client lerp speed) and, on a viewed (`Reserved5`) non-static camera,
  `Locked` = IsObstructedByGeometry (eye chain off the bundles). `Locked` stays set after viewing
  stops (ServerTick returns before it). Check (2026-11-17, `data/repro/cctv-wired.txt`): with a
  foundation cutting each eye, the PTZ camera ends Locked and the fixed one not, as vanilla.
- ComputerStation (`electric/computer.rs`, RPCs `computer_rpc.rs`, camera side `cctv_view.rs`):
  bookmarks (save/load, `GatherStaticCameras` at 5 s, Add/Delete + admin RPCs), mount
  (`CanPlayerSeeMountAnchor`, `ReceiveBookmarks`, `On`), BeginControllingBookmark →
  InitializeControl (ViewerCount/controller, `Reserved5`), `Reserved2` + per-frame
  `ControlCheck`, the viewer's secondary group (`entity/secondary.rs`: its near ring joins the
  player's subscriptions), PTZ manual aim from PlayerServerInput, StopControl on disconnect and
  dismount. Check (2026-11-14): `data/repro/computer.txt` 0/23 actions differ, every
  COBALT1-carrying RPC/snapshot paired. `AddRemoteVoiceListeners`: a rider viewing a camera
  within the speaker's voice range hears them (`conn/voice.rs`). Not ported: the achievement.
  The deployed station's power input is its `computerstation.ioEnt` child (ComputerStationIO:
  rsf-io `Kind::Light`, consumption = `powerConsumption` 5, On follows power; ShouldDrainBattery
  only while the station is On: `Io::world.stations_on`, kept by `computer::sync_drain` at
  ServerInit and mount/dismount); `spawnedIo` links in `children::spawn_for`, so a station never mounted saves its
  `simpleUID`. Wired check (2026-11-14, `data/repro/cctv-wired.txt`, `wire` verb): the
  generator→camera and generator→ioEnt connections, lines and the ioEnt's On equal vanilla's
  window.end.sav; 2026-11-17: mount, AddBookmark, BeginControllingBookmark on the deployed
  station 0/41 actions differ. Not ported: AttemptMount's LOS trace (`checkPlayerLosOnMount`) and
  `maxMountDistance` check (`vehicle/mount.rs`: the pin decides). Seen live: unwired, the
  station's PlayerServerInput dismounts at once (r9, matched).
- PagerEntity (`electric/rf.rs`): frequency 55, Save/Load `ioEntity.genericInt1`. The pager is
  an item's associated entity (`entity/associated.rs`), which now runs the electric ServerInit;
  without it ours saved frequency 0 (statediff shows an all-default submessage as
  `ioEntity: - | {}`, which read as "vanilla has none").
- ElectricGenerator.Save: `electricGenerator` on disk for every generator (`io/save.rs`).
- Consumption-only classes as `Kind::Plain`: Chandelier 4, StringLights / ChristmasLights 5,
  Fridge / VendingMachine `PowerConsumption`, AudioVisualisationEntityLight / DiscoFloor / LaserLight 1 (their
  R8-rising `Client_PlayAudioFrom` to an upstream audio source is not ported). SmartSwitch =
  `Kind::Switch` (its overrides are ElectricSwitch's; `ToggleSwitch`: `electric/controls.rs`).
- IFoodSpoilModifier (`clocks/refrigeration.rs`): a Fridge / VendingMachine holder with Reserved8
  answers its prefab's `PoweredFoodSpoilageRateMultiplier` (fridges 0, vending 0.1), else 1; items
  directly in its containers get Refrigerated + InRefrigeratedContainer and `refrigeratedSeconds`
  (cream at 4 h); nested containers have no `entityOwner`. Food crossing 0 is swapped for its
  `SpoilItem` (`clocks/spoil_swap.rs`): same amount, given to the same container, else dropped at
  the owner entity + bounds height (no owner: removed); a world item's own food re-drops in place.
  `debug.foodspoilinginventoryhours <h>` (admin) runs it on the caller's main + belt.
- WaterPurifier / PoweredWaterPurifier (rsf-io `purifier.rs`, a `Kind::Liquid` with `purifier`;
  host `io/purifier.rs`): the storage child comes from children.json and is linked at its spawn
  (`SpawnedBy`) or PostServerLoad; ConvertWater (waterToProcessPerMinute, freshWaterRatio,
  stopWhenOutputFull; another liquid in the storage is removed, vanilla's bug). Powered:
  `ConvertWater` every ConvertInterval ± 10 % while R8 and holding liquid, storage mirrors R8,
  PowerDrain. Campfire: the oven's FireMod slot `Cook(dt)` (`OvenEnv::fire_mod_cook`) → boiling
  R1 + `CheckCoolDown` every 2 s. `onlyAllowedItem` gates liquid pushes (`liquid::accepts`).
- Speaker links (rsf-io `audio.rs`, host `io/audio.rs`): AudioVisualisationEntity (AV light,
  disco floor, laser light) and ConnectedSpeaker on a Reserved8 rise walk their inputs upstream
  for an `IAudioConnectionSource` (MicrophoneStandIOEntity; DeployableBoomBox has no node yet),
  `Client_PlayAudioFrom`, `connectedTo` saved as `connectedSpeaker` (AV: also `audioEntity`); the
  speaker's fall sends `Client_StopPlayingAudio`. Repro `io-audio-link`.
- SpookySpeaker (`spooky.rs`): any update on input 0 → On, input 1 → off; On runs
  `SendPlaySound` (host `PlaySpookySound` to the group) every soundSpacing ± rand and DelayedOff
  at 2 h; `SetWantsOn` RPC, PostServerLoad's UpdateInvokes. StrobeLight (`strobe.rs`): inputs
  0/1/2, `SetStrobe`/`SetStrobeSpeed`, speed flags R9–R11, `SelfDamage` every 10 s (host Hurt,
  Decay, burnRate / lifeTime × MaxHealth). PressurePad (`pad.rs`, a root): the host's box trigger
  (`io/detector.rs`, bundle collider + interest layers) → OnObjects pulses
  max(pressPowerAmount, input) for pressPowerTime (R3), then passes a powered input while occupied.
- LaserDetector (`laser.rs`; host `io/laser.rs`): the bundle's 12 m beam box is its trigger
  (`io/detector.rs`); powered with contents (OnFlagsChanged) → `VisibilityCheck` every 1 s
  (host `CanSee`: 0.12 m sweep down the beam, first entity hit; a vehicle over 5 m/s also by a
  0.25 m sweep to its next fixed-step position) → R12 passes currentEnergy.
- TeslaCoil (`tesla.rs`; host `io/tesla.rs`): consumption ceil(maxDamage / ratio); powered and
  `CanDischarge` (health ≥ 10 %, polled per frame) → `Discharge` every 0.25 s (R1/R3 by input vs
  powerForHeavyShorting): ElectricShock to combat entities in the 3 m trigger visible from
  damageEyes, then self Hurt; too hurt → SendChangedToRoot. OnRepair (DoRepair below max health,
  `combat/repair.rs`): able → SendChangedToRoot(force), even if it already was.
- FluidSwitch (`fluid_switch.rs`): ElectricSwitch plus IOStateChanged (slot 1 toggles, slot 2 =
  pump → R6, no gravity limit), SetSwitch → DelayedSendChanged, a gravity source, no liquid
  while off. `virt::set_switch` is the virtual SetSwitch.
- DigitalClock (`clock.rs`; host `electric/clock.rs`): On = R8, passes power only while ringing;
  TOD `OnMinute` (`TodClock::frame` counts AddHours' minute cascade) → CheckAlarms → Ring
  (RPC_StartRinging, StopRinging in 5 s); RPC_SetAlarms (CanBuild), Save/Load `digitalClock`.
- StorageMonitor (`storage_monitor.rs`; host `io/storage_monitor.rs`): the parent container's
  add / remove / stack callbacks = its (uid, amount) list changed since last frame (positions
  left out: moves fire none) → while powered On + ResetSwitch in 0.5 s; On passes 1 out of slot
  0, the rest out of slot 1. Deployed into `Slot.StorageMonitor` of an `isMonitorable` container
  (extra.json `storagemonitor.deployed`, `base/deployer.rs`).
- FogMachine / SnowMachine (`fog.rs`; host `io/fog.rs`): UpdateHasPower (input 0 level, 1 on, 2
  off) and SetFogOn/Off share `switch` (On + StartFogging every `fogLength - 1` s); a round burns
  `fuelPerSec` (slot 0, mirrored per frame; the host's `UseItem`), R6 nozzle, R10 field. R5 on
  closing the panel. Motion mode (R9, SetMotionDetection): UpdateMotionMode's `Random.Range(0,
  1.5)` start, CheckTrigger every 1 ± 0.5 s through `Env::fog_motion_sees` (host: a 3 m sphere 3 m
  ahead on Player Server, awake unauthed players who `CanSee` it; GetCachedTc's 3 s cache not
  kept). PostServerLoad (not in a replayed window: `persist::live_snapshot`). SnowMachine's
  TriggerTemperature (extra.json, `base/heat.rs`) follows R10. Not ported: creative AlwaysOn.
- NeonSign (`neon.rs`; host `io/neon.rs`): input 0 = R8 + the frame loop (`animationSpeed`),
  inputs 1.. = aux R9 at `powerConsumption` and the frame pick (strongest, ties to the latest
  powered); frame / speed / textured frames mirrored from the sign state, frame changes back via
  `Io::neon_frames` (`SetFrame` only on a textured frame from the loop). SetAnimationSpeed
  restarts the loop.
- NPCVendingMachine = `Kind::Plain` like VendingMachine. VendingMachine.UpdateDronePrediction
  at ServerInit and on `OnPhysicsNeighbourChanged` (`NotifyNeighbours`; a flip re-invokes
  FullUpdate in 0.2 s) (`display/vending_drone.rs`, CobaltDeliveryDroneConfig from the bundles):
  R3 when `Physics.BoxCast` (rsf-physics `box_cast`) 200 m down onto offset (0,1,1) or 1 m
  further hits nothing and the point is visible.
- SearchLight: rsf-io `Kind::Plain` (consumption 10); `OnFlagsChanged`: HasPower arriving while
  flickering → host `Hurt(25)`. The RPC side: `electric/lights.rs`; `aimDir` (SetTargetAimpoint,
  Save's `autoturret.aimDir`): `electric/search_light_aim.rs`. Candle.Burn: `electric/candle.rs`.
- Igniter (rsf-io `igniter.rs`, host `electric/igniter.rs`): On + `IgniteInRange` repeat while
  powered and `CanIgnite` (health ≥ 10 %, polled into the node per frame; a rise is `OnRepair`'s
  SendChangedToRoot); DesiredPower 0 when it can't. IgniteInRange: Vis.Entities from `Eyes`
  (0, 0.5, 0), unlit and `IsVisible` → ovens StartCooking, siege explosives and candles Ignite;
  then `Hurt(SelfDamagePerIgnite, ElectricShock)`. Not ported: torches, fireworks, sky lanterns,
  confetti cannons, dud explosives as targets. Check (2026-11-17, `data/repro/igniter.txt`):
  0/29 actions differ; the igniter (On, health 247), lit furnace, candle set and search light
  equal vanilla's window.end.sav. The output's `worldSpaceRotation` uses the input's stored
  quaternion (`entity::bounds::transform_rotation` in `entity_chain`): equal since fix-io16.
- Elevator (rsf-io `elevator.rs`, host `deployable/elevator/`): `UpdateHasPower` replaces
  IOEntity's (inputs 0/1 rising → `CallElevator`; input 2 → Reserved8 = `HasPowerInput` (≥ 5),
  then `RefreshPowerStatus` over the shaft: host invokes, run after the IO call). Floors link on
  Elevator-type sockets (`links.rs`: `GetElevatorInDirection`, `EntityLinkBroadcast`).
  OnDeployed / OnFlagsChanged (Reserved1 = top: spawns or kills the lift at
  `GetWorldSpaceFloorPosition`, root rotation; lift Reserved5 = IsPowered), the lift's
  `Server_RaiseLowerFloor` (Reserved1/2/6 for 0.7 s, button effect), `RequestMoveLiftTo` (LOS
  mask 2097152, Busy over the shaft, ClearBusy after travel + LiftEndMoveDelay) with LeanTween
  `moveY` per frame in `base::frame` (`lift.rs`: the lift's colliders follow, its `syncPosition`
  tick sends EntityPosition, no full update), Save/Load, kill cascade (floor below becomes
  top, floors above gib). The floor's two server-side `EntityFlag_Toggle`s on colliders
  (`colliders.rs`): `elevator_shaft_top` only on the top floor (else a rider clips the floor
  below's top cap and unparents), the shaft section's MeshCollider off while Busy. ClearBusy /
  ClearDirection run in InvokeHandler.LateUpdate's slot (`Invoke::late`): due in a player-update
  frame, their update waits for the next one (vanilla's ride-1 third `update`; whether ours
  matches depends on the replay's derived frame grid, ±1 frame). The lift's triggers
  (`triggers.rs`, boxes from the prefab dump): `VehicleTrigger` → `CanMove` (only truth's
  `vehicleWhitelist` prefabs on Vehicle_World in the box; overlap taken at the call), the
  `CrushTrigger` on while moving below the top floor (players/AI in its box, centre below it, in
  sight: 1200 BluntTrauma every 4 s, the lift as attacker). The lift's Hurt and AdminKill go to its
  owner floor; `ConstructionSocket_Elevator.CanConnectToEntity` (`MaxFloor`, 2 × 0.5 × 2
  Construction box) in DoPlacement; its `CanConnect` box is not (stability is physics-free). Not
  ported: ElevatorStatic. Checked by `data/repro/elevator.txt` (two floors, teleport onto the
  lift, two rides) and `data/repro/elevator-crush.txt` (the lift called down onto the bot).
- `IOEntity.ProcessQueue` frame budgets (0.5–1 ms wall time): ours drains every queue. Vanilla can
  split a root's duplicate queue entries (MarkDirty + OnCircuitChanged) over frames, so an igniter
  wired live gets UpdateFromInput twice a frame apart, and ignites twice (repro igniter: one
  `client_setjustattacked` fewer per MakeConnection). The tap's RSF_DETERMINISM unbudgets them
  (tools/tap/src/WorkQueues.cs).
- Biofuel: `rsf_io::biofuel` (CanAcceptItem, yields, UpdateProcessingProgress, item callbacks)
  + `biofuel_process` (ProcessFood invoke, OutputProcessedFuel, stir charge, DoRemoves); the node
  mirrors the generator's `LootInventory` (`io/biofuel.rs`: written back after each graph call,
  player moves polled per frame into `sync_items`), StirCharge/ProcessedFuel are its auto-saved
  sync vars. `RPC_Stir` (`deployable/electric/biofuel.rs`) mounts the `BiofuelStirMount` child
  (spawned from truth children.json); `rpc_timer_forgiveness` is its default 1. `PlayerOpenLoot`
  runs UpdateProcessingProgress (`loot/container_io.rs`). Calories/organic class come from
  items.json (`rsf_io::biofuel::food`). Vectors `data/vectors/io-biofuel` (scenario
  `data/scenarios/io-biofuel.txt`); world check 2026-11-13: both generators' sync vars, flags,
  item amounts and fuel equal vanilla's det-end.sav; re-run 2026-11-13 on a capture with
  `RSF_DET_INVOKES` (`out/vectors/io-biofuel-w`: the ProcessFood jitter draws need det-invokes.txt
  to be keyed) also equal in `cookTimeLeft`. Fuel that merges onto the output stack still takes
  its `ItemManager.Create` uid (`Biofuel::merged`, taken by the host). 2026-11-14: the given
  food's spoil timer (`clocks/spoil_queue.rs`) and the generators' item uids equal vanilla's.
- Powergrid: the restored `powergrid_manager` entity (`io/grid.rs`): fuse boxes (PowergridFuseBox
  `LootInventory`s; a rescan when the container count changes) and their heavy fuses in insertion
  order (the save's `fuseItemIds` first), ServerTick (stage = `rsf_io::powergrid` over truth
  `powergridstages.json`; `CurrentStage` sync var, `On`, `ClientRPC_OnPowergridStageChanged` to
  the boxes), `Save`'s `fuseItemIds`. The stage-change queue (`io/grid_queue.rs`) runs in the
  next frame after `IOEntity.ProcessQueue`, every grid entity at once by distance to the power
  plant: Generator and WaterCatcher with a required stage (a conditional catcher's `Reserved3`),
  PowergridIOAccessPoint, Recycler (`CurrentReceivedPowergridStage` sync var, `Reserved11` from
  truth powergridstages.json's `recyclers`: red needs 4; also at PostServerLoad),
  RentableShopVendingMachine (`Reserved12`). A spawned grid entity is told the stage at once;
  a spawned recycler also sets `RecyclerTypeSyncVar` from truth `recyclerType` and refreshes
  (`grid_queue::server_init`; world check `data/scenarios/io-powergrid3.txt`, vanilla
  `out/vectors/io-powergrid3`, 2026-11-14: red at stage 0 and 4, green, all equal). `conv.powergrid` and the powerline energy each frame;
  fuse decay (`io/grid_decay.rs`): a burnt-out fuse drops at the box's front (`Item.Drop`).
  Lockstep: the decay tick from the start invoke list (`determinism::start` TABLE), ServerTick
  every frame by `io::grid`. A fresh world (no save) creates the manager and spawns
  `powergrid_powerline_io.static` at truth powerlinespawns.json's poses when it is that world's
  (`io/grid_spawn.rs`). Convars from `ConsoleVars` (`powergrid.*`). Vectors (arithmetic):
  `vector::powergrid`, probes `data/vector-probes/io-powergrid.toml`, scenario
  `data/scenarios/io-powergrid.txt` (the tap's `rsf.give` reaches a fuse box's private inventory).
  World check 2026-11-13 (`out/vectors/io-powergrid-w`, `io-powergrid2`): box, fuses' conditions,
  burnt fuse drop, manager sync var/flags/`fuseItemIds`, access point, light and the m2 recycler equal vanilla's
  det-end.sav; 2026-11-14 also the second fuse's uid (a loot pager's `ItemModPager` entity) and
  the access point's `decayEntity` (every fresh DecayEntity's template has it). Not checked live: catchers and
  rentable shops (the m2 world has none needing the grid).
- DoorManipulator pairing (`door_pair.rs`): `entityRef` (saved) apart from `targetDoor`; Init →
  SetupInitialDoorConnection → FindDoor, which the host answers (`io::door::find_requested`).
- Vectors: data/vectors (electricity), `io-queues`, `io-logic` (memory cell / counter / RAND, every
  call of the capture kept), `io-devices`, `io-kinetic` (`RSF_IO_VECTORS=<dir>` checks one); the world check scenario `data/scenarios/io-world-queue.txt`
  (deployed button pulse, low vs high priority queues).
- Invoke jitter: under lockstep (`rand::shared`) each repeat draws `DoTick`'s key from the shared
  stream (census-filled: vanilla's number); in a replay whose rand.jsonl has `DoTick/<Type.Method>`
  records for that entity, the pinned draw (`rand::jitter`, tools/tap `JitterTap.cs`; docs/net/replay/STREAMS.md §
  Draw log); otherwise from the graph's own stream.
- Industrial (`io/industrial/`, IO side rsf-io `crafter`/`adaptor`): `IndustrialEntity.Queue` runs
  after the life story queue, whole. IndustrialCrafter (`crafter.rs`, RPCs `crafter_rpc.rs`):
  CheckCraft every 5 ± 2.5 s while On → RunJob (blueprint slots 0–3 with the parent workbench's
  level, ingredients from 4–8, FullOutput when 9–12 can't take it) → CompleteCraft after the
  blueprint time; `inventory.givebp` (conn/give.rs). Repro `data/repro/io-crafter.txt`.
  IndustrialStorageAdaptor (`adaptor.rs`, `adaptor_sort.rs`): passthrough = Power In − 1; the
  parent container's dirty mark (polled before `loot_tick`) → RequestSort → `SortQueue` after the
  pending trees → ApplySorting (stack merge, `item::sort` = .NET introsort, positions). Name sort
  (`adaptor_name.rs`) compares truth translations.json ranks (TranslateDump: each item's
  GetServerTranslation per server language, ranked by vanilla's InvariantCultureIgnoreCase
  compare); without the file it stays off. Repro `data/repro/io-adaptor-sort.txt`.
  IndustrialConveyor (rsf-io `conveyor`, `industrial` = FindContainerSource; host
  `conveyor*.rs`, `storage.rs`): ScheduleMove every 5 ± 2.5 s while On → RunConveyor (filters
  Any/And/Not, buffers, min/max, quick move, split + MoveToContainer, ReceiveItemTransferDetails
  within 30 m); `refresh` from NotifyIndustrialNetworkChanged (pipe connect, Disconnect,
  ClearConnections, load). Strict mode's multi-frame transfer (a run over 1.5 ms of wall time
  stops after a filter pass or an output; the next run resumes there) is ported, its stop pinned
  (`conveyor_frames`: vanilla's next-run `multiFrame*` fields, probe watch); unpinned, runs
  complete (`conveyor_frames.rs`). Adaptors on ovens: no
  container (not ported). Repro `data/repro/io-conveyor.txt` (`pipe` step = the pipe tool).
  Hopper (rsf-io `hopper`, host `hopper.rs`): Power In (0) ≥ 8 sets Reserved8, which repeats
  QueueScan every 0.5 s (→ `IndustrialEntity.Queue`); its industrial storage is the parent box's
  whole inventory; `SetParent` sets the mount flags from the box's `HopperMountType` (Barrel
  Reserved3, else Reserved4). Not ported: the item intake (ScanForItemsTick, MovingItems, IntakeItem
  need the ItemTrigger / RaycastOriginPoint / MoveTarget geometry from the client bundles).
  Vectors `data/vectors/io-hopper`.
  Placement parents a setSocketParent deployable to a `SupportsChildDeployables` target
  (`farming::parent::supports_child_deployables`; building blocks still not). Not ported:
  ElevatorStatic (bigmap has it only on deep-sea floating cities).
- Not wired: detonator frequency persistence, the 0.25 s delay before CustomDoor pairing.

## Dispatch (`mod.rs`, `ctx.rs`; `rpc_surface/`)

`rpc_router` tries `deployable::on_rpc` after the gameplay, base, privilege and vehicle routers.
The call resolves through `rpc_surface` (docs/server/SERVER-NET.md § Client→server RPCs) to the
declaring class and its conditionals; a failed guard drops the call and logs
`Class.Method: <guard>` under `rsf_server::validate`. Then the family's `Class.Method` handler
runs; a short read is the "RPC Error in <Method>" kick. A declaration with no handler falls
through to `rpc_surface::dispatch::unported`.

`ctx.rs`: argument reads/writes, flags wherever the entity keeps them (`Placed`, `BaseFlags`,
`Restored`, `Held`; an entity with none gets `BaseFlags`), `update` (queued
`SendNetworkUpdate`) / `update_now`, ClientRPCs to a player or the group, `invoke` timers
(`Invoke::Deployable(Timer)`, one `Timer` enum per family), toasts. Families also get
`server_init` (from `lifecycle::server_init`) and a `save` part (from `entity::save`).

The replay compares only `Entities` updates: `SendNetworkUpdate_Flags` (EntityFlags) is not a key,
so IO `MarkDirty` queues are not modelled.

## Families

| Folder | Ported (`Class.Method`) | Not ported |
|---|---|---|
| `electric/` | IOEntity.Server_RequestData (all unpowered: `Client_ReceiveAdditionalData(0,0,0,0)`); ElectricSwitch.RPC_Switch / SmartSwitch.ToggleSwitch / IndustrialConveyor.SvSwitch (On+Busy, immediate update, UnBusy 0.5 s); ElectricalBranch, SeismicSensor, RFReceiver frequency, CustomTimerSwitch.SERVER_SetTime, TimerSwitch.SVSwitch, PowerCounter, PressButton, conveyor filters, SmartAlarm, AppIOEntity.PairWithApp, AudioVisualisationEntity, Candle, SearchLight, Chandelier, FogMachine/SnowMachine, Detonator, RFBroadcaster, PagerEntity, TinCanAlarm arming | power flow (nothing is wired: every entity is unpowered), candle burn, TinCanAlarm endpoint, conveyor transfers, fog fuel, TorchDeployableLightSource, WheelSwitch, CardReader, door manipulator pairing, drones/computer stations (vanilla replies nothing the replay compares) |
| `signs/` | Signage/CarvablePumpkin/PhotoFrame/PartyBalloon lock, unlock, update (CanUpdateSign, PNG checks), NeonSign, OrnateFrame/PartyBalloon configure, WantedPoster, BaseSculpture, SprayCan (entity colour, spray decal, skin toasts), WallpaperPlanner, FishMount, DeployedFigurine; faithful no-ops (trophy, easel, image request, freehand points) | FileStorage images and CRCs, painted-item images, reskins, spray LOS/monument checks, condition loss |
| `media/` | Telephone/MobilePhone (PhoneController call state machine, TelephoneManager numbers via `crate::rand`, directory, saved numbers, names, voicemail stubs; `telephone` snapshot), boomboxes (toggle, radio URL refused, volume), megaphone, microphone stand, instruments (`Client_PlayNote`/`StopNote`) | power (deployed telephones/boomboxes stay unpowered), cassettes and voicemail storage, radio station list, hang-up on destroy |
| `games/` | SpinnerWheel spin/anyone-spin (decelerating spin, update per frame), RustigeEgg, DartsGameBoard (single/multiplayer, scoring), BaseCardGameEntity, BaseArcadeMachine, FrankensteinTable | pool tables (ball physics), darts multiplayer join on mount, card game rounds |
| `farm/` | Growable pick/eat/clone/remove-dying (+ `*All`) and PlanterBox saturation (`crate::farming`, docs/server/FARMING.md), ChickenCoop stats, sun check (`SunSampler` from bones.json, CanSee) and egg production, FarmableAnimal rename/pet and needs (`farm/animal.rs`: TickHappiness decay, sleep flag, eat/drink from coop slots 1/2, eggs, heal/hurt; a restored chicken's tick phase and timers are unsaved and start as on a load; a replay pins a seen one's tick phase, FARMING.md § Pins), Workbench upgrade panel / experiment start / tech-tree multiplier, ResearchTable.DoResearch start/finish, MixingTable.SVSwitch off; repair bench, recipes as guarded no-ops | hatching, chicken movement, experiment/research results, recipes, tech tree, repair costs |
| `display/` | VendingMachine/NPCVendingMachine/InvisibleVendingMachine on `rsf_deploy::vending` (§ Vending), ShopFront trades, StashContainer.RPC_HideStash, DoorCloser.RPC_Take | MarketTerminal |
| `racks/` | WeaponRack mount/take/take-all/swap/unload/load-ammo, Mannequin poses/swap/ClearEquipping, HitchTrough.Save on `rsf_deploy::racks` (§ Racks) | loot-panel moves into racks, hitching |
| `traps/` | BearTrap.RPC_Arm, Landmine.RPC_Disarm, ServerInit, invokes, OnAttacked/OnDied, Save on `rsf_deploy::traps` (§ Traps) | the trigger volume, seismic sensors |
| `mailbox/` | Mailbox/DropBox/ApartmentMailbox RPC_Submit, the full flag, owner panel, PlayerStoppedLooting, ApartmentMailbox.Save on `rsf_deploy::mailbox` (§ Mailboxes) | a visitor's InputContainer session, apartment rooms |

Kicks follow vanilla only where its coverage shows them (`ServerDeleteVoicemail` without a
voicemail list, `BuyItem` past the order list). `BoomBox.ServerTogglePlay` reads with
`Stream.ReadByte` (−1 past the end), so an empty call is not a kick.

## Signs (`crates/rsf-deploy` `signs`)

Engine-free port of Signage (+NeonSign), CarvablePumpkin and PhotoFrame: Can{Update,Unlock,Lock}Sign,
LogEdit, EnsureInitialized, Set/ClearTextureCRCs, Load, Save (`sign` / `photoFrame` / `neonSign`),
ShouldNetworkOwnerInfo (`ownerInfo` for every viewer and on disk), the `EaselId` sync var, neon
colours and speed. `signs/state.rs` builds a sign from prefab (`paintable_sources`), flags, owner
and a restored record, and keeps a `SignState` only after an edit (no archetype move otherwise);
`signs/save.rs` is the Save part. `BasePlayer.CanBuild` is the one engine leaf (`rsf_deploy::env`).

- Vectors: `data/vector-probes/signs.toml` + `data/scenarios/signs.txt` (signs, neon, photo frame,
  pumpkin, skull trophy, fish mount and a bare `player.prefab`); capture
  `SYSTEM=signs FRAMES=800 tools/vectors-run.sh`; `cargo test -p rsf-deploy --test vectors`.
  RPC bodies take an `RPCMessage` the probe can't record: the scenario calls the helpers directly.
- World check (2026-11-11, lockstep, `rsf.end` at 800): `sign.imageIds` (cleared → `[]`), `ownerInfo`,
  `syncVars`, `neonSign`, `photoFrame`, Locked/Reserved3 flags and OwnerID equal vanilla's. Differ:
  editHistory 5 vs 0 (vanilla's bare player gets a bot userID from `BasePlayer.ServerInit` /
  `ReserveBotIds`; ours spawns no player for `player.prefab`, so the scenario's admin step also
  can't run); n1's history absent in vanilla (its `_SaveCache` was warmed before `LogEdit`, which
  sends no update; ours does not model stale save caches); IOEntity `ioEntity` slot names,
  StorageContainer `maxStackSize`, container uids, spawn height ulps (other layers). A
  subclass's own sync vars (OrnateFrame, ShutterFrame) follow EaselId: Save rewrites only its 8 bytes.
- Sync vars (`signs/sync.rs`, server `deployable/signs/sync.rs`): EaselId (0), OrnateFrame
  FrameText (1) / TextColour (2), ShutterFrame IsShutterOpen (1) — setters, `__GetWeaverID`,
  Write/On/ReadAutoSave/AutoSave/AutoLoadSyncVars. The `Restored` `syncVars` bytes are both the
  vars and `_autosaveBuffer` (grown only when short, so a shorter text keeps the old tail; ours
  rewrites them at the setter, vanilla at the next save — differs only if two edits fall between
  saves; a load drops the tail as vanilla's fresh buffer does). OrnateFrame.ServerInit queues
  TextColour black; `RPC_ConfigureFrame` / `RPC_ToggleShutter` queue the packed send
  (`entity::sync_vars`). ShutterFrame/FlagTogglePhotoFrame `spawnedIo` = the children.json IO
  child, saved as `simpleUID` (`frame_io.rs`). The child's `EntityFlag_ToggleNotify` (On, the
  parent notified; `rsf_deploy::signs::io_flag`, vectors over every toggle the scenario spawns) runs after each of its network updates (`queue_network_updates`, immediate
  sends) and at a fresh spawn; a restored child's first run waits for its first post-load update.
  It drives ShutterFrame.OnFlagToggled and FlagTogglePhotoFrame.OnFlagToggled (`flagsToToggle`).
- Uploads (Signage, PhotoFrame) take FileStorage's id, `rsf_deploy::file_storage::crc` (Ionic
  CRC32 of the bytes + type byte; equal to vanilla's saved ids, repro `io-neon-frames`).
- Deferred: FileStorage's store (sv.files.db, `SendRequestedFile` answers, the Load pass that
  clears ids whose file is gone and unlocks), WantedPoster's JPG id, editHistory networked for restored Signage, rentable shop
  parents, FishMount.Save (`simpleInt` needs ItemModFishable), SkullTrophy.Save (network names of
  its item), HeadEntity/PaintedItemStorageEntity/Cassette, BoomBox.CurrentRadioIp, easels,
  neon animation (power-driven frame loop), `AdminsCanAlwaysUpdateSigns` as a convar,
  DoServerDestroy/RemoveFromEasel
  (needs the easel's `paintable`), PartyBalloon's sync vars.

## Vending (`crates/rsf-deploy` `vending`)

Engine-free port of VendingMachine (+NPC, Invisible), VendingMachineMapMarker and ShopFront:
sell orders (`AddSellOrder`, `RefreshSellOrderStockLevel`, `GetItemsToSell`, `OutOfStock`,
`CanSellOrBuyItem`, totals), `DoTransaction` and the pending order, `OnInventoryDirty` →
`FullUpdate`, the map marker (`UpdateMapMarker`, `SetVendingMachine`), NPC machines
(`InstallFromVendingOrders` with its random-price draws, `Refill`, `GetMaxStock`, `GetBPState`,
dynamic pricing `HourCheck`/`SalesData`), the shop front's two-party trade (`AcceptClicked`,
`CancelClicked`, `ResetTrade`, `CompleteTrade`). The server side is `display/vending_env.rs`
(`WorldEnv`: flags, invokes, draws at site `NPCVendingMachine.InstallFromVendingOrders`, items in
`vending_items.rs`), `vending_load.rs` (ServerInit/Load/PostServerLoad, NPC invokes),
`vending_save.rs`, `vending_marker.rs`, `shopfront.rs`. NPC prefab data: truth `vending.json`
(tools/truth VendingDump.cs: order assets, RefillTime, StartingStock, shop name, flags, phrase
token, InvisibleVendingMachine manifest and `canRefreshOrders`; `vending_defs.rs`).

- Vectors: `data/vector-probes/vending.toml` + `data/scenarios/vending.txt`; capture
  `SYSTEM=vending FRAMES=1700 tools/vectors-run.sh`; `cargo test -p rsf-deploy --test vectors`.
  `RefreshSellOrderStockLevel(itemDef)` is only `AddSellOrder`'s: the harness recognises it by
  the last order's unset `receivedQuantityMultiplier`. Orders with attachments, ammo or
  instance data, and blueprint refills, are skipped (not modelled).
- Scenario helpers: `rsf.give <tag> <shortname> <amount> [customer]` (both sides; a shop front
  refuses a new item: no owner player), `rsf.set` of `timeToNextSalesUpdate`, `vendorPlayer`,
  `customerPlayer`; ours spawns `player.prefab` as a sleeper with the next bot `userID`.
- World check (2026-11-11, lockstep, `rsf.end` at 1600): the player machine's orders, stock,
  stats (customers, purchase history on det mode's epoch), the NPC machine's installed orders,
  stock, sales data, shop name, token, flags and skin, the shop front's flags and the loaded
  shopkeeper machines (orders from `vmoManifest[vmoIndex]`) equal vanilla's. Differ:
  `timeToNextSalesUpdate` by 0.125 (HourCheck jitter, unpinned without `rsf.detfill`), the
  restored `nextRefresh` clock by one frame (persist/clocks.rs), a fresh NPC machine's empty
  `decayEntity`/`ioEntity` (non-construction spawns get neither), IOEntity slot names, reinstalled
  weapons' held entities, spawn height ulps; bot players' health/metabolism/flags.
- Deferred: MarketTerminal/Marketplace (drones), RentableShop, InvisibleVendingMachine
  `CheckSellOrderRefresh`, blueprints (no `blueprintTarget` on server items), item volume
  (assumed 0), deep-sea pricing bypass, the stats panels (`SV_Request*Data` answer empty),
  `CanAcceptItem`/`CanMoveFrom` callbacks and `AutoSaveSyncVars`, ShopFront `PlayerOpenLoot` /
  `PlayerStoppedLooting` trader assignment and the customer container in loot updates,
  `TryUpdatePosition` for parented machines.

## Racks (`crates/rsf-deploy` `racks`)

Engine-free port of WeaponRack (+WeaponRackSlot: the cell grid, `GetBestPlacementCellIndex`,
`GridCellsFree`, mount/give/swap/unload/load ammo, `OnItemAddedOrRemoved`, Load/Save), Mannequin
(`ItemFilter` with ItemModWearable.CanExistWith, poses, `SwapPlayerInventoryWithContainer`,
`ClearEquipping`, Save) and HitchTrough.Save. Item data: truth `racks.json` (tools/truth
RacksDump.cs: WorldModelRackMountConfig per item, wearable occupation masks and
`blockFromMannequin`, ItemModBackpack items). Server side `deployable/racks/`: a rack's slots
live in its `Restored` record's `weaponRack` (`with_rack` loads, runs the port, saves back: no
new component); a mannequin's pose in the auto-saved sync var bytes; moves go through `env.rs`
(held entities follow: `on_entered_loot`/`on_given_to_player`). Rack lights and the trough's
water storage are truth children.

- Vectors: `data/vector-probes/racks.toml` + `data/scenarios/racks.txt`; capture
  `SYSTEM=racks tools/vectors-run.sh`. `Server_RequestSwap` skips (its RPCMessage player is not
  graphed; the world check covers it). Scenario item refs: `<tag>/<main|belt|wear>/<slot>` or
  `<tag>/<slot>`; `rsf.give` creates as ItemManager.Create (held entities, contents).
- World check (2026-11-11, lockstep, `rsf.end` at 480): the three racks' `weaponRack` slots (item,
  grid cell, rotation, ammo, condition, reload time), inventory layout and `allowedContents`, the
  mannequin's clothing, flags, pose sync var and container flags, the player's belt/main layout and
  the trough's `ioEntity` equal vanilla's. Differ: item/held/child ids (vanilla's world takes more
  ids between steps), the trough's apple spoil timer (172790 vs 172800: food spoiling does not
  run in a hitch trough), bot player health/metabolism/flags.
- Deferred: loot-panel moves into or out of a rack (`InventoryItemFilter`, stale `Used` slots),
  SnowballGun ammo redirect, hitching horses, mannequin wear-conflict rules
  (`WearItemCheck`), vectors for `LoadWeaponAmmo`/`SwapPlayerWeapon`/`MountBackSlot`.

## Traps (`crates/rsf-deploy` `traps`)

Engine-free port of BaseTrap.Arm and its deployables: BearTrap (ServerInit → Arm + 120 s
corpse reset; `ObjectEntered` while armed → `DelayedFire` 0.05 s later: the entered entity's
`OnAttacked` with Bite 50 + Stab 30 at the trap's position, a 1800 s corpse reset, `Fire`, `Hurt(25)`
on itself; `OnAttacked` springs it on a melee hit over 20 or any over 30; `RPC_Arm`) and Landmine
(ServerInit: `On` off, `Arm` 1.5 s later; entered before that → `blocked`, Arm cancelled, re-armed
by `OnEmpty`; entered armed → `Trigger` (`Open`, `triggerPlayerID`); `OnEmpty` triggered →
`TryExplode` 0.05 s; `Explode`: health to max, the effect, `RadiusDamage` (damageTypes from
entities.json, 2–3 m, mask 2263296, line of sight) — it hits the mine itself, whose `OnDied`
draws `Random.Range(0.1, 0.3)` for an `Explode` the `Kill` then cancels; `OnDied` → `Explode` after
that draw; `RPC_Disarm` by anyone but the trigger player: 15 % (`Random.Range(0, 100)`) it goes
off, else the `trap.landmine` item (PickedUp) and `Kill`; `Save`: `landmine.triggeredID`, network
only). Server side `deployable/traps/`: `with_trap` builds the model from flags and `TrapState`
(inserted only once a field is set), hooks in `melee::on_attacked` / `melee::on_died`.

- Vectors: `data/vector-probes/traps.toml` + `data/scenarios/traps.txt`; capture
  `SYSTEM=traps FRAMES=420 tools/vectors-run.sh`. The callee probes (BaseEntity.OnAttacked
  overrides, BaseCombatEntity.Hurt, DamageUtil.RadiusDamage, SeismicSensor.Notify,
  BasePlayer.GiveItem, Kill) pin the hit, Hurt, radius-damage list/radii, item and kill args; their
  own vectors are not kept. `Random.state` is unmodelled where the draws are the engine's
  (DecayEntity.ServerInit, a player's OnAttacked, RadiusDamage's self-hit).
- World check (2026-11-12, lockstep, `rsf.end` at 420): b1's flags and health (175 after Hurt 25),
  m4's flags (On|Open), the blasts' victims (m1/m2/m3 exploded, b2 and p2 killed, m5 disarmed into
  p4's belt) equal vanilla's. Differ: pl — vanilla's scenario bot is awake and goes wounded at 11
  hp, ours is spawned Sleeping (not `EligibleForWounding`) and dies; bot health/metabolism/flags,
  ids, spawn heights (≤ 23 ulps).
- Deferred: the `BaseTrapTrigger` volume (nothing enters a trap on its own; ObjectEntered/OnEmpty
  run only from `+rsf.scenario`), `SeismicSensor.Notify`, `Landmine.OnGroundMissing`, pickup
  (`CanCompletePickup` is `base::pickup`'s).

## Mailboxes (`crates/rsf-deploy` `mailbox`)

Engine-free port of Mailbox (+DropBox, ApartmentMailbox): `PlayerIsOwner` (Mailbox: `CanBuild`;
DropBox: `PlayerBehind` = behind the box with line of sight from the eyes to `EyePoint`, mask
2162688; ApartmentMailbox: its `Room`'s auth, none outside an apartment), `RPC_Submit` (refused
while `IsFull`) → `SubmitInputItems` (each input item the inventory takes, the drop sound, a
non-owner's sets `On` and a note gives `SEND_MAIL`), `OnItemAddedOrRemoved` → `MarkFull`
(`Reserved1` = `shouldMarkAsFull` and no free slot) for both containers, `ItemFilter`
(`allowedItems`), `PlayerStoppedLooting` (auto-submit, a full box drops slot 0, `Open` off, an
owner's clears `On`), `PlayerOpenLoot` (the owner's `ownerPanel`), `CanOpenLootPanel`. Server side
`deployable/mailbox/`: no component (flags and the two containers are the state: `LootInventory`,
`base::mailbox::MailboxInput`); hooks in `loot::panel` (open, close), `loot::deposit` and
`base::storage::after_take` (added/removed). `InputSlotCount` and the panel/sound fields come from
entities.json; DropBox's `EyePoint` (0, 0, −0.5) is the vectors' recorded position (no child
transforms in truth).

- Vectors: `data/vector-probes/mailbox.toml` + `data/scenarios/mailbox.txt`; capture
  `SYSTEM=mailbox FRAMES=320 tools/vectors-run.sh`. RPC_Submit reads only `msg.player`: the
  scenario calls it with a player tag; `rsf.give <box> <item> <n> input` fills the InputContainer
  (both sides). RPC_Submit vectors whose owner check is nested under SubmitInputItems skip.
- World check (2026-11-12, lockstep, `rsf.end` at 300): the three boxes' flags (mb1 full, ap On,
  db Open after the owner's PlayerOpenLoot), inventory and InputContainer contents and slots equal
  vanilla's; the full box's dropped note is a world item on both sides (unpaired: its id follows
  the item uids). Differ: item and container uids (id allocation), ap's empty
  `decayEntity` (vanilla saves one; ours spawns the apartment prefab without), bot
  health/metabolism/flags, spawn heights (ulps).
- Deferred: a visitor's session on the InputContainer (`AddContainers`: the loot session holds one
  `LootInventory`, so a visitor's open — `panelName`, refused when full — shows the inventory;
  refusing it outright lost RPC_OpenLootPanel in regress `estvel-tickdt`), ApartmentRoom auth and `roomId`,
  `ApartmentMailbox.Load` of `roomNumber`, `twitch_dropbox` specifics.

## Replays (2026-10-30, branch on master 662b164)

`tools/replay-gate.sh`: 0/144, 0/116, 0/509, 0/64, 0/139, 0 ForcePosition. Botfarm batch-3
6305 → 5989 of 14152 differ (`ConsoleCommand` −143, `playerattack` −42: later actions no longer
cascade off missing replies); batch-2 10352 → 10354 of 26911 (noise: doplace +2, startreload +1).

Left in this area, by cause:
- Guards: vanilla's IsVisible / IsVisibleTwoWay / MaxDistance refuse calls ours passes (spinner
  wheel, vending rotate, ornate frame, research table and repair bench loot, chicken pet):
  spawned deployables have no baked colliders, so ours' rays see through them.
- Replay remap: a mobile phone's RPCs on its unparented associated entity at the origin stay
  unmapped (s3).
- Unexplained `update(target)` in vanilla's window after `WallpaperPlanner.SERVER_SwitchMode`.
