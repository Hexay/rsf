# Vehicles: replay boundary, spawn and decay

Index: VEHICLES.md.

## Boundary

### Ported (deterministic)

- `UpdateClients` RPCs and their `InvokeRandomized` cadence (`update.rs`): `CLIENT_BatteringRamUpdate`
  always (0.1 ± 0.01 s); `BikeUpdate`/`SP`/`SC`, `SnowmobileUpdate` (0.15 ± 0.02), `SubmarineUpdate`,
  `ModularCarUpdate`, the DPV's `CL_UpdateCosmetics` with a driver; `PlayerHelicopter.UpdateNetwork`
  (0.2 ± 0.05: a network update while driven); `CLIENT_HorseUpdate` (0.333 ± 0.1) while a horse is
  ridden (`IsLeading` not ported; a spawned horse's payload is the model's, VEHICLES-FAMILIES.md
  § Horses; a saved one's: stamina as restored, walk gait, no input). A replay runs them when
  vanilla sent them (`vehicle_tracks` `updates`, `track::UpdatePins`): the jitter is vanilla's
  global `Random`.
- `RPC_WantsMount` / `RPC_WantsDismount` (`mount.rs`, `dismount.rs`): IsVisible(3), CanInteract, seat
  taken, dead/wounded; the DPV's `WaterIsDeepEnough` (`dpv.rs`: ocean depth over the terrain ≥ 0.75 m,
  0 where `GetWaterInfo` is invalid — above the surface or > 1 m under the terrain — else
  `CL_TooShallowToMount`); a snowmobile's driver seat first while it has no driver, behind
  `CanPlayerSeeMountPoint` (`snowmobile.rs`); the free seat whose mount anchor is nearest the eyes
  + 1 m (a pinned mount's seat type first); `MountPlayer` / `DismountPlayer` (position, immediate
  update, `ForcePositionTo` + `ForceResetRotation`, seat `Busy`, vehicle
  `InUse`/`Reserved11`/`Reserved17`); a destroyed seat (`DoServerDestroy` → `DismountAllPlayers`,
  `entity::kill`) or a disconnect off a seat without `allowSleeperMounting` (`StartSleeping` →
  `EnsureDismounted`) puts its rider off the same way; riders follow their seat's root every frame;
  mounted ticks are dropped by AntiHack.
- Loot RPCs (`loot.rs`): `RPC_OpenFuel` (bikes, snowmobile driver, cars, ram, submarines, DPV, crane,
  rowboat driver, balloon; a helicopter's driver or nobody, IsVisible 6), `RPC_OpenStorage` (attack
  heli rockets, IsVisible 3; flares of the scrap/mini heli, off and unmounted), a submarine's by `sub_loot.rs`,
  `RPC_OpenItemStorage` / `RPC_OpenTorpedoStorage` (MaxDistance 3; torpedoes mounted),
  `SERVER_OpenAmmo` (catapult, not `Reserved11`) → the child storage of the type's `*StoragePrefab`
  → `StorageContainer.PlayerOpenLoot` (`loot::panel::player_open_loot`; fuel within 3 m of the
  storage).
- `TriggerHurtNotChild`: § TriggerHurtNotChild below.
- `RPC_WantsPush` (`push.rs`, MaxDistance 5): not mounted, not pushed within 1 s, the class's
  `CanPushNow` (`push_rules.rs`: all 16 overrides), a truth `rigidBody` → 3 calories and
  `SendChanges` (the push's forces are the pinned poses). Siege weapons (`siege.rs`):
  `SERVER_StartPulling` (MaxDistance 3, `CanPullNow`: 3 calories, `Reserved12`) /
  `SERVER_StopPulling`, `DoPullAction`'s stop (the puller a metre off its pull point, dead or
  asleep → `CLIENT_StopPulling`); the catapult's `SERVER_ReloadStart` / `SERVER_CancelReload`
  (MaxDistance + IsVisible 3; `Reserved4`, `ReloadProgress` every 0.1 s by `0.1/reloadTime`,
  stopped past 5 m 2D, `catapult.reloadProgress` in its save); the ram's `RPC_OpenDoor` /
  `RPC_CloseDoor` (`Unused23`, `Reserved14`, the door effects) and the driver's
  `SERVER_WantsAttack` (`CLIENT_Attack`, `Busy` for `timeBetweenFire`, the swing, the catapult's
  fire, siege explosives: VEHICLES-SIEGE.md § Siege engines).

### Pinned from the recording (`rsf.pins`, tools/replay `vehicles.rs`, `vehicle_tracks.rs`, `vehicle_deaths.rs`)

