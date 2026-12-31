# Vehicles: engines and fuel (`engine/`, crate `rsf-vehicle`)

Index: VEHICLES.md (§ Engines and fuel points here). World checks: VEHICLES.md § World check.

## Model (`crates/rsf-vehicle`)

The logic is engine-free in `crates/rsf-vehicle` and vector-checked (`task vectors`; probes
`data/vector-probes/vehicles.toml`, scenario `data/scenarios/vehicles.txt` driven through the tap's
`rsf.input <player> <buttons> [mouseDx]`, `rsf.fuel <vehicle> <n>`, `rsf.dumpveh`):
`EntityFuelSystem` (HasFuel's 1–2 s cached check, a `Random.Range` draw; TryUseFuel's fractional
`pendingFuel`; a use-up resets the check), the `VehicleEngineController` state machine as its owners
run it (the generic can't be probed: Off → `Reserved1` + `FinishStartingEngine` after
`engineStartupTime` → `On`; `CheckEngineState` stops it without driver, fuel, or when waterlogged),
`PlayerServerInput` of ModularCar / Bike / Snowmobile (steer, throttle, brake, handbrake, Bike's
`Reserved6`/`Reserved8` sprint/duck flags, the bell, start on a press), engine requirements and
`EngineStartFailed`, ModularCar's input getters / RefreshEngineState / TickFuel /
GetMaxDriveForce, `VehicleModuleEngine` perf fractions and fuel rate, `EngineStorage.RefreshLoadoutData`
(parts → `isUsable`, boosts; part kinds/tiers from truth items.json `ItemModEngineItem`),
minicopter / scrap heli (`heli.rs`: PilotInput incl. ground control and the flare-failed RPC,
MeetsEngineRequirements' 1 s input grace, SetDefaultInputState, VehicleFixedUpdate's night flag
and constant `fuelPerSec` burn, OnFlagsChanged's `lastEngineOnTime`). Mono rounds float sums from
double: the ports compute in f64 and store f32. Leaves vanilla records (`GetSpeed`,
`WaterLevel.Test`, `HasDriver`, `IsGrounded`, `TOD_Sky.get_IsNight`, `TryFireFlare`) are probed
uncapped: a capped second drops the callee from every vector in it.

## Server (`engine/`)

Fuel bikes, snowmobiles, modular cars (`car.rs`: modules' fuel burn in reverse
order before the car's `CheckEngineState`; seats live on modules, so `HasDriver`, mount flags,
`GetIdealMountPoint` (`car::seats`) and `allMountPoints` go car → modules;
`CheckEnableCentralLocking`'s `Reserved2`), engine storages
(`storage.rs`: refreshed on any item change by a per-frame poll and by `OnModuleDamaged`; saved as
`engineStorage`), minicopter / scrap heli (`Reserved4` starting, 5 s; `UpdateNetwork` sets the
wheels' grounded flags — no body: a spawned heli rests on all wheels — and clears them while
`SleepWheels` has them off; a woken wheel reports `IsGrounded` only after one simulate,
`Heli::wheels_off_last_step`). An `Engine` component holds the model; input from the mounted
driver's `serverInput`; each 1/16 s fixed step in net id order, descending; the model's clock is vanilla's
`Time.time` (`determinism::start::time`, `fixedTime` inside a step). `UpdateClients` sends the live
throttle/brake/steer and handbrake. A car's health is its chassis item's `condition.max`
(`ModularCar.StartHealth`).

## Fixed steps

Fixed steps (engines, MLRS, cargo, CH47, patrol heli, Bradley) come from `clocks::fixed`: Unity's
accumulator, one step per grid point a frame's `Time.time` reached (not only frames whose time is
exactly k/16: a free clock — live play, window replays — almost never hits one).

## Boats and balloons

`rsf-vehicle` `boat.rs`, no controller: MotorRowboat / RHIB
`VehicleFixedUpdate` (RHIB gas easing around the base call, BaseBoat's input reset while off,
BaseVehicle's `Reserved7` scope, the driverless steering drift — vanilla's swapped `Clamp` —
`SetFlags`, the fuel burn), `EngineToggle` (forced HasFuel; `RPC_EngineToggle` from the driver,
off in a dry dock; BoatAI's `StartEngine`, `DriverHeartbeat` and input: VEHICLES.md § Not ported,
deep-sea RHIBs), `HotAirBalloon.FixedUpdate` (a MonoBehaviour: after every mountable). The
fixed-step order is `AllMountables` from the end (newest first), then balloons. A used-up fuel item
leaves the tank — `OnFuelAddedRemoved` resets the check — only at the 1 s heartbeat's DoRemoves.
`SetFlags` is one `SendNetworkUpdate_Flags` scope: an `EntityFlags` message, never a snapshot
(`Env::set_flags_only`; a full update adds an `update(target)` after a mount or push on a boat);
`Set` writes at once, so `Reserved2`/`Reserved12` read the new
`On`; `Reserved8` = `RecentlyPushed` (`push::recently_pushed`). `Reserved7` (`DetermineIfStationary`:
velocity, riders) and `Reserved9` (`submergedFraction > 0.85`) are physics: kept as they are
(`Env::stationary`/`boat_submerged` → `None`), pinned in the world check. Boats run in
replays (`vanilla_time_zero` gives the unsaved `lastHadDriverTime` vanilla's
`Time.time` 0). A loaded boat's `PostServerLoad` (`boat_load.rs`): `CheckInvalidBoat` after 1 s
(the saved `fuelStorageID` / `storageid` not live → `ActualDeath` a second later; not in replays:
a botfarm window's save is a live server's snapshot, and a BoatGroupSpawner RHIB's storages are
not in it — hurt-fire-s33), a dead one's corpse
state (`Broken`, `ActualDeath` after `vehicle.boat_corpse_seconds`). Vectors:
data/vector-probes/boats.toml on data/scenarios/boats.txt (`IsFlipped` unprobed: its calls follow
the clipping `CheckBox`; the oracle answers upright). Balloons: § HotAirBalloon.

## Submarines

`rsf-vehicle` `sub.rs`; solo and duo, controller with `Reserved1` starting:
`PlayerServerInput` (up/down, throttle, rudder, fire; a fresh move press starts an engine that is
off; every input resets `timeSinceLastUsed`), `MeetsEngineRequirements` = AnyMounted,
`ServerFlagsChanged` (lights `Reserved5` on with `On`), `VehicleFixedUpdate` (BaseVehicle's
`Reserved7`; nothing while stationary and off; oxygen: refills at the surface, drains below with a
rider, `oxygenminutes` 10; `CheckEngineState`; the burn `Lerp(idle, max, |throttle|)`; `Reserved6` =
a torpedo in the torpedo storage; lights off 300 s unused). `curSubDepthY` is the
engine's: with PhysX the water raycast, else the waves and volumes at the body; without it the flat ocean (level 0);
pinned in the world check. `SubmarineUpdate`
sends the live rudder, packed throttle/`GetUpDownInput` (auto-surface 0.15 past
`timeUntilAutoSurface`), fuel and oxygen. Torpedo fire (the driver's primary fire, in the water
and past `reloadTime`: the driver's `InSafeZone` (SERVER-WORLD.md § Safe zones) only resets the reload; else
`TryFireProjectile` at `GetSpeed() + 2`, `MarkHostileFor`, `TorpedoFired`; a fresh press that
launched nothing tells the driver `TorpedoFireFailed`, at most every 0.5 s) and `LightToggle`
(the driver's `Reserved5`). The launch (`engine/torpedo.rs`): the storage's last loaded
torpedo's `ItemModProjectile` prefab via `fire_projectile`, then `UseItem`; a used-up torpedo
stays listed at 0, slotless and unsaved, until DoRemoves (`removes::queue_loot`), so `HasAmmo`/`Reserved6`
still sees it. The firing point is truth components.json's `TorpedoFiringPoint` pose (tools/truth
`VehicleDump`); `TorpedoServerProjectile.InitializeVelocity`'s turn (`fire_projectile.rs`
`torpedo_inaccuracy`: `Lerp(shallow, deep, InverseLerp(cutoff, cutoff + 2, depth))` degrees about
up, a `Vector3Ex.GetWithInaccuracy` draw on the server stream; depth under the ocean at rest).
Gap: the projectile's water steering in flight.
With PhysX: climb, buoyancy scale, righting torque, thrust and rudder (`rsf-vehicle` `sub_drive.rs`, `physx/sub_drive.rs`),
drag (`buoyancy_defs`), collision damage (`sub_collision`). A rider's water factor is 0 and its air the submarine's oxygen. Vectors:
data/vector-probes/submarine.toml on data/scenarios/submarine.txt (the one collision-damage tick
dropped from data/vectors: physics; `rsf.torpedo <sub> <n>` loads torpedoes).

