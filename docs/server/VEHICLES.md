# Vehicles and siege weapons (`crates/rsf-server/src/vehicle/`)

`BaseVehicle` / `BaseMountable` without rigidbody physics. Saved vehicles (and their seats,
storages, modules) are restored from the `.sav` (`vehicle::restorable`: every `BaseVehicle` but
`RidableHorse`, whose AI is not run); `baseVehicle` (mount point list) is disk-only
(`saved::network_form` drops it, `persist::disk::DiskOnly` keeps it). Prefab data: entities.json
(`truth::vehicle`: mount points, `*StoragePrefab`, `*Effect` paths, a helicopter's explosion and
fireball, `allowSleeperMounting`, `reloadTime`, `timeBetweenFire`, the crane's `OnTriggers`) and
components.json (`truth::vehicle_parts`, from tools/truth `VehicleDump`: each mountable's
`mountAnchor` / `dismountPositions` and every `TriggerHurtNotChild` box, in prefab space).
A child's world pose (`entity::bounds::world_frame`, used by `WorldSpaceBounds` and the seat
anchors) goes through its parent: a restored child's `Transform` is local, a spawned template
child (`Parented`, docs/server/CHILDREN.md) keeps its local pose in the component — so fresh
vehicles' seats and storages count as theirs (`children::parent_of`).

## Boundary