- `vehicle_tracks`: every root rigid body's poses as vanilla's physics moved it (`track.rs`) —
  vehicles, hackable crates and any other root entity no other pin or system moves (players, AI, the cargo ship,
  dropped items, thrown/fired things, fireballs, corpses excluded); saved and pinned-world ones by
  uid, fresh ones by prefab + spawn ≤ 1 m / ±1 s; snapshot steps carry the group; one send's later
  deliveries to other viewers are not steps (tools/replay `send_rounds`), and a step within 0.05 s
  of ours' own send of that body, or to a player whose queue still holds ours' update of it, is its delivery
  (`track_sends`). A body moved within 0.25 s is
  *moving*: its colliders go to AntiHack's cast checks (`ShouldUseCastNoClipChecks`' velocity rule,
  `entity::cast_noclip`), and its velocity feeds `GetSpeed`. Its `PhysicsEffects` `PhysImpact`
  signals (a boat bumping the shore, a heli landing) are sent at vanilla's times (`impacts` →
  `item_physics::effects::PinnedImpacts`): no collision of ours stands for them.
- `unseen_moves` (`unseen_moves.rs` on both sides): a saved root body whose first sighting has another
  position than the save moved while nobody watched; it stands there from the start.
- Temp ragdolls (`ragdoll.rs`, tools/replay `ragdoll_tracks.rs`): `BasePlayer.Ragdoll` (from
  `RidableHorse.AdminKill`'s `RagdollAllRiders`) spawns `player_temp_ragdoll` at its track's recorded
  spawn pose (`spawn_rot`; vanilla's root-bone offset), mounts the player, `Ragdolling`. Its
  server-side `Ragdoll` sim is not ported: the track's `joints` are vanilla's packed joint states
  (each `RPCSyncJoints` resent at its time, a snapshot's the `ragdoll` its saves carry), `ends` its
  `EntityDestroy` (`StopRagdolling`); unpinned, the 10 s invoke stops it.
- `mounts`: per userid, each `basePlayer.mounted` change vanilla made (time, position, seat prefab,
  `dies`: the player dead within 0.25 s — a destroyed seat's invalid dismount point, which ours
  answers with `ForcePositionTo` in place + `Hurt(1000, Suicide)`): the `HasValidDismountPosition`
  / seat-clip / anchor-distance checks are physics. A request (or a seat's destruction) takes a
  matching change within −0.2/+1 s; unpinned, the anchor is the prefab's `mountAnchor`; dismount
  points are ours (VEHICLES.md § Dismount points), and a pinned dismount keeps ours where it is
  vanilla's point. The pin is seat-agnostic (the player's own snapshots): `not mounted in the
  recording [user N]` is vanilla refusing.
- `vehicle_collisions`: unattached effects under `assets/content/vehicles/` named `collision`,
  `debris_effect`, `wheel-impact`, played where vanilla did while a vehicle of ours is within 12 m.
- `vehicle_pushes`: `SetInheritedVelocity` (`TriggerPlayerForce` push-out triggers) per userid,
  sent while the player is within 12 m of a vehicle. Live, `push_trigger.rs` is the trigger itself (hosts, fields,
  volumes: `push_trigger_volume.rs`); it sends nothing in a replay. `replay --server "+rsf.pushshadow 1"` logs its
  pushes beside the recorded ones (`server.log`, grep `push_shadow`; add `+rsf.framegrid 1` to compare counts).
- `vehicle_deaths` (`death.rs`): each helicopter `EntityDestroy` (Gib) in the frame of an explosion
  at it — vanilla's collisions dealt the damage. At that time `BaseHelicopter.OnDied`: the explosion
  to everyone, 12 fireballs (each the recorded `fireballs` pin nearest the centre, else rolled),
  `Kill(Gib)`.

### TriggerHurtNotChild

`hurt.rs`; one OnTick and `GetSpeed`: `hurt_tick.rs`; trigger set, boxes, overlap: `hurt_volume.rs`.

- Occupants, per box: players and, unless `ignoreNPC`, NPCs (`IsNpc`: animals, NPC players, horses;
  × `npcMultiplier`) whose colliders are on its `interestLayers` and overlap it (other entity types
  not ported), taken on vanilla's 16 Hz physics grid (`body_pins::next_fixed_step`) in the step
  itself (deaths4-sleeperwound-s23: a wolf entering the ram's `PlayerRepelTrigger` first sets the
  `OnTick` phase; vanilla's enter at fixed step 734.0), and at once on a teleport
  (`hurt::force_update`, `ForceUpdateTriggers`).
- Probed enters (`hurt_pins`, pins `hurt_enters`; measured: `data/repro/heli-kill.txt` +
  `data/probes-heli.toml`): a heli's kill triggers follow vanilla's probed enters whenever the
  window probed them (a riderless grounded heli never sleeps, its wheels jitter the sign, unseen
  between poses and misread on them), else its pinned `linearVelocity.y < 0` (off between poses).
  An NPC's probed enters into an empty trigger (`OnEntityEnter` + an `IsInterested` ≤ 10 ms later;
  window-spawned NPCs left out: other ids) are a pin, pins `hurt_npc_enters`: one ours holds
  re-enters (fresh `DamageDelay`), since its brain is not ported (clans-results-s33: boar 29124
  pushed out by `TriggerPlayerForce` walks back every ~0.31 s; its track has a 19 s gap with no
  viewer, nothing to seed a pose from, so ours held it inside).
- An `OnEmpty` (last occupant out) cancels `OnTick` before the step's enters, so a same-step swap
  restarts the ticks (drops-backpack-s21).
- `OnTick` every `1/DamageTickRate` while occupied (rescheduled as `InvokeHandler.DoTick`),
  occupants in `entityContents` HashSet order (`hurt_contents.rs`: enter order, freed slots reused;
  same-step enters by net id — PhysX's pair order is not ported): mounted on the source (or any
  vehicle, `ignoreAllVehicleMounted`) skipped, a player parented on the source
  (`HasEntityInParents`, `TriggerParent`) skipped, `activationDelay` since the box went active
  (trains, Bradley), `DamageDelay`, `RequireUpAxis`; damage `DamagePerSecond/rate`, × |`GetSpeed`|
  when the prefab sets a GroundVehicle or RidableHorse `SourceEntity` (a standing horse hurts for 0;
  the siege weapons set none: full damage, the weapon as initiator, riders hurt too); `OnAttacked`
  with Flesh (a player or `BaseNpc`; none on a Gen2 animal) at the occupant's +1 m, then
  `ImpactEffect`.
- A trigger switched off in the prefab (truth `$inactiveSelf`: the siege tower's front/rear, the
  horse's front) never runs (probed, repro-gf7 r1: the tower's never `OnEnable`).
- Front/rear triggers of bikes, snowmobiles, cars and trains only beyond ±1 m/s (`GetSpeed` =
  `linearVelocity` at the step's start; ours reads the pinned pose step, which a spawn pop's
  depenetration inflates: car-calf repro r1 measured -0.41 vs +0.92 m/s, so in a window that probed
  `OnEntityEnter` they take a new NPC only in a step where vanilla entered one into some trigger,
  pins `hurt_npc_enter_times`, msgs-holster-s36; a new player only where vanilla's `IsInterested`
  took that player within the step or its probe was capped, pins `hurt_enters` + `hurt_capped`,
  itemact-throw-s31: car 38330 pushed out of deployables at Unity's default 10 m/s
  `maxDepenetrationVelocity`, 0.63 m per step, while vanilla never ticked player 37171). Their other
  triggers, a car's `PlayerRepelTrigger` under its chassis, always on; a train's off.
- The crane's `OnTriggers` only with the engine on.
- A helicopter's kill triggers (`BaseHelicopter.VehicleFixedUpdate`: `SetActive(velocity.y < 0)`,
  no engine or rotor condition) while its pinned track descends, by the last recorded move (the
  velocity carried into the pose the step's overlap takes; a fresh heli's first pose turns them on:
  siege-wire-s4) (or the probed enters, above), and during a fresh heli's unrecorded fall
  (`track::Pending`: any fresh body first seen after ours' spawn, however soon; `entity.spawn`
  replies mark a body fresh).
- Siege-weapon trigger impacts (`fleshbloodimpact(other)`) left: occupancy where bots stand at a
  box's edge — vanilla's push-outs (`TriggerPlayerForce`) and rigid-body contacts move them, ours do
  not.

### Other replay facts

- `BroadcastSignalFromClient` takes `FromMounted` (`vehicle::seats::from_mounted`): a vehicle with
  child seats has no rider of its own, so vanilla refuses it from a seat (only the Ballista's
  `GetMounted` is its driver).
- NoClip against settled hackable crates is left to AntiHack: their poses are pinned, the noclips
  happen while the crate rests where vanilla's did (vanilla does not flag those).

## Spawn-time items and resting values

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
Not modelled: a dead car's decay (no `IsOutside` call).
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