## Helicopter collision damage (`heli_damage.rs`)

The impact sum is physics, so ClockTap records
`BaseHelicopter.DelayedImpactDamage`'s `pendingImpactDamage` (and `MaxHealth`) as clock
`heli_damage`; replays pin it like `car_damage`, and the world check replays it as
`rsf.heli_impact <tag> <dt bits> <max bits>`. Ported: Hurt(pending × MaxHealth, Explosion, self,
no protection); `PlayerHelicopter.OnDied` gives riders 1000 Explosion, then the death effects;
the death pins skip a helicopter already dead (`death::Died`). Gap: a decayed helicopter dies
through `melee::on_died` (no explosion). CH47 impacts: VEHICLES.md § Collision damage.

## Pedal bike, DPV, tugboat

Pedal bike (`rsf-vehicle` `human.rs`; server `engine/human.rs`): `HumanFuelSystem` (the driver's
calories and hydration by truth `percentFood`; quirk: `pendingFuel += seconds + fuelUsedPerSecond`,
so past 1 it eats every tick), sprint (`ride.rs`: `SprintPercentRemaining`, `WantsSprint`'s slope
hysteresis from the body's `localEulerAngles.x`, `Reserved9`), `GetFuelFraction` in
`BikeUpdateSP`. Scenario bots get `BasePlayer.ServerInit`'s metabolism `Reset` (its draws).
DPV (`dpv.rs`, `Kind::Dpv`, inputs in `Sub`; not a BaseVehicle): `PlayerServerInput` (a fresh
FORWARD/BACKWARD starts it), `MeetsEngineRequirements` = AnyMounted, `CL_EngineStartFailed`,
`UpdateMovementState` (`Reserved6` = asleep and unmounted; the body's sleep is physics: pinned in
the world check, else the flag stays as it is — vanilla's stays awake from the spawn, hunt-7 s26
50 s), `CheckEngineState`, the burn → `CL_SetFuel`, `LightToggle` (`Reserved5`), fuel info on
mount and tank change, the ServerInit decay draw. Not ported: `CL_UpdateCosmetics`, water
depth/dismount, `CL_MountingBlocked`. Tugboat (`boat.rs`, `Boat.tug`): `SetFuelAmount` around the
base step, lights off with the engine, `LightToggle` (driver only), horn `Reserved18` on
FIRE_PRIMARY. World check: `task vehicles2:world` (data/scenarios/vehicles2.txt). Vectors:
data/vector-probes/vehicles2.toml (same scenario; the oracle reads the driver's metabolism, a DPV's
body sleep from post `Reserved6`): DPV input/requirements/light/fixed step and `HumanFuelSystem.*`
pass. A fuel item's `MaxStackable` is capped by the tank's `maxStackSize` (DPV: 100; the probe
records `inventory.maxStackSize`, the oracle's `tank()` caps by it): `SendClientFuelInfo` passes.

## Attack helicopter

`attack_heli.rs`, `Heli::attack`; server `engine/attack.rs`, `engine/rockets.rs`:
a heli engine without flares and without wheels (truth `wheels[].groundedFlag` per prefab,
`VehicleFields::wheel_flags`: none, so no wheel flags; `IsGrounded` is vanilla's wheel-less
0.5 m raycast from `position + up × 0.1`, the heli's own colliders skipped, `ground::heli_ray_grounded`;
riderless and grounded, `SetDefaultInputState` leaves throttle 0, airborne −1); `OnFlagsChanged` lights (`Reserved5` while starting/on), `PilotInput`
(FIRE_PRIMARY held → `TryFireRocket`, then `MarkAllMountedPlayersAsHostile`; a fresh press that
fires nothing → `WeaponFireFailed` when the pod is empty; a FIRE_SECONDARY press → `TryFireFlare`,
else `FlareFireFailed`), the gunner's input time, `RPC_Open/CloseGunnerView`,
`RPC_SetRocketAmmoType` / `RPC_TriggerRocketReload` (driver, IsVisible 3) and `PrePlayerDismount`
(`Reserved9`; not opened in a safe zone).

- The pod (`AttackHelicopterRockets`, `rockets::Pod` on the
  `rocketStoragePrefab` child; fields: truth `attack_heli.rs`): `CanFireRocket`/`IsReloading`
  (0.5 s apart, 6 per 8 s reload), `GetRocketAmount` by `preferredRocketType`, the muzzles
  alternate right first (components.json `AttackHeliRocketMuzzles`, tools/truth `VehicleDump`),
  `TryFireProjectile` (shared with the torpedo, `engine/torpedo.rs`; the heli's
  `FilterServerProjectileAmmo`) at `GetSpeed() + 2`, the tube effect on bone `MuzzleL/R`,
  `RPCRocketFired`; flares: `TryTakeOne` (a split takes a uid), the effect on `FlareLaunchPos`,
  `RPCFlareFired`. `LaunchFlare`'s two `HeliPilotFlare`s are server-only seeker targets (no
  entity): not created. The pod's `OnItemAddedOrRemoved` (`rockets::poll`: an inserted item, not
  a stack merge, zeroes `rocketsSinceReload` and inside the firing intervals `ResetFiringTimes` +
  RPC).