| Ported (deterministic) | Pinned from the recording (`rsf.pins`, tools/replay `vehicles.rs`, `vehicle_tracks.rs`, `vehicle_deaths.rs`) |
|---|---|
| `UpdateClients` RPCs and their `InvokeRandomized` cadence (`update.rs`): `CLIENT_BatteringRamUpdate` always (0.1 ± 0.01 s); `BikeUpdate`/`SP`/`SC`, `SnowmobileUpdate` (0.15 ± 0.02), `SubmarineUpdate`, `ModularCarUpdate`, the DPV's `CL_UpdateCosmetics` with a driver; `PlayerHelicopter.UpdateNetwork` (0.2 ± 0.05: a network update while driven); `CLIENT_HorseUpdate` (0.333 ± 0.1) while a horse is ridden (`IsLeading` not ported; a spawned horse's payload is the model's, § Horses; a saved one's: stamina as restored, walk gait, no input). A replay runs them when vanilla sent them (`vehicle_tracks` `updates`, `track::UpdatePins`): the jitter is vanilla's global `Random` | `vehicle_tracks`: every root rigid body's poses as vanilla's physics moved it (`track.rs`) — vehicles, hackable crates and any other root entity no other pin or system moves (players, AI, dropped items, thrown/fired things, fireballs, corpses excluded); saved and pinned-world ones by uid, fresh ones by prefab + spawn ≤ 1 m / ±1 s; snapshot steps carry the group; one send's later deliveries to other viewers are not steps (tools/replay `send_rounds`), and a step within 0.05 s of ours' own send of that body is its delivery (`track_sends`). A body moved within 0.25 s is *moving*: its colliders go to AntiHack's cast checks (`ShouldUseCastNoClipChecks`' velocity rule, `entity::cast_noclip`), and its velocity feeds `GetSpeed`. Its `PhysicsEffects` `PhysImpact` signals (a boat bumping the shore, a heli landing) are sent at vanilla's times (`impacts` → `item_physics::effects::PinnedImpacts`): no collision of ours stands for them |
| `RPC_WantsMount` / `RPC_WantsDismount` (`mount.rs`, `dismount.rs`): IsVisible(3), CanInteract, seat taken, dead/wounded; the DPV's `WaterIsDeepEnough` (`dpv.rs`: ocean depth over the terrain ≥ 0.75 m, 0 where `GetWaterInfo` is invalid — above the surface or > 1 m under the terrain — else `CL_TooShallowToMount`); a snowmobile's driver seat first while it has no driver, behind `CanPlayerSeeMountPoint` (`snowmobile.rs`); the free seat whose mount anchor is nearest the eyes + 1 m (a pinned mount's seat type first); `MountPlayer` / `DismountPlayer` (position, immediate update, `ForcePositionTo` + `ForceResetRotation`, seat `Busy`, vehicle `InUse`/`Reserved11`/`Reserved17`); a destroyed seat (`DoServerDestroy` → `DismountAllPlayers`, `entity::kill`) or a disconnect off a seat without `allowSleeperMounting` (`StartSleeping` → `EnsureDismounted`) puts its rider off the same way; riders follow their seat's root every frame; mounted ticks are dropped by AntiHack | `mounts`: per userid, each `basePlayer.mounted` change vanilla made (time, position, seat prefab, `dies`: the player dead within 0.25 s — a destroyed seat's invalid dismount point, which ours answers with `ForcePositionTo` in place + `Hurt(1000, Suicide)`): the `HasValidDismountPosition` / seat-clip / anchor-distance checks are physics. A request (or a seat's destruction) takes a matching change within −0.2/+1 s; unpinned, the anchor is the prefab's `mountAnchor`; dismount points are ours (§ Dismount points), and a pinned dismount keeps ours where it is vanilla's point |
| Loot RPCs (`loot.rs`): `RPC_OpenFuel` (bikes, snowmobile driver, cars, ram, submarines, DPV, crane, rowboat driver, balloon; a helicopter's driver or nobody, IsVisible 6), `RPC_OpenStorage` (attack heli rockets, IsVisible 3; flares of the scrap/mini heli, off and unmounted), `RPC_OpenItemStorage` / `RPC_OpenTorpedoStorage` (MaxDistance 3; torpedoes mounted), `SERVER_OpenAmmo` (catapult, not `Reserved11`) → the child storage of the type's `*StoragePrefab` → `StorageContainer.PlayerOpenLoot` (`loot::panel::player_open_loot`; fuel within 3 m of the storage) | `vehicle_collisions`: unattached effects under `assets/content/vehicles/` named `collision`, `debris_effect`, `wheel-impact`, played where vanilla did while a vehicle of ours is within 12 m |
| `TriggerHurtNotChild` (`hurt.rs`; trigger set, boxes, overlap: `hurt_volume.rs`): per box, occupants = players and, unless `ignoreNPC`, NPCs (`IsNpc`: animals, NPC players, horses; × `npcMultiplier`) whose colliders are on its `interestLayers` and overlap it (other entity types not ported), taken on vanilla's 16 Hz physics grid (`body_pins::next_fixed_step`) in the step itself (deaths4-sleeperwound-s23: a wolf entering the ram's `PlayerRepelTrigger` first sets the `OnTick` phase; vanilla's enter at fixed step 734.0, the old one-step lag put ours a step late), and at once on a teleport (`hurt::force_update`, `ForceUpdateTriggers`); a heli's kill triggers follow vanilla's probed enters whenever the window probed them (a riderless grounded heli never sleeps, its wheels jitter the sign, unseen between poses and misread on them), else its pinned `linearVelocity.y < 0` (off between poses); the enters (`hurt_pins`, pins `hurt_enters`; measured: `data/repro/heli-kill.txt` + `data/probes-heli.toml`); an NPC's probed enters into an empty trigger (`OnEntityEnter` + an `IsInterested` ≤ 10 ms later; window-spawned NPCs left out: other ids) are a pin, pins `hurt_npc_enters`: one ours holds re-enters (fresh `DamageDelay`), since its brain is not ported (clans-results-s33: boar 29124 pushed out by `TriggerPlayerForce` walks back every ~0.31 s; its track has a 19 s gap with no viewer, nothing to seed a pose from, so ours held it inside); an `OnEmpty` (last occupant out) cancels `OnTick` before the step's enters, so a same-step swap restarts the ticks (drops-backpack-s21); `OnTick` every `1/DamageTickRate` while occupied (rescheduled as `InvokeHandler.DoTick`), occupants in `entityContents` HashSet order (`hurt_contents.rs`: enter order, freed slots reused; same-step enters by net id — PhysX's pair order is not ported): mounted on the source (or any vehicle, `ignoreAllVehicleMounted`) skipped, a player parented on the source (`HasEntityInParents`, `TriggerParent`) skipped, `activationDelay` since the box went active (trains, Bradley), `DamageDelay`, `RequireUpAxis`; damage `DamagePerSecond/rate`, × \|`GetSpeed`\| when the prefab sets a GroundVehicle or RidableHorse `SourceEntity` (a standing horse hurts for 0; the siege weapons set none: full damage, the weapon as initiator, riders hurt too); `OnAttacked` with Flesh (a player or `BaseNpc`; none on a Gen2 animal) at the occupant's +1 m, then `ImpactEffect`. A trigger switched off in the prefab (truth `$inactiveSelf`: the siege tower's front/rear, the horse's front) never runs (probed, repro-gf7 r1: the tower's never `OnEnable`). Front/rear triggers of bikes, snowmobiles, cars and trains only beyond ±1 m/s (`GetSpeed` = `linearVelocity` at the step's start; ours reads the pinned pose step, which a spawn pop's depenetration inflates: car-calf repro r1 measured -0.41 vs +0.92 m/s, so in a window that probed `OnEntityEnter` they take a new NPC only in a step where vanilla entered one into some trigger, pins `hurt_npc_enter_times`, msgs-holster-s36; a new player only where vanilla's `IsInterested` took that player within the step or its probe was capped, pins `hurt_enters` + `hurt_capped`, itemact-throw-s31: car 38330 pushed out of deployables at Unity's default 10 m/s `maxDepenetrationVelocity`, 0.63 m per step, while vanilla never ticked player 37171) (their other triggers, a car's `PlayerRepelTrigger` under its chassis, always on; a train's off); the crane's `OnTriggers` only with the engine on; a helicopter's kill triggers (`BaseHelicopter.VehicleFixedUpdate`: `SetActive(velocity.y < 0)`, no engine or rotor condition) while its pinned track descends, by the last recorded move (the velocity carried into the pose the step's overlap takes; a fresh heli's first pose turns them on: siege-wire-s4) (or the probed enters, above), and during a fresh heli's unrecorded fall (`track::Pending`: any fresh body first seen after ours' spawn, however soon; `entity.spawn` replies mark a body fresh) | `vehicle_pushes`: `SetInheritedVelocity` (`TriggerPlayerForce` push-out triggers) per userid, sent while the player is within 12 m of a vehicle |
| `RPC_WantsPush` (`push.rs`, MaxDistance 5): not mounted, not pushed within 1 s, the class's `CanPushNow` (`push_rules.rs`: all 16 overrides), a truth `rigidBody` → 3 calories and `SendChanges` (the push's forces are the pinned poses). Siege weapons (`siege.rs`): `SERVER_StartPulling` (MaxDistance 3, `CanPullNow`: 3 calories, `Reserved12`) / `SERVER_StopPulling`, `DoPullAction`'s stop (the puller a metre off its pull point, dead or asleep → `CLIENT_StopPulling`); the catapult's `SERVER_ReloadStart` / `SERVER_CancelReload` (MaxDistance + IsVisible 3; `Reserved4`, `ReloadProgress` every 0.1 s by `0.1/reloadTime`, stopped past 5 m 2D, `catapult.reloadProgress` in its save); the ram's `RPC_OpenDoor` / `RPC_CloseDoor` (`Unused23`, `Reserved14`, the door effects) and the driver's `SERVER_WantsAttack` (`CLIENT_Attack`, `Busy` for `timeBetweenFire`, the swing, the catapult's fire, siege explosives: § Siege engines) | `vehicle_deaths` (`death.rs`): each helicopter `EntityDestroy` (Gib) in the frame of an explosion at it — vanilla's collisions dealt the damage. At that time `BaseHelicopter.OnDied`: the explosion to everyone, 12 fireballs (each the recorded `fireballs` pin nearest the centre, else rolled), `Kill(Gib)` |

Spawn-time items (uids in vanilla's `TakeUID` order): a spawned `ModularCar`'s module and
chassis containers, chassis item and one module item before each preset module entity (the
template children), then `HandleAdminBonus` (fuel stack, tier parts per engine slot;
`modular_car.rs`; a loaded car's load-time takes are not ported). `MountedWeapon` guns
(`mounted_weapon.rs`): created 0.5 s in and networked as the turret's children on bone `attach`
(local pose zero; the twin guns' ~1e-5° rotation is not reproduced); aiming and firing are not ported.

Driving inputs, wheel speeds and joint angles in the update RPCs are vanilla's resting values (the
ram's closed door 90°). The invoke jitter draws a per-vehicle `UnityRandom` (seeded by net id), not
the shared `SimRng`, so other unpinned draws are not shifted. The animal bite pins skip a hit
whose Flesh impact sits at the player's local (0, 1, 0) in the same frame: that is a hurt
trigger's (docs/server/ANIMALS.md).

## Siege guns (BallistaGun family)

`BallistaGun` (ballistagun.static, and the seat of `ballista.entity`) → `Cannon`
(cannon.deployed, cannon.land.static) → `Mortar` (mortar.entity), in `vehicle/ballista/`. Fully
ported and deterministic, nothing pinned. Each fn carries `/// port:`; unported vanilla calls are
named in its tag.

| Module | Ports |
|---|---|
| `mod.rs` | `Gun` component, `ServerInit` (draw `BallistaGun.ServerInit`), `ServerTick` (0.015 s), `Save`, per-frame timers in net-id order |
| `aim.rs` | `UpdateManualAim` (tick `mouseDelta` + keys), `ClampPitch/Yaw`, `TryGetAppliedAimDir`, `RotateBallista`, `ResetAimToCurrentRotation` |
| `pose.rs`, `body.rs`, `defs.rs` | node world poses through the prefab chain (`math::unity::transform`); prefab colliders on yaw/pitch nodes follow the pose; per-prefab defs |
| `checks.rs` | `HasGround` (+Cannon's), `CanRotateInDirection`, `MoveMountAnchor`, `TryRotate`/`CheckBallistaBounds` sweep, `CanSeeFirePoint` |
| `collider.rs`, `clipping.rs` | `TogglePlayerServerCollider` (truth capsule, dynamic, owner = gun); `BaseMountable.IsSeatClipping` (mount gate, run under a `mounts` pin too; ownerless gun dismounts its rider in `ServerTick`). Other mountables: `vehicle/clipping.rs` (seat's own gate in `AttemptMount`, a vehicle's per mount point in `GetIdealMountPoint`, `BaseVehicle`'s `checkVehicleClipping` overlap; eye = components.json `eyePositionOverride`); under a `mounts` pin it runs (probes pair) but the pin decides; vanilla's probe records both overloads (`clipping::probed`). `CheckSeatsForClipping` (`VehicleFixedUpdate`) and `IsSeatVisible` not ported |
| `hooks.rs` | `OnPlayerMounted/Dismounted`, `AttemptMount`, `OnParentChanging`, `SendAimDir(Immediate)` (0.2 ± 0.05 s, 0.03° threshold) |
| `reload.rs`, `ammo.rs` | `ReloadStart/Progress/StopReload/CancelReload` (+Cannon/Mortar overrides), `LoadAmmo`, `SwitchAmmoTo`, `GetAmmoFromPlayerInventory`, `AdminReload` |
| `fire.rs` | `FireClientProjectile`, `VerifyClientRPC`, `IsFireRPCInvalid` (+Cannon), `ValidateFirePos`, `SERVER_OnProjectileFired`, Cannon `RequestLightFuse`/`LightFuse`/`Fire` (via `vehicle/fire_projectile.rs`) |
| `mortar.rs` | `Mortar.Fire`: spread (`GetRandomFireOffset`), `GetRequiredVelocity`/`CalculateDesiredLaunchVelocity`, lateral curve, recoil, condition −15 |
| `load.rs` | `Load` from `SavedRecord` (ours and vanilla's `.sav`), `PostServerLoad` → `RotateBallista(1000)` |
| `damage.rs` | `Hurt` → owner Ballista (`Outcome::PassedOnDied`); Cannon/Mortar `ScaleDamageForPlayer` (`mountedProtection`) |
| `owner.rs` | `CanRotate`; Ballista `Reserved7` = no pinned move within 0.25 s && !`InUse` |

- RPCs (`rpc.rs`, generated guard order): `SERVER_SwitchAmmoTo` (CPS 5), `SERVER_ReloadStart` /
  `SERVER_CancelReload` (CPS 3, FromMounted), `SERVER_FireClientProjectile` (CPS 1, FromMounted),
  `RequestLightFuse` (CPS 5, IsVisible + MaxDistance 3; Cannon only, Mortar no-op). Out:
  `CLIENT_ReceiveAimDir`, `CLIENT_StartReloading`.
- Console (`admin/mod.rs`): `ballistagun.reload <ammo>` (guns ≤ 10 m), `cannon.adminfire`.
  Convars read: `antihack.eye_protection` / `eye_forgiveness` (`guns/eye.rs`).
  `cannon.ignore_boat_mount_restrictions` not ported (unused server-side).
- Data: entities.json gun fields (`truth::ballista_fields`); components.json `BallistaNodes`
  (`truth::ballista_nodes`: root-first node chain with local TRS for every Transform field,
  `areaChecks`, `playerServerCollider`, eye nodes `eyePositionOverride`/`eyeCenterOverride`);
  explosives.json (`initialVelocity`, `runSpawnHitChecks`, `MortarServerProjectile`). Truth keeps
  -0's sign (`Out.SignedZero`): node rotations compose bit-exact only with it — a truth older
  than 2026-11-03 lacks eye nodes and signs, re-run `task truth`.
- Math: `math::unity` (managed + native UnityPlayer ops, bit-exact vs `unity_math_cal.json`).
- Tests: `tests/server/tests/ballista*.rs`. Probes: the family's fns in `data/probes.toml`; live
  checks: `task repro:run -- data/repro/siege.txt` (docs/net/REPRO.md).

Parity:

| Area | Status |
|---|---|
| Mount, aim, clamps, `MoveMountAnchor`, `CanRotateInDirection`, `TryRotate`, `IsSeatClipping` | probes equal vanilla (repro) |
| Reload progress, ammo, switch | probes equal vanilla bit-for-bit (Mono double intermediates) |
| Ballista bolt fire, mortar fire (spread, speed, lateral, recoil; `math::curve` cubic) | probes equal vanilla; mortar curve bit-exact vs a vanilla shot |
| Save/Load (`ballistaGun`) | vanilla repro `window.sav` → ours: 0 byte diffs |
| Cannon (fuse, `Fire`), hurt redirect, mounted protection, `Reserved7` | unit-tested only |

Known divergences:

- `ServerTick` dt is wall clock (`RealTimeSinceEx`); replays pin vanilla's ticks and dts
  (docs/net/replay/HOW-IT-WORKS.md § How it works (Pins) `ballista_ticks`; a moving Ballista's riderless gun: its
  `vehicle_tracks` entry's `gun_ticks`), so `RotateBallista` runs and dt match vanilla's. A pinned
  gun's unturning ticks (`CanRotate` false) are not run: their probes are vanilla-only.
- `MoveMountAnchor`'s SphereCast lift goes ×50 into aimDir, so a 1-ulp hit drifts the pose
  ≤ 2 mm (muzzle, FirePoint, rider eyes → `CanSeeFirePoint`, mortar `DoMovement`). Mesh hits
  (foundations, layer 21) are PhysX-exact since 2026-11-05: 14 hunt-7 guns' anchors now equal
  vanilla all window long. Capsule hits (a mortar's own tube, r 0.06) have been PhysX-exact since
  2026-11-08 for ~95 % of poses: the capsule scale is frozen at spawn (`Gun::spawn_pose`).
  Terrain hits are still 1–8 ulps off. The mortar's two tube capsules (layers 13 and 0, a few
  ulps apart in the prefab) often tie exactly; vanilla takes the layer-0 one once the gun has
  turned, the layer-13 one before (`world/query.rs` `later_part_wins_tie`). See
  docs/physics/PHYSICS.md § Sphere sweeps.
- `TryRotate`'s `rotation = q` stores `q` unwound by each ancestor's inverse, root first
  (`transform::local_for_world`); inverting the composed parent rotation was an ulp off on every
  mortar pitch write (hunt-12 s4: probes unequal 9613 → 3422 with the tie rule).
- Not the hierarchy fold (2026-11-04): from vanilla's probed root/yaw/pitch locals, our child-upward
  `transform::world_rotation` gives vanilla's mortar `pitchTransform.rotation` 61/61 and
  `FirePoint.forward` 66/66 bit-exact; root-down 0/61 and 1/66.
- A fresh Ballista is `Reserved7` from its first frame; vanilla's body is awake for its first
  moments. Other vehicles in a replay (`track_pins.rs`): `Reserved7` = pinned sleep &&
  `!AnyMounted` (`InUse`; ModularCar's override is pose-unchanged, riders ignored). The sleep is vanilla's snapshot flips (tools/replay
  `vehicle_tracks.stationary`; the first is the state when first seen, set without a send); a
  mount clears it in ours' own frame, riding the mount's update, and a pinned clear while ours has
  a rider is taken as the mount's, not a wake. A snapshot repeating every flag to the same viewer
  (no `GroupEnter`/`GroupLeave`/`EntityDestroy` between: a respawn re-enters every group and
  resends unchanged) within 0.3 s of a real flip is a flip and back between two sends and
  re-sends (`vehicle_tracks::repeats`, drive repro r7: 0.12, 0.25 s; a body that never flips
  repeats on other fields' sends, vehicles4's magnet crane every 0.125 s). A track ending awake,
  seen asleep before, goes back to sleep 0.04 s after its last pose (r7: last pose send → sleep
  snapshot 0.040–0.044 s), without a send: no viewer saw it, and vanilla's end saves have it
  asleep (mount-staletick, sja2-firespread-s35, turret-hostile-s7). Never seen asleep (a fresh
  modular car) it stays awake, as those saves have it (mount-dpvshallow, netvis-dismountkill).
  It also stays awake when its last pose falls within 1 s of the end save (tools/replay
  `mark_moving_at_save`). itemact-throw-s31's snowmobile was 0.22 s from the save and still moving
  in vanilla's; the asleep cases above were ≥ 5.4 s.
  Live: not ported (no rigidbody sleep).
- Cannon is unit-tested only: the bot cannot deploy it yet (needs a construction; on a
  `PlayerBoat` needs boat building, out of scope). Ballista hit redirect never seen live.
- Not modelled: `RefreshLastUseTime`, NPC noise, `InSafeZone`, waterlogging, `DoRepair` (with the
  hammer's), `OnDied`'s owner `Die()` (unreachable, see `damage.rs`); on impact
  `ItemModProjectileRagdoll`, water explosion effects, vehicle deaths from hits.
- `Transform.InverseTransformPoint` and the `position` setter (`MoveMountAnchor`): Linux oracle
  rows `set_position` are bit-exact under unit-scale parents; non-unit scale is off. A spawned child's
  networked rotation still goes through `world_object::euler_of`.
- Botfarm triage (hunt-1, 2026-11-03): after the probe pairing fix (docs/net/PROBES.md
  § Comparing), gun-fn causes are the SphereCast drift above, or guns that exist on one side only
  (a placement diverged: building). `DoMovement`: shells fired on one side only, the drift into
  the launch velocity, and the first steps of a hitch (vanilla bursts them; values equal).

## Replay status (2026-10-30, vehicles2 on master 982ebf9)

botfarm differ/actions: batch-3 6613 → 6431 of 14152, batch-2 11979 → 10929 of 26911,
batch-1 540 → 541 of 2848 (noise). The siege-weapon trigger impacts went from 789 missing
`fleshbloodimpact(other)` to ~240 missing and ~240 extra: vanilla's occupants enter and leave a
box at physics moments ours places 0.5–1 s apart (bots pushed out of a fresh catapult).
NoClip against settled hackable crates is left to AntiHack: their poses are now pinned, the
noclips happen while the crate rests where vanilla's did (vanilla does not flag those).

## Replay status (2026-10-30, vehicles3 on master dbbfb17)

botfarm batch-3 differ/actions: 5841 (master) → 5780 of 14152 (6372 on master 76a760e before
master's AntiHack/determinism merges); batch-2 10774 (76a760e) → 10209 of 26911; batch-4 4571 of
13574. `BroadcastSignalFromClient` takes `FromMounted` (`vehicle::from_mounted`): a vehicle with
child seats has no rider of its own, so vanilla refuses it from a seat (only the Ballista's
`GetMounted` is its driver). The `mounts` pin is seat-agnostic (the player's own snapshots):
`not mounted in the recording [user N]` is vanilla refusing; report windows show every bot's
log lines. Trigger impacts
(`fleshbloodimpact(other)`) 246 missing / 246 extra → 247 / 175: the per-frame overlap ran ~60 ms
ahead of vanilla's ticks, one physics step late it runs ~30 ms behind (the remaining phase error
moves an impact across an action window now and then). Most of what is left is occupancy: whole
tick runs vanilla has and ours not (or the reverse) where bots stand at a box's edge — vanilla's
push-outs (`TriggerPlayerForce`) and rigid-body contacts move them, ours do not.

## ForcePositionToParentOffset in hunt-7 (2026-11-05, open)

Vanilla's AntiHack correction for every player (parent uid 0 in all of hunt-7), not TriggerParent:
`UpdatePositionFromTick` (stalled / too far → `ResetTimer`), `ServerFinalizePlayers` (an Invalid
position), `DismountPlayer` while parented, `RPC_StartClimb`. Ours' extras are cascades (the replayed
client never follows our force); their first rejection is a siege-weapon/horse dismount (20 of 69:
NoClip on the mortar's layer-0 collider or SpeedHack right after `RPC_WantsDismount`, though the
dismount pauses are ported) or a parked vehicle's layer-13 collider (14). Vanilla-only ones: NoClip
against a parked motorbike (layer 27) ours never flags, `teleportpos` ours didn't apply, dismounts
into terrain. The dismount NoClips (hunt-11: 19 in 15 windows, every seat type) were the client's
last mounted tick, sent before it saw the dismount: vanilla's finalized `modelState.mounted` is
`isMounted` (`UpdateModelState` in `CheckModelState`), so `UpdatePositionFromTick` drops it; ours
now sets that bit at finalize (`entity::antihack`). Fixed 2026-11-08. Ours does not clear a
client's own mounted bit there as vanilla does: a replay runs a frame between two ticks vanilla
receives in one, so a fuzz tick's junk flags (FLYING|MOUNTED…) would become ours' finalized state
and start `ShouldIgnore`'s 2 s admin-cheat window where vanilla's next tick overwrote them.

## Dismount points (`dismount_pos.rs`)

`GetDismountPosition`: a vehicle's mount point (`IsVehicleMountPoint`, by prefab) defers to the
vehicle unless `childMountableHandleDismountPoints`, a vehicle to its vehicle parent; `dismountStyle == Closest` sorts its points by squared
distance to the rider's `TriggerPoint` (its position as `mount::sync` last placed it), else prefab order. `ValidDismountPosition`, in order: clearance capsule (point +0.5 to
+1.3 m, r 0.5, mask 1537286401), `IsVisibleAndCanSee(point + up·0.5)`, then unless
`legacyDismount` `AntiHack.TestNoClipping` from `GetDismountCheckStart` (anchor + noclip offset,
Chair 0.32 back / 0.25 up, SitGeneric 0.26 / 0.25; `noclip_margin_dismount`, the mountable
ignored, vehicle layers skipped: `rsf_antihack::dismount`). Zipline, parachute and ragdoll ignore
their own colliders; the biofuel stir mount skips visibility and ignores its parent. No valid point,
or one over 10 m: `DismountPlayer`'s kill branch; `AttemptMount` refuses a seat without one
(`HasValidDismountPosition`); a pool table falls back to its anchor. A gun's points hang under its
aimed node chain (truth `BallistaNodes.transforms.dismountPositions`; the mortar's under
`mortarBaseRot`). A `MotorRowboat` at ≤ 4 m/s (its track's velocity) tries its valid
`stationaryDismounts` first, nearest the rider. Truth dumps before 2026-11-08 lack both: re-run
`task truth`. Not ported: `PlayerBoat`'s building-block check start.

A replayed dismount takes ours when it is within 5 cm of the recorded point, else vanilla's, logged
as `DismountPlayer: dismount point ours …, vanilla … — <prefab>: <point> <verdict>; …`. The pin is
kept for (hunt-11, 16 mount windows: 4 dismounts left):
- A boat with `Closest` (RHIB): its seats sync by `MountSyncType.Parent` (the rider parented to the
  seat), which ours does not port; the rider's position, and so the sort, differ.
- A vine (s35, s40): vanilla takes a later point than the first one ours finds clear (the tree's
  colliders are not in the bake).

## Horses (`rsf-vehicle` `horse.rs`, `horse_input.rs`, `horse_move.rs`; server `engine/horse.rs`)

A spawned `RidableHorse` runs the model: `ServerInit` (breed draw, wild single saddle
`Reserved9`, the decay draw; `UpdateClients` 0.333 ± 0.1 and `HorseDecay` as lockstep invokes),
`PlayerServerInput` (driver's `PlayerHorseInputProvider`: throttle, steer and its down time,
SPRINT press → `IncrementGait`, release at a gallop → `RetrogradeGait`, held 1 s steps, the DUCK
double tap within 0.25 s), `UpdateStamina`/`ReplenishStamina` (gallop drain halved on Road|Rail,
replenish moves core into stamina; full → forced `CLIENT_HorseUpdate`), and the fixed step
(`horse_move`: ragdoll stop, sleep after 5 s unridden, gait drop by speed and terrain roughness,
`UpdateOnTerrain`/ground-normal/`AutoAvoidObstacles` timers and their draws, the steer-only
throttle after 1 s, standing on a double tap with `CLIENT_Stand`). `MaxMounted` (Reserved11) is
the saddle's capacity (double 2, single 1). The body (forces, ground rays, normal variation,
obstacle casts, `IsStandCollisionClear`, velocity) is the engine's (`Env::horse_body`); the world
check pins it from vanilla's ` p=` dumps, else a resting body. Saved horses (and balloons) are
restored, in windows too (`entity::saved` defer_reason): their pinned tracks move them, storage
capacity is the saved `numStorageSlots`, health is clamped to the breed's max; a window replay's fresh horse takes the draws and the saddle but runs no model (its body is a
pinned track, its `CLIENT_HorseUpdate`s are pinned).
Not ported: leading, hitching/troughs, equipment and the double saddle, `ReplenishStaminaCore`
(eating), towing, collision damage, swimming forces, the ragdoll.
World check: data/scenarios/horse.txt (circle at a walk, sprint to a gallop and release, coast,
double tap stand, reverse, steer alone, dismount, sleep; dumps add ` r=` model and ` p=` body),
`task horse:world` **1001/1001** (2026-11-13). Vectors: data/vector-probes/horse.toml
(`PlayerServerInput`, `UpdateStamina`, `ReplenishStamina`) 25/25. Gotcha: a gallop into rough
ground or a slope ragdolls the horse (flags 0x200000): keep the circle on flat field.

### Horse decay (`clocks/horse.rs`)

`RidableHorse.HorseDecay` (60 ± 6 s invoke, from 10 min of uptime) lands on the restored horse
(a `Hurt`) or a dormant record (`clocks::horse::Target`): `MaxHealth / ridablehorse.decayminutes`, halved outside
(`IsOutside` from the bounds centre; a dormant record has no colliders, any hit is a roof). A replay
runs it on vanilla's recorded runs (ClockTap `horse_decay`: `MaxHealth` — breed data is not in the
truth — and the unsaved lastRiddenTime / lastEatTime / nextDecayTime). A capture older than
2026-11-05 has none: there a horse's probed `IsOutside()` (only HorseDecay calls it, past its
gate; tools/replay `decay_ticks.rs` `vehicle_decay`, dropped for a horse ClockTap recorded) is the
run, with vanilla's outside result (`horse::decay_recorded`); `MaxHealth` = `maxHealthOverride`,
else `startHealth × breed.maxHealth` from truth `horse.json` (`truth::horse`; Bay 1.1, the rest
1.0; none: no decay). Pinned: `vehicles3-horsedecay` (8 horses ×2, bit-exact).

## Spawned vehicles' save (`spawned.rs`)

A vehicle spawned at runtime (console, populations, template children) gets the child-id records
vanilla's `Spawn` sets once its template children exist (`children::spawn_filtered` →
`spawned::link`): `baseVehicle.mountPoints` (disk only; each mount point's seat by prefab, in
spawn order), `vehicleModule.socketIndex` −1 for an unattached module, `simpleUID` (the
`VehicleModuleStorage` storage unit), `camperModule` (locker, bbq, storage). A module's
`baseCombat.health` starts at its item condition: `SetUpModule` (`modular_car::set_up_module`)
overrides the template child's saved health (the truth run's own roll). A loaded vehicle
keeps its record. Not modelled: whether `storageUnitPoint` is active (an unattached fuel tank's
vanilla `simpleUID` can be 0).

## Car and balloon decay (`clocks/decay.rs`)

`ModularCar.DecayTick` and `HotAirBalloon.DecayTick` (60 ± 6 s invokes from a random 30–60 s
phase) run on vanilla's recorded runs: each `IsOutside()` call they make past their gates, from
the probe records (tools/replay `decay_ticks.rs`). A car's modules each take the largest module's
`MaxHealth` (item condition) / `modularcar.outsidedecayminutes`, × 0.1 inside; a balloon (restored or
dormant) `MaxHealth / hotairballoon.outsidedecayminutes` outside or fully inflated, no protection.
Not modelled: a dead car's decay (no `IsOutside` call), the inflated balloon's push.
`Bike.BikeDecay` (`MaxHealth / 1440` outside, none inside), `PlayerHelicopter.DecayTick` (`/480`
outside, `/2880` inside) and `BaseBoat.WaterVehicleDecay` (rowboat, RHIB, submarine: `/180`
outside, none inside, past 12 m of ocean depth the `deepwaterdecayminutes` rate; depth = ocean over
terrain, no waves) on the same records, as `Hurt(Decay, this, useProtection: false)`. A decay run
that makes no `IsOutside` call (a boat with `preventDecayIndoors` off) is not recorded.
`BaseSiegeWeapon.DecayTick` the same way (past 5 min unused): `MaxHealth / 600`, × 0.1 inside
(`vehicle::siege_tower`). `SiegeTower.Hurt` passes its scaled `HitInfo` to each drawbridge door
(`ProtectedHurt`), a door's hit goes to the tower. Gotcha: decay zeroed by the door's protection
leaves an all-zero list whose `GetMajorityDamageType` is the last type (Cannon), "an attack", so
every decay tick sends each door `Client_SetJustAttacked` (hunt-11: 15 firsts).

## Collision damage (`car_damage.rs`)

The amount is physics (`ProcessCollision` impulses, `OnHurtTriggerOccupant`): ClockTap records
each `DoCollisionDamage` (clock `car_damage`: vehicle, hitEntity, damage), RandTap the draws of
`EngineStorage.OnModuleDamaged` / `ModularCar.PropagateDamageToModules`. From there it is ported:
module split and propagation, module Hurt, engine-part wear (hunt-16: the v8 engine parts' condition
in 7 windows). Captures before 2026-11-11 have no records: those parts stay as loaded. An attack on
a car's module (`melee::on_attacked` → `car_damage::on_attacked`) takes the same module chain; a
module never dies (its `Die` is empty) and the car dies once every module is at 0
(`ModuleReachedZeroHealth`; `OnDied`'s dismounts and lock removal not ported). A bike's riders
take `Bike.DoCollisionDamage`'s share past `playerDamageThreshold` (driver `(d − t) / 2`,
passengers half, 9999 past `playerDeathThreshold`; the ragdoll is not ported).

Helicopters: `ProcessCollision`'s pending sum is pinned (clock `heli_damage`), `DelayedImpactDamage`
and `OnDied` are ported (`heli_damage.rs`, `death.rs`). A CH47 spawned at the origin
(`data/repro/ch47-origin.txt`, bigmap; probe capture out/botfarm/veh27/r1) hits a
`wall_300_pillar` at 27.6 m/s (pending 0.897, 4000 → 412 HP), a second impact 4 s later kills it.
`OnDied`'s `ServerGib.CreateGibs` (`death::create_gibs`): pieces from truth ch47.json `gibs`
(7, CH47 only); ours spawns 7 `servergibs_ch47` then the 12 fireballs, as vanilla; the replay
pairs neither (fresh ids). Their rest poses need `--features physx`.

## Engines and fuel (`engine/`, crate `rsf-vehicle`)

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

Server (`engine/`): fuel bikes, snowmobiles, modular cars (`car.rs`: modules' fuel burn in reverse
order before the car's `CheckEngineState`; seats live on modules, so `HasDriver`, mount flags,
`GetIdealMountPoint` (`car::seats`; a `WantsMount` on the car took the car itself before
fix-vehicles26) and `allMountPoints` go car → modules; `CheckEnableCentralLocking`'s `Reserved2`), engine storages
(`storage.rs`: refreshed on any item change by a per-frame poll and by `OnModuleDamaged`; saved as
`engineStorage`), minicopter / scrap heli (`Reserved4` starting, 5 s; `UpdateNetwork` sets the
wheels' grounded flags — no body: a spawned heli rests on all wheels — and clears them while
`SleepWheels` has them off; a woken wheel reports `IsGrounded` only after one simulate,
`Heli::wheels_off_last_step`). An `Engine` component holds the model; input from the mounted
driver's `serverInput`; each 1/16 s fixed step in net id order, descending; the model's clock is vanilla's
`Time.time` (`determinism::start::time`, `fixedTime` inside a step). Fixed steps (engines, MLRS,
cargo, CH47, patrol heli, Bradley) come from `clocks::fixed`: Unity's accumulator, one step per
grid point a frame's `Time.time` reached. Before fix-vehicles24 each system ran only on a frame
whose time was exactly k/16: lockstep every 2nd frame (unchanged), a free clock (live play,
window replays) almost never, so live engines never burnt fuel and cargo never moved. `UpdateClients` sends the live throttle/brake/steer and
handbrake. A car's health is its chassis item's `condition.max` (`ModularCar.StartHealth`).
Boats and balloons (`rsf-vehicle` `boat.rs`, no controller): MotorRowboat / RHIB
`VehicleFixedUpdate` (RHIB gas easing around the base call, BaseBoat's input reset while off,
BaseVehicle's `Reserved7` scope, the driverless steering drift — vanilla's swapped `Clamp` —
`SetFlags`, the fuel burn), `EngineToggle` (forced HasFuel; `RPC_EngineToggle` from the driver,
off in a dry dock; BoatAI's `StartEngine`, `DriverHeartbeat` and input: § Not ported, deep-sea
RHIBs), `HotAirBalloon.FixedUpdate` (a MonoBehaviour: after every mountable). The
fixed-step order is `AllMountables` from the end (newest first), then balloons. A used-up fuel item
leaves the tank — `OnFuelAddedRemoved` resets the check — only at the 1 s heartbeat's DoRemoves.
`SetFlags` is one `SendNetworkUpdate_Flags` scope: an `EntityFlags` message, never a snapshot
(`Env::set_flags_only`; as a full update it cost 5 regress entries one extra `update(target)` each
after a mount or push on a boat); `Set` writes at once, so `Reserved2`/`Reserved12` read the new
`On`; `Reserved8` = `RecentlyPushed` (`push::recently_pushed`). `Reserved7` (`DetermineIfStationary`:
velocity, riders) and `Reserved9` (`submergedFraction > 0.85`) are physics: kept as they are
(`Env::stationary`/`boat_submerged` → `None`), pinned in the world check. Boats run in
replays since 2026-11-12 (`vanilla_time_zero` gives the unsaved `lastHadDriverTime` vanilla's
`Time.time` 0). A loaded boat's `PostServerLoad` (`boat_load.rs`): `CheckInvalidBoat` after 1 s
(the saved `fuelStorageID` / `storageid` not live → `ActualDeath` a second later; not in replays:
a botfarm window's save is a live server's snapshot, and a BoatGroupSpawner RHIB's storages are
not in it — hurt-fire-s33), a dead one's corpse
state (`Broken`, `ActualDeath` after `vehicle.boat_corpse_seconds`). Vectors:
data/vector-probes/boats.toml on data/scenarios/boats.txt (`IsFlipped` unprobed: its calls follow
the clipping `CheckBox`; the oracle answers upright).
Submarines (`rsf-vehicle` `sub.rs`; solo and duo, controller with `Reserved1` starting):
`PlayerServerInput` (up/down, throttle, rudder, fire; a fresh move press starts an engine that is
off; every input resets `timeSinceLastUsed`), `MeetsEngineRequirements` = AnyMounted,
`ServerFlagsChanged` (lights `Reserved5` on with `On`), `VehicleFixedUpdate` (BaseVehicle's
`Reserved7`; nothing while stationary and off; oxygen: refills at the surface, drains below with a
rider, `oxygenminutes` 10; `CheckEngineState`; the burn `Lerp(idle, max, |throttle|)`; `Reserved6` =
a torpedo in the torpedo storage; lights off 300 s unused). `curSubDepthY` (water raycast) is the
engine's: the flat ocean (level 0) over the body, pinned in the world check. `SubmarineUpdate`
sends the live rudder, packed throttle/`GetUpDownInput` (auto-surface 0.15 past
`timeUntilAutoSurface`), fuel and oxygen. Torpedo fire (the driver's primary fire, in the water
and past `reloadTime`: the driver's `InSafeZone` (SERVER-WORLD.md § Safe zones) only resets the reload; else
`TryFireProjectile` at `GetSpeed() + 2`, `MarkHostileFor`, `TorpedoFired`; a fresh press that
launched nothing tells the driver `TorpedoFireFailed`, at most every 0.5 s) and `LightToggle`
(the driver's `Reserved5`). The launch (`engine/torpedo.rs`): the storage's last loaded
torpedo's `ItemModProjectile` prefab via `fire_projectile`, then `UseItem`; a used-up torpedo
stays listed at 0 until DoRemoves (`removes::queue_loot`), so `HasAmmo`/`Reserved6` still sees
it. The firing point is truth components.json's `TorpedoFiringPoint` pose (tools/truth
`VehicleDump`); `TorpedoServerProjectile.InitializeVelocity`'s turn (`fire_projectile.rs`
`torpedo_inaccuracy`: `Lerp(shallow, deep, InverseLerp(cutoff, cutoff + 2, depth))` degrees about
up, a `Vector3Ex.GetWithInaccuracy` draw on the server stream; depth under the ocean at rest).
Gap: the projectile's water steering in flight.
Not ported: collision damage (`ProcessCollision` impulses), the body's forces. Vectors:
data/vector-probes/submarine.toml on data/scenarios/submarine.txt (the one collision-damage tick
dropped from data/vectors: physics; `rsf.torpedo <sub> <n>` loads torpedoes).
Helicopter collision damage (`heli_damage.rs`): the impact sum is physics, so ClockTap records
`BaseHelicopter.DelayedImpactDamage`'s `pendingImpactDamage` (and `MaxHealth`) as clock
`heli_damage`; replays pin it like `car_damage`, and the world check replays it as
`rsf.heli_impact <tag> <dt bits> <max bits>`. Ported: Hurt(pending × MaxHealth, Explosion, self,
no protection); `PlayerHelicopter.OnDied` gives riders 1000 Explosion, then the death effects;
the death pins skip a helicopter already dead (`death::Died`). Gap: a decayed helicopter dies
through `melee::on_died` (no explosion).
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
AttackHelicopter (`attack_heli.rs`, `Heli::attack`; server `engine/attack.rs`, `engine/rockets.rs`):
a heli engine without flares and without wheels (truth `wheels[].groundedFlag` per prefab,
`VehicleFields::wheel_flags`: none, so no wheel flags; `IsGrounded` is vanilla's wheel-less
0.5 m raycast from `position + up × 0.1`, the heli's own colliders skipped, `ground::heli_ray_grounded`;
riderless and grounded, `SetDefaultInputState` leaves throttle 0, airborne −1); `OnFlagsChanged` lights (`Reserved5` while starting/on), `PilotInput`
(FIRE_PRIMARY held → `TryFireRocket`, then `MarkAllMountedPlayersAsHostile`; a fresh press that
fires nothing → `WeaponFireFailed` when the pod is empty; a FIRE_SECONDARY press → `TryFireFlare`,
else `FlareFireFailed`), the gunner's input time, `RPC_Open/CloseGunnerView`,
`RPC_SetRocketAmmoType` / `RPC_TriggerRocketReload` (driver, IsVisible 3) and `PrePlayerDismount`
(`Reserved9`; not opened in a safe zone). The pod (`AttackHelicopterRockets`, `rockets::Pod` on the
`rocketStoragePrefab` child; fields: truth `attack_heli.rs`): `CanFireRocket`/`IsReloading`
(0.5 s apart, 6 per 8 s reload), `GetRocketAmount` by `preferredRocketType`, the muzzles
alternate right first (components.json `AttackHeliRocketMuzzles`, tools/truth `VehicleDump`),
`TryFireProjectile` (shared with the torpedo, `engine/torpedo.rs`; the heli's
`FilterServerProjectileAmmo`) at `GetSpeed() + 2`, the tube effect on bone `MuzzleL/R`,
`RPCRocketFired`; flares: `TryTakeOne` (a split takes a uid), the effect on `FlareLaunchPos`,
`RPCFlareFired`. `LaunchFlare`'s two `HeliPilotFlare`s are server-only seeker targets (no
entity): not created. The pod's `OnItemAddedOrRemoved` (`rockets::poll`: an inserted item, not
a stack merge, zeroes `rocketsSinceReload` and inside the firing intervals `ResetFiringTimes` +
RPC). `PassengerInput` (view open, engine on): the turret's `InputTick`, then FIRE_SECONDARY held
→ the gunner's `TryFireRocket` (`WeaponFireFailed` on an empty fresh press). The turret
(`engine/turret.rs`, `turret_aim.rs`; the `turretStoragePrefab` child): `RefreshGunState` an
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
any trigger). Not ported: gunner input reset. World checks (2026-11-13, staged truth out/truth-stage/veh15-full): `task vehicles3:world`
**637/637**; `task vehicles4:world` (turret and gunner; out/vectors/vehicles4) **635/637**: the two
left (f658–659, `h=` throttle −1 vs ours 0) are physics. The first stale-input
`SetDefaultInputState` after both riders left finds vanilla's body off the ground for one step
(its 0.5 m raycast misses; the stale DUCK input kept `ApplyForceWithoutWheels`' hover force on
until then); ours has no body, so it stays grounded. Exact needs the body or a pinned
`IsGrounded`. Projectiles
step in the FixedUpdate slot (`weapons::fixed_step`, before Update): rocket hits and the heli's
death land on vanilla's frame.
Kayak (`rsf-vehicle` `kayak.rs`, `Kind::Kayak`; server `engine/kayak.rs`): no fuel, no controller.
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
dumps add `y=`), `task kayak:world` **637/637** (2026-11-13). Gotcha: by the south beach statics
(layers 16/28) clip vanilla's front seat off at once and block ours' dismount points (no body
drift: ours kills the rider), so the scenario sits in open water.
HotAirBalloon (`rsf-vehicle` `balloon.rs`, server `engine/boat.rs`): `EngineSwitch` (IsVisible 3;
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
Gaps: Bike bunnyhop, `ToggleAutoHover`. Waterlogging uses truth components.json's
`Waterlogged` point (tools/truth `VehicleDump`), else the vehicle's origin. Installed in the shared
out/truth/26139947 on 2026-11-12 (regress 156/156 on it first); again with `TorpedoFiringPoint`
and the new terrain.json the same day (regress 164/164 staged; the old file is
components.json.prev).

## Player boats (`rsf-vehicle` `player_boat/`)

Engine-free, vector-checked (data/vector-probes/playerboat.toml on data/scenarios/playerboat.txt;
2026-11-13: 64 pass, 2 skip): `CheckForPlayersAboard` (`AnyPlayersOnBoat` a leaf: driver, block
`TriggerParent`s, ramp/plank/ladder riders; the grace window; `approxTimestampNoPlayersAboard` =
realtime), `NeedsPowerDown`/`PowerDown` (every sail `Raise(null)`, every engine `TurnOff`, each
wheel's `ResetSteering` — no wheel, no steering reset), `CurrentThrust` (anchored 0; `SailThrust`
and `EngineThrust` each a float sum), `EngineOn` (thrust, or the rudder past 0.02),
`EngineOnEligible` (`IsFlipped` unprobed: upright), `CalculateDesiredDrag` (no thrust 1.5, else
`DragByAngle.GetDrag` over the baked table — the bake is spherecasts against the hull: an input),
`BoatDecay` (→ `WaterVehicleDecay(60, timeSinceLastUsed, decayminutes ×2, decaystartdelayminutes)`),
`Sail.Lower`/`Raise` (Busy + Lowering/Raising, `timeUntilLoweredRaised`, the `OnFully…` invoke;
the thrust ramps over it), `SmallEngine.TurnOn`/`TurnOff`/`TryUseFuel` (quirk: a dry tank sets
`Reserved4`, then turns it off; the burn runs either way). `CalculateAdjustedMaxVelocity` passes
2/2 over truth's shore map (§ Shore drift; both vectors sit within 20 m of shore, so the shore
term clamps to 0.3: a weak check of the bilinear). `HandleBeachedPushing` is not ported. The tap builds the boat:
`rsf.bbsat <tag> <station> <prefab> <u> <v> <w> [yaw]` (a piece at build-area-local coordinates; a
block gets its own building), `rsf.call <station> FinishBuilding`, `rsf.tag pb PlayerBoat`;
`rsf.dumpboat` logs the boat's and its pieces' state. Not ported, server side: boat building
(`BoatBuildingStation`, blocks, `Init`: health/mass/buoyancy, parenting, deploy-and-edit), the
forces, anchors, cannons, wrecks. Lockstep start table: a loaded PlayerBoat's
`CheckForPlayersAboard` (2 s ± 0.2) and `BoatDecay` (60 ± 6), every loaded BaseBoat's
`CheckDriftToShore` (120 ± 12; the drift runs, § Shore drift).

## Shore drift (`shore_drift.rs`; `rsf-vehicle` `shore.rs`)

Truth `shore.<size>.<seed>.bin` (tools/truth `ShoreDump.cs`, per world: docs/truth/TRUTH-EXTRACTOR.md)
holds `TerrainTexturing`'s mainland/deep-sea `ShoreData`; `rsf_vehicle::shore` ports
`GetCoarseDistanceToShore`/`GetCoarseVectorToShore` (bilinear, the far edge's +1 tap dropped) and
`GetMap` (`DeepSeaBounds.Contains`). The server loads the map of its world at boot (`ShoreMap`;
none: boats never drift). `BaseBoat.CheckDriftToShore`: a fresh boat's `ServerInit` invoke (7200,
120 ± 12; a loaded one's is lockstep's start table, timer from the saved `shoreDriftTimerValue`);
the gates in vanilla's order (timer, `On`, mounted, parented, dead, `WaterFactor` < 0.1 over the
ocean at rest, `HasConnections` = a subscriber on the small-range group), then the coarse vector, the
`TraceAll` sphere sweep (radius `bounds.MaxExtent() + 2`, ours' physics, the boat's own colliders
and children skipped) and the move (colliders, group update, `SendNetworkUpdate_Position`).
Not ported: `DriftDelayed` and the kinematic check (PlayerBoat, Tugboat), Tugboat's players in its
`TriggerParent`, waves and water volumes in `WaterFactor`, the body's sleep.

