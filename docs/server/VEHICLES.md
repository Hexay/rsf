# Vehicles and siege weapons (`crates/rsf-server/src/vehicle/`)

`BaseVehicle` / `BaseMountable` without rigidbody physics. Saved vehicles (and their seats,
storages, modules) are restored from the `.sav` (`vehicle::restorable`: every `BaseVehicle` but
`RidableHorse`, whose AI is not run); `baseVehicle` (mount point list) is disk-only
(`saved::network_form` drops it, `persist::disk::DiskOnly` keeps it). Prefab data: entities.json
(`truth::vehicle`: mount points, `*StoragePrefab`, a helicopter's explosion and fireball) and
components.json (`truth::vehicle_parts`, from tools/truth `VehicleDump`: each mountable's
`mountAnchor` / `dismountPositions` and every `TriggerHurtNotChild` box, in prefab space).

## Boundary

| Ported (deterministic) | Pinned from the recording (`rsf.pins`, tools/replay `vehicles.rs`, `vehicle_tracks.rs`, `vehicle_deaths.rs`) |
|---|---|
| `UpdateClients` RPCs and their `InvokeRandomized` cadence (`update.rs`): `CLIENT_BatteringRamUpdate` always (0.1 ± 0.01 s); `BikeUpdate`/`SP`/`SC`, `SnowmobileUpdate` (0.15 ± 0.02), `SubmarineUpdate`, `ModularCarUpdate`, the DPV's `CL_UpdateCosmetics` with a driver | `vehicle_tracks`: every root rigid body's poses as vanilla's physics moved it (`track.rs`) — vehicles, hackable crates and any other root entity no other pin or system moves (players, AI, dropped items, thrown/fired things, fireballs, corpses excluded); saved and pinned-world ones by uid, fresh ones by prefab + spawn ≤ 1 m / ±1 s; snapshot steps carry the group. A body moved within 0.25 s is *moving*: its colliders go to AntiHack's cast checks (`ShouldUseCastNoClipChecks`' velocity rule, `entity::cast_noclip`), and its velocity feeds `GetSpeed` |
| `RPC_WantsMount` / `RPC_WantsDismount` (`mount.rs`, `dismount.rs`): IsVisible(3), CanInteract, seat taken, dead/wounded; the free seat whose mount anchor is nearest the eyes + 1 m; `MountPlayer` / `DismountPlayer` (position, immediate update, `ForcePositionTo` + `ForceResetRotation`, seat `Busy`, vehicle `InUse`/`Reserved11`/`Reserved17`); a destroyed seat (`DoServerDestroy` → `DismountAllPlayers`, `entity::kill`) puts its rider off the same way; riders follow their seat's root every frame; mounted ticks are dropped by AntiHack | `mounts`: per userid, each `basePlayer.mounted` change vanilla made (time, position): the `HasValidDismountPosition` / seat-clip / anchor-distance checks are physics. A request (or a seat's destruction) takes a matching change within −0.2/+1 s; unpinned, the anchor is the prefab's `mountAnchor` and the dismount point the vehicle's (else the seat's) first `dismountPositions` entry, without the validity checks |
| Loot RPCs (`loot.rs`): `RPC_OpenFuel` (bikes, snowmobile driver, cars, ram, submarines, DPV, crane, rowboat driver, balloon; a helicopter's driver or nobody, IsVisible 6), `RPC_OpenStorage` (attack heli rockets, IsVisible 3; flares of the scrap/mini heli, off and unmounted), `RPC_OpenItemStorage` / `RPC_OpenTorpedoStorage` (MaxDistance 3; torpedoes mounted), `SERVER_OpenAmmo` (catapult, not `Reserved11`) → the child storage of the type's `*StoragePrefab` → `StorageContainer.PlayerOpenLoot` (`loot::panel::player_open_loot`; fuel within 3 m of the storage) | `vehicle_collisions`: unattached effects under `assets/content/vehicles/` named `collision`, `debris_effect`, `wheel-impact`, played where vanilla did while a vehicle of ours is within 12 m |
| `TriggerHurtNotChild` (`hurt.rs`): per box, occupants = players whose server colliders overlap it; `OnTick` every `1/DamageTickRate` while occupied: mounted on the source (or any vehicle, `ignoreAllVehicleMounted`) skipped, `DamageDelay`, `RequireUpAxis`; damage `DamagePerSecond/rate` × \|`GetSpeed`\| (GroundVehicle); `OnAttacked` with Flesh at the player's +1 m, then `ImpactEffect`. Front/rear triggers of bikes, snowmobiles, cars and trains only beyond ±1 m/s; a helicopter's kill triggers only while it falls (< −1 m/s: pinned-pose jitter) | `vehicle_pushes`: `SetInheritedVelocity` (`TriggerPlayerForce` push-out triggers) per userid, sent while the player is within 12 m of a vehicle |
| `RPC_WantsPush` (`push.rs`, MaxDistance 5): not mounted, not pushed within 1 s, engine off, a siege weapon not being pulled → 3 calories and `SendChanges` (the push's forces are the pinned poses) | `vehicle_deaths` (`death.rs`): each helicopter `EntityDestroy` (Gib) in the frame of an explosion at it — vanilla's collisions dealt the damage. At that time `BaseHelicopter.OnDied`: the explosion to everyone, 12 fireballs (each the recorded `fireballs` pin nearest the centre, else rolled), `Kill(Gib)` |

Driving inputs, wheel speeds and joint angles in the update RPCs are vanilla's resting values (the
ram's closed door 90°). The invoke jitter draws a per-vehicle `UnityRandom` (seeded by net id), not
the shared `SimRng`, so other unpinned draws are not shifted. The animal bite pins skip a hit
whose Flesh impact sits at the player's local (0, 1, 0) in the same frame: that is a hurt
trigger's (docs/server/ANIMALS.md).

## Replay status (2026-10-30, on master 982ebf9)

botfarm differ/actions: batch-3 6613 → 6431 of 14152, batch-2 11979 → 10929 of 26911,
batch-1 540 → 541 of 2848 (noise). The siege-weapon trigger impacts went from 789 missing
`fleshbloodimpact(other)` to ~240 missing and ~240 extra: vanilla's occupants enter and leave a
box at physics moments ours places 0.5–1 s apart (bots pushed out of a fresh catapult).
NoClip against settled hackable crates is left to AntiHack: their poses are now pinned, the
noclips happen while the crate rests where vanilla's did (vanilla does not flag those).

## Not ported

Engines, fuel burn, collision damage (`DoCollisionDamage`, `maxDamageThisTick`), `PlayerServerInput`
driving, seat swaps, `RPC_ReqForceMountNearest`, siege weapons' fire/reload/pull (`Catapult`,
`BatteringRam.SERVER_WantsAttack`, `BaseSiegeWeapon`), the DPV depth check
(`CL_TooShallowToMount`), `PlayerHelicopter.UpdateNetwork`, horses, `IsSafe` (vendor safe areas),
a scrap heli's loot `IsVisible` refusals (vanilla refuses every one in batch-3 where ours' rays
pass: unexplained), deaths of non-helicopter vehicles, server gibs. Fresh vehicles' seats and
storages come from the child-entity spawning (docs/server/CHILDREN.md).