- `PassengerInput` (view open, engine on): the turret's `InputTick`, then FIRE_SECONDARY held
  → the gunner's `TryFireRocket` (`WeaponFireFailed` on an empty fresh press).
- The turret (`engine/turret.rs`, `turret_aim.rs`; the `turretStoragePrefab` child): `RefreshGunState` an
  `InvokeRandomized(0, 0.25, 0.05)` on the lockstep list; `OnItemAddedOrRemoved` a per-frame poll
  (any item → `UpdateAmmoAmounts`; one with an entity → `UpdateAttachedWeapon` as a 0.5 s one-shot
  invoke, so the list orders it against the refresh); `GetAmmoAmounts` (ammo switching by
  `ammoTypes`); `InputTick`: reload (`ServerTryReload`, Reload signal, cooldown), fire
  (`TryFireWeapon` → `autoturret::fire::server_use` from the socket along the vertical node, the
  heli excluded as a parent; empty clip → reload), aim from `serverInput.aimAngles`
  (`Player::aim_angles`) through `ClampEyeAngle` (truth `turretPitchClamp`/`turretYawClamp`) and
  `GetBulletHitPoint` less `muzzleYOffset`, `RPCRotation` past 1°. The gun's muzzle
  (`turret::aligned_muzzle`): `TryAddWeaponToTurret`'s pose on the gun's truth `MuzzlePoint`
  (components.json `TurretMuzzle`, tools/truth `VehicleDump`); its socket-space `.y` is
  `muzzleYOffset`, and `ServerUse` fires from it along the socket's forward. A spin-up gun
  (`ITurretNotify`): `OnAddedRemovedToTurret` on attach, `WarmupTick(true)` + `CanShoot` before a
  shot, `WarmupTick(false)` while not firing or on detach (`autoturret::spin`). `Reserved10` =
  `InSafeZone` on a safe zone enter/leave (`attack::on_safe_zone_change`; vanilla re-evaluates on
  any trigger). Not ported: gunner input reset. Turret brain: docs/server/TURRETS.md.