## MLRS (`mlrs/`)

`MLRS` is a `BaseMountable` ridden on itself (no child seat). Prefab data comes from truth
entities.json (`truth::mlrs_fields`) and components.json `MLRSNodes` (`hRotator`, `vRotator`,
`firingPoint`: locals as `<field>.local`).
- **Ported:**
  - `PlayerServerInput` (±1 up/down and left/right).
  - `VehicleFixedUpdate` on the 1/16 s grid, newest first; not in a window replay off lockstep
    (`off_fixed_grid`: chance grid hits sent realign updates vanilla never sent). While broken it only syncs the
    `Reserved8` module flag, until 20 min pass and `SetRepaired`. Otherwise:
    - the storage state;
    - the target walked by the input, 75 m/s, while usable and mounted;
    - realignment while not firing. The first load snaps; later steps run `MoveTowardsAngle`.
      `Ballistics.GetAimToTarget`, then `TryGetPhysicsProjectileHitPos` over ours' physics.
  - `SetUserTargetHitPos`: clamped to the map, on the water or terrain surface, and pushed out of
    safe zones (truth `safezones.<size>.<seed>.json`, `world::safe_zones`).
    Gotcha: vanilla zeroes the true target's y once any safe zone exists.
  - `Fire` (`Reserved6`; `FireNextRocket` every 0.5 s). Each rocket is fired with
    `insideUnitCircle × radius mod` through `torpedo::try_fire_projectile_ent`, its gravity set
    to the aim's. `FireProjectile`'s launch offset is 0 here (the default 1 m was used before
    fix-vehicles23).
  - `EndFiring`: the aiming module loses 1 condition and, broken with max ≤ 5, is removed at the
    heartbeat; then `Broken`.
  - `AdminFixUp`.
  - `Save`/`Load` (`mlrs/save.rs`). A save's MLRSs init after the combat data (rocket
    projectile) is installed: `mlrs::init_restored` from `runtime::install_world_data`.
  - `OnChildAdded`: the storages' ids, linked every frame until spawned (`link_storages`), so a
    fresh MLRS saves them though no fixed step ran. `lastSent*` is taken when ours marks the entity dirty.
    Gotcha: every load restores the launcher settled on its target (as in a window's live save).
    A boot's `Load` re-aims at `TrueHitPos` instead; doing that in a replay makes the first step
    realign and send an update vanilla never sent.
- **Client RPCs** (`mlrs/rpc.rs`, guards from surface.json): `RPC_SetTargetHitPos` and
  `RPC_Fire_Rockets` for a player mounted on it, `RPC_Open_Rockets` / `RPC_Open_Dashboard` open
  the child storage. Not vanilla-checked (no capture fires one).
- **Not ported:** the rocket owner's kill credit, and the module item's `repairable` test.
- **World check:** data/scenarios/mlrs.txt (`task mlrs:world`; dumps add
  `m=User:True:hRot:vRot:gravity:ammo:realigning:next:radiusMod`). 2026-11-14: 799/903 (the
  120/903 of 2026-11-13 predates later merges).
  - The rest is in `TrueHitPos` (≤ 16 ulps in x/z; up to 763 in y on
    seabed hits) or `HRotation` (≤ 5 ulps): terrain raycasts and the native transform's floats.
  - Flags, ammo, firing, gravity, the target and the rockets match on every line.

## Terrain (`rsf-vehicle` `terrain.rs`; server `engine/ground.rs`)

`VehicleTerrainHandler.FixedUpdate` for bikes, snowmobiles and modular cars: while not stationary,
every 0.25 s ± a `Random.Range(-0.025, 0.025)` draw (site `VehicleTerrainHandler.DoTerrainCheck`)
a ray 0.5 m up the vehicle's up and 1.5 m down it (mask 161546241) names the surface: terrain =
truth terrain.json's splat material at `GetSplatMaxIndex(point)` (tools/truth `WorldDataDump.Terrain`),
road names `rock`/`concrete`/`gravel`/`metal`/`path` → Road, `snow`/`sand`, `zero friction`;
no hit → ungrounded. Gap: another collider's PhysicMaterial name is not in the bake (Default),
and `TreatSnowAsIce` tags are unknown. The snowmobile's `GetModifiedDrag` (on `CarPhysics`'
0.25 s drag refresh, body awake): off snow/sand/ice and grounded, `prevTerrainModDrag` moves to
`badTerrainDrag` (truth, 1.5) at 0.33/s; `InSlowMode` (`Reserved8`) once it gets there. The
damping it sets and `SetTempDrag` (hurt-trigger contacts) are physics.

