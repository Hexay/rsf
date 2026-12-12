# Deployables: electrical devices on the IO graph

Index and graph core: DEPLOYABLES.md § IO graph. Fluid/kinetic: DEPLOYABLES-FLUID.md.

## Device classes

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
  `io-devices2.txt`, probes `data/vector-probes/io-devices2.toml`; rsf-io `vector/device_calls.rs`).
- RespawnableLootFridge (supermarket freezers; `rsf_io::fridge` is a 5 W Plain, the loot is in
  `loot/fridge.rs`): it refills every 900–1200 s. Each refresh is a reduced spawn, but only once
  someone has opened it since its full spawn; every 4th is full. It needs power to open
  (Reserved10), and losing power closes its looters. Vectors: `data/vectors/server/fridge{,-load}`,
  `data/vectors/io-fridge`.
- Engine-input devices (rsf-io; engine answers through `rsf_io::env::Env`, `io::queues::ServerEnv`):
  ElectricWindmill (`windmill.rs`: WindUpdate invoke, AmIVisible, Perlin wind; `cachedHeight` =
  a 10 m ground trace at ServerInit), HBHFSensor (`detector.rs`; server `io/detector.rs`: the
  `PlayerDetectionTrigger` = a 13 m sphere on the root, from the client bundle — not in truth —,
  re-tested each Network run for OnObjects/OnEmpty; `CountDetectedPlayers` with privilege, flags,
  `IsVisible` + `CanSee`), CeilingLight (`lights.rs`; `RefreshGrowables` → host
  `farming::artificial::ceiling_light_refresh`: Vis.Entities on the growable layer, then
  `rsf_farm::planter::ceiling_light_refresh`). Engine-asking invokes (WindUpdate, the sensor's
  recount) run as host invokes with the env (`tick::run_host_invoke`).
- PagerEntity (`electric/rf.rs`): frequency 55, Save/Load `ioEntity.genericInt1`. The pager is
  an item's associated entity (`entity/associated.rs`), which runs the electric ServerInit.
  Gotcha: statediff shows an all-default submessage as `ioEntity: - | {}`, which reads as
  "vanilla has none".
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
  kept). PostServerLoad (not when vanilla's save was live: `SpawnPins.live_save`). SnowMachine's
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
  confetti cannons, dud explosives as targets. Check `data/repro/igniter.txt`: the igniter (On,
  health 247), lit furnace, candle set and search light equal vanilla's window.end.sav. The
  output's `worldSpaceRotation` uses the input's stored quaternion
  (`entity::bounds::transform_rotation` in `entity_chain`).

## CCTV and computer station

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
  World check (`rsf.call` on cameras in `electric/cctv_scenario.rs`): c1–c3 and the
  static cameras' `rcEntity` (aim bits, identifier, zoom) equal vanilla's det-end.sav.
  No `Hurt` → `TryDisableCamera` (no captured prefab has `disableWhenShot`), no CargoShip camera
  aim. `ServerTick` (`electric/cctv_tick.rs`, per frame before the IO queues; only PTZ cameras,
  static ones too: fixed ones have `rcControls` None → `skipMoveUpdate`, never queued; state in
  `Camera::tick`, not a component: a new one moves the archetype): the yaw/pitch lerp
  (`Mathx.Lerp`, server/client lerp speed) and, on a viewed (`Reserved5`) non-static camera,
  `Locked` = IsObstructedByGeometry (eye chain off the bundles). `Locked` stays set after viewing
  stops (ServerTick returns before it). Check `data/repro/cctv-wired.txt`: with a
  foundation cutting each eye, the PTZ camera ends Locked and the fixed one not, as vanilla.
- ComputerStation (`electric/computer.rs`, RPCs `computer_rpc.rs`, camera side `cctv_view.rs`):
  bookmarks (save/load, `GatherStaticCameras` at 5 s, Add/Delete + admin RPCs), mount
  (`CanPlayerSeeMountAnchor`, `ReceiveBookmarks`, `On`), BeginControllingBookmark →
  InitializeControl (ViewerCount/controller, `Reserved5`), `Reserved2` + per-frame
  `ControlCheck`, the viewer's secondary group (`entity/secondary.rs`: its near ring joins the
  player's subscriptions), PTZ manual aim from PlayerServerInput, StopControl on disconnect and
  dismount. Check `data/repro/computer.txt`: every COBALT1-carrying RPC/snapshot paired.
  `AddRemoteVoiceListeners`: a rider viewing a camera
  within the speaker's voice range hears them (`conn/voice.rs`). Not ported: the achievement.
  The deployed station's power input is its `computerstation.ioEnt` child (ComputerStationIO:
  rsf-io `Kind::Light`, consumption = `powerConsumption` 5, On follows power; ShouldDrainBattery
  only while the station is On: `Io::world.stations_on`, kept by `computer::sync_drain` at
  ServerInit and mount/dismount); `spawnedIo` links in `children::spawn_for`, so a station never mounted saves its
  `simpleUID`. Wired check (`data/repro/cctv-wired.txt`, `wire` verb): the
  generator→camera and generator→ioEnt connections, lines and the ioEnt's On equal vanilla's
  window.end.sav; mount, AddBookmark, BeginControllingBookmark on the deployed
  station match. Not ported: AttemptMount's LOS trace (`checkPlayerLosOnMount`) and
  `maxMountDistance` check (`vehicle/mount.rs`: the pin decides). Seen live: unwired, the
  station's PlayerServerInput dismounts at once (matched).

## Elevator

Elevator (rsf-io `elevator.rs`, host `deployable/elevator/`): `UpdateHasPower` replaces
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
ClearDirection run in InvokeHandler.LateUpdate's slot (as every `entity::invoke` kind): due in a player-update
frame, their update waits for the next one (vanilla's ride-1 third `update`; whether ours
matches depends on the replay's derived frame grid, ±1 frame). The lift's triggers
(`triggers.rs`, boxes from the prefab dump): `VehicleTrigger` → `CanMove` (only truth's
`vehicleWhitelist` prefabs on Vehicle_World in the box; overlap taken at the call), the
`CrushTrigger` on while moving below the top floor (players/AI in its box, centre below it, in
sight: 1200 BluntTrauma every 4 s, the lift as attacker). The lift's Hurt and AdminKill go to its
owner floor; `ConstructionSocket_Elevator.CanConnectToEntity` (`MaxFloor`, 2 × 0.5 × 2
Construction box) in DoPlacement; its `CanConnect` box is not (stability is physics-free). Not
ported: ElevatorStatic (bigmap has it only on deep-sea floating cities). Checked by
`data/repro/elevator.txt` (two floors, teleport onto the lift, two rides) and
`data/repro/elevator-crush.txt` (the lift called down onto the bot).