- Projectiles step in the FixedUpdate slot (`weapons::fixed_step`, before Update): rocket hits and
  the heli's death land on vanilla's frame.
- World checks `task vehicles3:world`, `task vehicles4:world` (turret and gunner;
  out/vectors/vehicles4). Known physics divergence (vehicles4 f658–659, `h=` throttle −1 vs ours 0):
  the first stale-input `SetDefaultInputState` after both riders left finds vanilla's body off the
  ground for one step (its 0.5 m raycast misses; the stale DUCK input kept
  `ApplyForceWithoutWheels`' hover force on until then); ours has no body, so it stays grounded.
  Exact needs the body or a pinned `IsGrounded`.

## Kayak

`rsf-vehicle` `kayak.rs`, `Kind::Kayak`; server `engine/kayak.rs`: no fuel, no controller.
`BaseBoat.PlayerServerInput` → `Kayak.DriverInput` (both seats drive): `timeSinceLastUsed`, then
with a held paddle (active belt item `paddle` with its held entity) a stroke per seat
(`GetPlayerSeat`: seats in net id order) past `maxPaddleFrequency` 0.5 s: `OnPaddled(dir, seat)`
(0 left, 1 right, 2/3 backwards; LEFT or FIRE_PRIMARY first); the impulse, the turn and the
velocity steer are the body's. `VehicleFixedUpdate`: BaseVehicle's `Reserved7` scope, then
`fixedDragUpdate` (`TimeCachedValue`: 0.5 s + `Random.Range(0, 0.2)`; drag 1 / 0.05 / 0.1 by
riders, to the body). Gotcha: the generic `TimeCachedValue<T>.Get` is not patched by the census,
so its draw logs as `ServerMgr.FixedUpdate`. `ServerInit`'s `BoatDecay` (→ `WaterVehicleDecay`
with MotorRowboat's convars, 45 min unused) and `LowPriorityCheck` (buoyancy priority: cadence
only) invokes; loaded kayaks get both from the start table. Not ported: `DoPushAction`'s forces,
the flipped `DismountAllPlayers`, the tutorial cinematic, `TravelDistanceUpdate` (stats only).
World check: data/scenarios/kayak.txt (paddle via `rsf.call <p> UpdateActiveItem <p>/belt/0`;
dumps add `y=`), `task kayak:world`. Gotcha: by the south beach statics
(layers 16/28) clip vanilla's front seat off at once and block ours' dismount points (no body
drift: ours kills the rider), so the scenario sits in open water.