## Trains (`rsf-vehicle` `train.rs`, `complete_train.rs`; server `engine/train.rs`)

The 1000 map has no surface rails, but its tunnel network does (the spawn population puts two
workcarts there at t≈64 s); the 2000 world is not needed. Ported (vector-checked,
data/vector-probes/trains.toml on data/scenarios/trains.txt): `TrainEngine.PlayerServerInput`
(throttle steps per press and per 0.55 s held, the `SetThrottle` / `SetTrackSelection` RPCs, the
horn `Reserved8`), `MeetsEngineRequirements` (a driver or a set throttle, and someone aboard:
mounted or in the platform's `TriggerParent`), `ServerFlagsChanged` (lights `Reserved5` and the
`CheckForHazards` InvokeRandomized with the engine; off clears `Reserved6`), `CheckForHazards`
(`HasValidHazardWithin` over `Lerp(40, 325, |speed| × 0.05)`), `PlayerDismounted` (horn off;
BaseVehicle's `ClearRecentDriver` invoke), `LightToggle`, `VehicleFixedUpdate` (BaseVehicle's
`Reserved7`, `CompleteTrain.UpdateTick` for one car — forces from pitch and throttle, damping,
the ±24 clamp, sleep after 10 s still —, the engine check, the burn `Lerp(idle, max, |throttle|)`,
the sync vars: `FuelAmountSync` / `NumConnectedCarsSync` queue a `PackedSyncVar` through
`WarmupSyncVars`, `LinedUpToUnloadSync` goes out at once as a `SyncVar` — `engine/train.rs`
`store_syncs`, `entity::sync_vars::send_now`; the three LE i32s are the saved `syncVars`). Physics stays the engine's: the spline walk (`FrontTrainCarTick`), collisions,
`IsAllAsleep`; truth has no rigid-body mass or damping, so the server takes the track speed from
the world check's pins or the body (`Env::pinned_track_speed`); the integration is vector-only.
Not ported: coupling (a workcart has none), the coaling tower's unload line-up, hazard spline
walks (pinned `Reserved6`). World check: `task trains:world` (`rsf.spawnat` puts a workcart and its driver on
the tunnel track; dumps add `t=throttle:holdTime:trackSpeed:selection:fuel:cars:linedUp`).

Spawn (`engine/train_car.rs`, `engine/train_track.rs`; truth `trains.<size>.<seed>.json` from tools/truth
TrainDump, `RSF_TRAINS_JSON` overrides): `TrainCar.ServerInit`'s invokes and `Random.Range(20,
40)` draw, then `TrainCar.Spawn`'s snap — the front bogie onto the nearest spline point
(`TryFindTrackNear`, 15 m; the WorldSplineData LUT lerp, `GetDistance`), the rear
`distFrontToBackWheel` back along the track (`MoveAlongSpline` across connections, default
selection), the car between them; a rear at the end of the line walks the front back up from
it (`rearAtEndOfLine`). The bogie yaws (`Vector3.SignedAngle` of the wheel tangents) and the
item storage child go into a spawned car's `baseTrain` (`train_car::base_train`; `time` stamped
per send). A spawn group's vehicle gets its ServerInit children
(`children::spawns_own` → `spawn_for`: the workcart's fuel and item storage, driver seat). Gotcha:
`TryFindTrackNear`'s candidates are vanilla's Terrain-layer colliders in the sphere; ours tries
every spline. A fresh car whose `WorldSpaceBounds` hold a Vehicle World collider not its own dies
(`SpaceIsClear`, `space_is_clear`; the snap moves the car's colliders first; tests/train_space.rs
checks its 14 baked Vehicle World parts and a second car on the spot); a car with no track within
15 m dies too (`killofftracktrains`, loading included). Not ported: couplings, `TrainCarUnloadable`'s loot fields,
`ConvarControlledSpawnPopulationRail` (no sidings on the 1000/12345 map: `sidings` is empty), the
`UpdateClients` / `DecayTick` bodies (cadence only).

## World check (`task vehicles:world`)

`tests/vehicle_world.rs` replays vanilla's det run of data/scenarios/vehicles.txt on ours (the
event_world harness: det clock, draw census, invoke order) and diffs each `rsf.dumpveh` line per
tag (`[rsf-tap] veh`: flags, fuel, pending fuel, next check, cached HasFuel, throttle, brake,
health, driver, speed, steer, engines / `h=` heli input). `GetSpeed` is pinned from vanilla's
dumps. The scenario commands (`rsf.input`, `rsf.fuel`, `rsf.dumpveh`, `rsf.give` into an engine
slot, `AttemptMount` via `GetIdealMountPointFor`, `EnsureDismounted`, `RPC_Open|CloseGunnerView`;
`rsf.input <p> <buttons> [mouseDx] [pitch,yaw]` sets the aim angles) are in `engine/scenario.rs`;
the attack heli's dump appends ` g=GunState:clip:inventory:…` (compared up to inventory). Capture: the command in the scenario header (`OUT=out/vectors/vehicles`, the
test's default; `RSF_VEH_WORLD` points elsewhere). The harness runs lockstep's start invokes
(`start::start_invokes`: the oil rig's puzzle reset spawns three BoatAI RHIBs at f128, the first
HasFuel drawers), restores the save's balloon, puts the heartbeat on whole start seconds, and
replays vanilla's collision damage (rand.jsonl `car_damage`) as `rsf.collide <tag+offset> …`
steps, and its helicopter impacts (`heli_damage`) as `rsf.heli_impact` a frame later
(`DelayedImpactDamage` is an `Invoke`: LateUpdate, after that frame's dump). Each tag's first
dumped flags are pinned back to its spawn's second step (the body's state before the first dump
is physics: h1 sleeps, so no wheel flags). The census keys `DoTick` jitter draws by vanilla's net
ids; `census::VanillaIds` maps a tag to vanilla's id (`event_world::run_scenario` fills it from
the log's tagged spawns and `rsf.tag` replies for every scenario world check; an untagged child of a
tagged spawn takes vanilla's id at the same offset, e.g. the attack heli's turret). The capture needs `RSF_DET_INVOKES`. 2026-11-12: **24865/25208**
(21910 before fix-vehicles11; 18701 before fix-vehicles10; needs truth terrain.json). Ported on
the way: BaseVehicle's `Reserved7` scope for every family, engine on or off (`rsf-vehicle`
`base.rs`); the heli's `SleepWheels`/`TryWakeWheels` (no wheel flag while stationary),
`IsGrounded`'s `cacheGrounded` while stationary and its one-step contact delay after a wake;
`lastEngineOnTime` = `realtimeSinceStartup` at `ServerInit`, restamped on every flag change while
off; the heli's `UpdateNetwork` as a lockstep invoke; the terrain check and the snowmobile's slow
mode (§ Terrain). Left, physics only (343 lines):
- h2 (339 engines, 124 flags, f2801–3139): h2 spawns 25 m up and falls, landing at f2913; no body,
  so its wheels rest from the spawn (flags and a `lastEngineOnTime` stamp at f2800, vanilla's at
  the landing). Exact needs the rigid body (gravity, PhysX `WheelCollider` contact:
  research/physx-stage14-vehicles.md) or pinned per-wheel `isGrounded`.
- h1 roll/pitch f66–69 (4): vanilla's resting body is tilted (`Dot(up, right)`/`Dot(up,
  forward)` ≠ 0 in `SetDefaultInputState`); ours sits level. Needs the body's resting pose.

`task vehicles2:world` (pedal bike, tugboat, DPV; out/vectors/vehicles2): **4611/4611**.

Invoke order: vanilla runs `Invoke` one-shots in
`InvokeHandler.LateUpdate`, after the Update-phase scenario step and dump, so
`FinishStartingEngine` runs in a late phase (`Invoke::late`, `schedule::invokes::run_late_invokes`,
before `invoke_handler::late_update`); `CheckInvalidBoat` / `BoatActualDeath` too (both are
`Invoke`s, and `InvokeHandlerBase.LateUpdate` is `DoTick`'s only caller). `ServerMgr.DoHeartbeat`
(an `InvokeRepeating`: DoRemoves) runs after FixedUpdate, before `ServerMgr.Update`
(`item::removes::heartbeat_slot` in Inbound after the invokes, lockstep only; a used-up fuel
item's `OnFuelAddedRemoved` landed one dump late from Housekeeping, where window replays keep it).

Boats: data/scenarios/boats.txt (flat sea via `weather.ocean_scale 0`, a rowboat and a RHIB
spawned at the surface off the south beach, driven, toggled, left to drift and cut out; dumps
add `b=steering:gasPedal:lastHadDriverTime:targetGasPedal`; `Reserved7`/`Reserved9` pinned from
the next dump), `task boats:world`: 6674/6674 (2026-11-12).

Submarine: data/scenarios/submarine.txt (a solo sub over ~23 m of flat sea: a start without fuel,
fuelled, started, a dive into the seabed, surfacing, reverse, the driver leaves); dumps add
`s=_throttle:_upDown:_rudder:_oxygen:curSubDepthY:timeSinceLastUsed`; depth and `Reserved7` pinned
from the next dump, its collision damage (health drops) replayed as `rsf.collide sb sb`. `task
sub:world`: 3137/3137 (2026-11-12, with two torpedo launches, a failed press and the light
toggled twice). `task trains:world`: 1937/1937 (§ Trains).

Physics boundary (kept pinned): WheelCollider / `CarPhysics` drive forces, rigid bodies, buoyancy,
`ProcessCollision` impulses, `GetSpeed` (the pinned track's velocity on forward). Porting the
PhysX vehicle SDK is research/physx-stage14-vehicles.md (~6000 lines, S14a–g) — the engine-free
layer above feeds it unchanged when it lands.

## Siege engines (`siege.rs`, `catapult/`, `ram_attack.rs`, `siege_explosive.rs`)

- Catapult (`catapult/`): `SERVER_ReloadStart`/`CancelReload` and `ReloadProgress`
  (`reload.rs`), `SERVER_WantsFire` + `Fire` (`fire.rs`): `CanFire` (progress ≥ 0.4, not
  `Reserved4`), force = progress; the muzzle is truth `CatapultNodes.muzzle`; a blocked muzzle
  (`CheckSphere` 1 m, then the trace from 2 m up) fires from the hit − up and every projectile
  `ForceExplode`s. Boulder ammo: per `ItemModCatapultBoulder` setting `count` projectiles,
  `Euler(Range(±spread) ×2)`, launch offset 0.25, speed `30·Lerp(0.5,1,f)`, gravity ×
  `Lerp(2,1,f)·Range(1±g)`, then `UseItem`. Other ammo: `TryFireProjectile(CATAPULT_BOULDER)`.
  Both set `ServerProjectile.ignoreEntity` (`Explosive::ignore`, filtered in `flight::cast`)
  and `MarkHostileFor`; then the loaded ammo's fire effect (broadcast) and `CLIENT_Fire`.
  `UpdateLoadedAmmo` is a per-frame poll of the ammo storage (`Unused23` + immediate update; a
  used-up item leaves at DoRemoves); `AttemptMount` refuses while loaded; `CanPushNow` refuses
  within 2 s of a shot. Admin `catapult.reload <0-5>` / `catapult.fire`. A passenger's ragdoll
  launch is not modelled (logged). Repro `data/repro/catapult.txt`.
- `DeployableSiegeExplosive` (`siege_explosive.rs`): an unlit charge's `Hurt` deals nothing and
  lights it (`Reserved1`, `Invoke(ActuallyExplode, Range(min, max fuse))`), as does `Ignite`; a
  water splash puts it out (`io/splash_targets.rs`); a lit one re-rolls its fuse on load.
  `ActuallyExplode`: the `ExplosionEffect` explosive at `SiegeExplosiveNodes.ExplosionSpawnPoint`
  (creator kept, `Explode`), `ExplosionImpact` at `position + EffectOffset`, `Hurt(3, Heat)` on
  every unlit neighbour within `NeighbourExplodeRadius` that can see its spawn point, `Kill`.
  Repro `data/repro/siege-explosive.txt`.
- Battering ram: the engine is `rsf-vehicle` `ram.rs` (`Kind::Ram`: a FORWARD/BACKWARD press
  starts it, throttle/brake/steer, `MeetsEngineRequirements` = a driver, the fuel burn from
  `engine.idleFuelPerSec`/`maxFuelPerSec`); `CLIENT_BatteringRamUpdate` carries its inputs. The
  swing (`ram_attack.rs`): `CanAttack` (On, not Busy or Broken) gates `SERVER_WantsAttack`; 2 s
  later `ScanEntities` (`Vis.Entities` r 1 at truth `RamNodes.damagePoint`, `CanHeadReach` line
  of sight from 0.5 m behind it, else any foreign collider there; `CLIENT_AttackResult(hit,
  breaks)`), 0.5 s later `OnRamImpact` (`DamageEntities`: Explosion 100 + Blunt 50 from the
  driver, blocks above Stone spared; the head's `TakeDamage` and `UpdateDamageFlags`, `Broken`
  on both at ≤ 20; the impact effect, `hitEffect`). Ours' colliders have no PhysicMaterial names,
  so the impact is always `defaultRamImpactEffect`. `InSafeZone`, `SeismicSensor.Notify`, the
  recoil push and the vehicle impulse are not modelled. World check: `data/scenarios/ram.txt`,
  `task ram:world` (`rsf.dumpveh`'s `r=headFlags:headHealth`, capture out/vectors/ram2): 903/903
  (fix-vehicles24), two swings hitting a high wooden wall (head 200 → 180 → 160). The first
  scenario (out/vectors/ram, 367/903) spawned the ram at (−45, 100) inside a monument structure
  (a World-layer mesh 4.9–7.5 m up): PhysX threw vanilla's ram ~7 m onto open floor, where its
  dismount points were clear, while ours stayed put with every point in that mesh (capsule) or
  behind it (noclip) and killed pl1. Nothing in `ValidDismountPosition` differed; the scenario
  now spawns on open floor at vanilla's resting height. `dismount_pos::explain` names a capsule's
  blockers (`[layer:owner]`, a static's bounds) in its `rsf_server::dismount` debug line.
- Replays: catapult boulders live under `assets/content/vehicles/…/ammo/`; tools/replay's
  `vehicle_deaths` skips them (they were killed as vehicle deaths before their impact).

## Modular car modules' colliders (`entity/child_colliders.rs`, `vehicle/conditionals/`)

A module's colliders are compound shapes of its car's Rigidbody: ours places them at the module's
world pose and moves them with the car. `RefreshConditionals` (module add, `SetUpModule`,
`OnHealthChanged`) switches parts off (bumpers, wheel covers, panels); parts match truth
`vehiclemodules.json` (tools/truth VehicleModuleDump, `RSF_VEHICLEMODULES_JSON` overrides) by
module-space centre. Without that file modules have no colliders. Dumps since 2026-11-25 hold every
`module_entities` prefab (a module no car preset spawns, 2module_fuel_tank, from a lone spawn); older
ones miss the fuel tank, whose conditionals then never refresh. Checks:
`conditionals_match_vanilla`, `conditional_colliders_match_parts`. Their layer-15 `Main_WorldCOL`
boxes reach spawn bounds checks (`populate::validate::bounds_check`, whose box is half the bounds:
probed with tools/tap `rsf.overlapbox` / `rsf.dumpcolliders`). npc:world tiles 414/53/0.

## Vehicle vendor (`npc/talking/`, `vehicle/spawner/`, `entity/broadcast.rs`)

Ported in fix-vehicles47 (boat_shopkeeper on 1000/12345; no airwolf on our map). Data: truth
`conversations.json` (tools/truth ConversationDump; SerializeReference arrays tagged `$type`, Guid read
from `<Guid>k__BackingField`) and `vehiclespawners.json`; without them `provider::conversation_for` is None.
Checks: vehicles-vendor/-vendor2 vectors (tap `rsf.talk`), `task vendor:world`.

- RPCs (MaxDistance 3): `Server_BeginTalking` 2112414875 and `Server_EndTalking` 1597539152 (1/s),
  `Server_ResponsePressed` 2713250658 (5/s; body Int32 node, Int32 response, UInt32, UInt32, EntityID).
  `Server_RewardChoiceSelected` and the mission branches (NPCTalking.cs:331–359, :384, :442–490) are
  missions only, not ported.
- BeginTalking: CanTalkTo → CleanupConversingPlayers → conversation (vendor: conversations[0]) →
  `SetActiveTalkingToNpc` → `UpdateFlags` (Reserved1 = IsPadOccupied) → first speech node + per-response
  PassesConditions → `Client_StartConversation`. ResponsePressed: conditions re-run `UpdateFlags` first;
  pass → `OnConversationAction` + resultingSpeechNode, else the failed node; node −1 → `Client_EndConversation`,
  else `Client_ForceSpeechNode`.
- `OnConversationAction`: other talkers get ActionEventOtherPlayerInvoked; scrap is summed over stacks,
  too poor → ActionEventPlayerTooPoor (two ForceSpeechNodes) and stop, else `UseItem` each stack in order
  (not Take); then `BroadcastEntityMessage` (Vis mask 1218652417) to the spawner.
- `VehicleSpawner.SpawnVehicle`: CleanupArea (layer 32768 IVehicleSpawnUser, a Boats spawner keeps helis;
  ServerGib) → NudgePlayersInRadius (`ForcePositionTo`; not NPC/mounted/disconnected) → spawn at
  spawnOffset → SetupOwner(safeRadius) → starting fuel (floor(capacity × 0.2); rowboat 50, PlayerHelicopter
  100, submarine 50, balloon 75) → flares.
- Linking: vendor ServerInit takes the nearest spawner within 40 m that spawns one of its messages;
  spawner ServerInit finds its RepairableVehiclePad and links vendors unless loading. IsPadOccupied = an
  occupant not IsDespawnEligable (spawnTime + 300 s). Conditions used: HasHealth(1), HasScrap(2),
  ProviderBusy(3), ConVar(7, `vendor_*_enabled`), VehiclePadRepaired(26); `inverse` applies after the switch.
- Not ported: HorseSpawner, RepairableVehiclePad, NPCShopKeeper greeting, missions.

## Not ported (and why)

- Restored modular cars' boot settle, world checks only: npcw1's bare chassis 2568 tips from the
  save's 45.9° to 60.9° pitch and stops at frame 470 (`NetworkPositionTick @x,y,z` in
  det-invokes): CarPhysics + WheelCollider rigid-body motion that ours cannot seed (vehicles are
  not PhysX bodies even under `+rsf.physx 1`: PHYSX.md § Not done). `task npc:world` pins it
  (`tests/npc_world.rs` `rest_pins`): det-end.sav's pose (position + rotation, `rsf.pose
  <file>~ x y z rx ry rz`) at the last frame the car moved. A pin, not a port.
- Deep-sea RHIBs (`rhib.deepsea`): their `rhibaidriver` child is a `BoatAI`, ported in
  `spawn_group/boat_ai/` (OnTick on `BoatWorkQueue` the frame after the invoke, the states,
  context steering, avoidance feelers, think/pursuit, group coordination, RemoveAI). Its steering
  and gas reach the engine, but the hull is a rigid body with buoyancy, so ours never moves (the
  stuck timer reverses ours where vanilla drives on). `task npc:world` pins vanilla's hull
  poses instead (`tests/npc_world.rs` `boat_pins`: each frame's `AIDriverUpdateLoop … @x,y,z`
  from npcw1's det-invokes as `rsf.pose rhib.deepsea.prefab~ …`, the nearest hull; yaw = heading
  over ±8 frames; `RSF_NPC_BOAT_PINS=0` runs without): a pin of physics ours cannot seed (ocean
  simulation, buoyancy, PhysX), not a port. Hull setup order: vanilla runs the three
  `SetupInternal`s (`Invoke` of a `SetupAI` closure, InvokeLog `<>c__DisplayClass159_0.<SetupAI>b__0`)
  in hull order 1, 3, 2: its `curList` swap-removes. Ours' list is not vanilla's, so the census
  `InvokeOrder` orders them (`census::ported_name` maps the closure to `BoatAI.SetupInternal`,
  keyed by the BoatAI's net id). That needs vanilla's net ids: `npc_world` continues ours' ids
  after the det run's start uid (`start::pin_start_uid`) and runs the start list as
  `start::install` does (`install_start_invokes`: the loaded NPC vending machines' install was
  running twice, an extra fishing rod + paddle), and an NPC loadout's `playerOnlyEntity` item
  (MedicalTool) creates its held entity (`held_parent::on_given_to_player`). npc:world on master
  dbdd5ca0: `pos_1m` 259 → 325/387, state 344 → 345, target 377 → 377. Their (and their children's) pose, network
  group and steering flags are allow-listed by root in `data/statediff-allow.toml`; the DeepSea
  event's own spawns (`smallboatpassenger <missing>` in a window that opens it) are not. Not
  ported: `NightCheck`, the sync vars (`GroupId`, `BoatID`, `LoadMode`), `BoatAttacked` /
  `BoatDied` / `OnDismountAll`, the scientists' think mode and mounted-weapon targets,
  `DeepSeaManager.RegisterRHIBs`, `HasCloseConnections`' group subscribers.

- No data in batch-2/3 (no `EngineStartFailed`, `CLIENT_Fire` or `CLIENT_Attack` in vanilla's
  captures; every vehicle that died outside the helicopters was an admin `entid kill`): collision damage
  (`DoCollisionDamage`), deaths of non-helicopter vehicles. Siege engines: § Siege engines.
  The ram door's fall (0.55 s to `openBounceEffect`, from one recording) and its local
  effect position are constants, not physics; `CloseDoor` never clears `Reserved14`.
- Vine swings (`vehicle/vine.rs`): only vines without launch points are ported — `spawn`ed
  ones (never `Initialise`d; every vine the bigmap bots touch: `vineMountable` origin/destinations
  empty) and saved ones naming no tree we have. `SV_Descend` (IsVisible 3, unmounted vine) faces
  the vine along the flat body forward, starts its position tick, mounts without checks (the
  `mounts` pin's position) and sets `On` + `Reserved2`; `SV_Swing` finds no destination (a short
  read kicks). While `On` (`OnFlagsChanged`, also from the save) `ProcessMovement` runs every
  frame: `Reserved3` off, `DismountAllPlayers` — `On` never clears, so a rider is put off the
  frame after any mount (vanilla's probes: `DismountPlayer` 3–4 ms after each `MountPlayer`).
  Not ported, for want of the trees' `VineLaunchPoint` transforms/ranges/arrival points in the
  truth dump: swings and descents along real launch points (`GetSwingPointAtTime`, the
  construction capsule sweep, `OnArrived`, chaining, `AttackedByPlayer`, launch-site removal,
  `VineSwingingTree.RefreshVineState` spawning) — such vines are left as plain seats.
- Restrained players' seat moves (`RPC_ReqForceMountNearest` / `RPC_ReqForceSwapSeat`); seat swaps
  themselves (`vehicle.swapseats` / `swaptoseat`) are ported (`vehicle/seats/swap.rs`; car code
  locks: `vehicle/modular_car/lock.rs`, a loaded car's `lockCode`/whitelist, also in
  `MountEligable` and module looting; `TryAddALock` not ported), but for horse leading/hitching/equipment (§ Horses), `IsSafe` (vendor safe areas), server gibs, `CL_MountingBlocked`, rivers and lakes in the
  DPV depth.
- A scrap heli's loot `IsVisible` refusals: vanilla refuses every one in batch-3, ours pass. The
  bots stand inside the cabin hull (heli 7504, local x within its ±1.26 m side walls, eyes 1.4 m
  up), where vanilla's eye line or rays meet a hull collider ours' do not (a ray starting inside
  one of ours misses it). Unresolved.
- A fresh helicopter's spawn fall: no client sees it before it lands (hunt-10 s27: first sighting
  1.5 s after the spawn), so `track::Pending` holds it at its first recorded pose with the kill
  triggers armed; vanilla's two kills there happened mid-fall, tilted (the box misses the player by
  ~2 cm at both recorded poses). Live (unpinned) helicopters have no rigid body, so never arm them.
- MLRS colliders: the bake takes the `DoorL` / `DoorR` (+ `…Slope`) boxes at the prefab's open
  pose, 1–2 m out from the cab (local x +2.48 and −3.58); vanilla's are shut, so bots walk past
  where ours collide. Fix belongs in the physics bake (animated door poses).