## HotAirBalloon

`rsf-vehicle` `balloon.rs`, server `engine/boat.rs`: `EngineSwitch` (IsVisible 3;
`On` = the bit, `ScheduleOff` 60 s later as a late invoke, cancelled when switched off;
`OnlyOwnerAccessible` not ported), unit-tested only (the tap cannot send the RPC).
`UpdateIsGrounded` (`balloon_ground.rs`; 3 ± 0.2 s, a fresh balloon's invoke, a loaded one's
from the start table): an overlap sphere (1.25, mask 1218511105) at `BalloonNodes.groundSample`,
then `CheckGlobal` (also on every flag change): global broadcast while `On`, `Reserved1`,
`Reserved2` or airborne (`regroup::enable_global_broadcast`). A loaded balloon starts grounded in
its cell until its first test (at load, the colliders it rests on aren't in yet; a global start
would send far viewers an `EntityDestroy` vanilla never sent). Gotcha: a window replay off
lockstep (`determinism::start::off_fixed_grid`) skips `CheckGlobal` (grounding still runs, for
`CanEquipToHAB`): its frames hit the 1/16 s grid
only by chance, so `FixedUpdate`'s fuel-off never ends an `On`'s global broadcast and a later kill
sends far viewers a destroy (siege-wire-s2). Not world-checked.
With `rsf.physx 1` its body flies: buoyancy, lift, wind and `DecayTick`'s push (`rsf-vehicle` `balloon_lift.rs`,
server `item_physics/physx/balloon.rs`, whose head names what is missing; check: PHYSX.md § One step).

Equipment (`balloon_equip/`): `RPC_ReqEquipItem` (IsVisible 3; the first item of that id, main,
belt, wear; items.json `ItemModHABEquipment`) → `CanEquipToHAB` (`NextUpgradeTime`, count of that
prefab < `MaxEquipCount`, `Grounded` when `GroundEquipOnly`) → the armor entity at the balloon's
pose, parented; `HotAirBalloonArmor.Added` (`_maxHealth` += `AdditionalHealth`, then health,
clamped), the `applyEffect`, one item used, `SendNetworkUpdateImmediate`. The armor's panels:
`HealthThresholdToggle` (truth components.json `HealthThresholds`) over the balloon's health
fraction, the most damaged side (`NoteBalloonDamage`, the hit in balloon space) first, healing
scaling the tallies down; a changed mask is the armor's packed sync var 0 (`DetachedPanelsSync`).
A hit on the armor is the balloon's `Hurt` with the armor's protection; the armor saves the
balloon's health. Load: `RebuildMaxHealthFromEquipment` and the saved health back (the rest of
`PostServerLoad` is a live snapshot's). Repro: `data/repro/hab-armor.txt`. Not ported:
`Removed`'s `DelayNextUpgrade` (a killed armor), `Reserved8` (`CanModifyEquipment`, a
`FixedUpdate` flag), `OnAttacked`'s `IsSafe`.

## Magnet crane

`rsf-vehicle` `crane_port.rs`, `Kind::Crane`; server `engine/crane.rs`. `ServerInit` (`model`):
`spawnOrigin`, `lastDrivenTime`, tuning from truth entities.json (`truth::vehicle::crane_fields`),
`Load`'s `yaw`/`arm1`/`arm2` from a restored record. `VehicleFixedUpdate` every fixed step: fuel,
engine state, the flip and 4 h gib kills, the 110 m leash (hurt, toast, effect; heal after
600 s), the `Reserved8`/`Reserved10` scope, the arms (`yawState %= 1`: a fresh crane's 1 sends
as 0 from its first step). `PlayerServerInput` (`crane_input.rs`): any button starts the engine
(`OnEngineStartFailed` is empty), then SPRINT treads or yaw/raise, FIRE_PRIMARY/SECONDARY extend.
`Save` (`crane_params.rs`) writes the model's arms. Not ported: RELOAD's magnet toggle and DUCK's
yaw home, the magnet, `LateUpdate`'s collision rollback, and the physics hooks marked
`TODO(exact)` in `engine/crane.rs` (CarPhysics, inertia tensor, sleeping collider, animator), so
`treadInput` is the idle 119.

## Gaps

Bike bunnyhop, `ToggleAutoHover`. Waterlogging uses truth components.json's
`Waterlogged` point (tools/truth `VehicleDump`), else the vehicle's origin.
