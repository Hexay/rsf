# Vehicles and siege weapons (`crates/rsf-server/src/vehicle/`)

`BaseVehicle` / `BaseMountable` without rigidbody physics. Saved vehicles (and their seats,
storages, modules) are restored from the `.sav` (`vehicle::restorable`: every `BaseVehicle` but
`RidableHorse`, whose AI is not run); `baseVehicle` (mount point list) is disk-only
(`saved::network_form` drops it, `persist::disk::DiskOnly` keeps it).

## Boundary

| Ported (deterministic) | Pinned from the recording (`rsf.pins`, tools/replay `vehicles.rs`, `vehicle_tracks.rs`) |
|---|---|
| `UpdateClients` RPCs and their `InvokeRandomized` cadence (`update.rs`): `CLIENT_BatteringRamUpdate` always (0.1 ± 0.01 s); `BikeUpdate`/`SP`/`SC`, `SnowmobileUpdate` (0.15 ± 0.02), `SubmarineUpdate`, `ModularCarUpdate`, the DPV's `CL_UpdateCosmetics` with a driver | `vehicle_tracks`: each vehicle's poses as vanilla's rigidbody moved it (`track.rs`: saved by uid, fresh by prefab + spawn ≤ 1 m / ±1 s); snapshot steps carry the group |
| `RPC_WantsMount` / `RPC_WantsDismount` (`mount.rs`): IsVisible(3), CanInteract, seat taken, dead/wounded; the vehicle picks the free seat nearest the eyes + 1 m (seat position for the mount anchor); `MountPlayer` / `DismountPlayer` (position, immediate update, `ForcePositionTo` + `ForceResetRotation`, seat `Busy`, vehicle `InUse`/`Reserved11`/`Reserved17`); `basePlayer.mounted`, model-state `Mounted`, `baseMountable.mounted`; riders follow their seat's root every frame; mounted ticks are dropped by AntiHack | `mounts`: per userid, each `basePlayer.mounted` change vanilla made (time, position): mount anchors, dismount points and the `HasValidDismountPosition` / seat-clip / anchor-distance checks are prefab transforms and physics the truth dump lacks. A request is accepted iff a matching change lies within −0.2/+1 s; unpinned (live), the seat is the anchor and the dismount point 1.5 m to its side (TODO: dump `mountAnchor` / `dismountPositions` in tools/truth) |
| Fuel fraction from the fuel storage child's slot 0 | `vehicle_collisions`: unattached effects under `assets/content/vehicles/` named `collision`, `debris_effect`, `wheel-impact` (`TryShowCollisionFX`, crash debris, wheel impacts), played where vanilla did while a vehicle of ours is within 12 m |
| | `vehicle_pushes`: `SetInheritedVelocity` (`TriggerPlayerForce` push-out triggers) per userid, sent while the player is within 12 m of a vehicle |

Driving inputs, wheel speeds and joint angles in the update RPCs are vanilla's resting values (the
ram's closed door 90°). The invoke jitter draws a per-vehicle `UnityRandom` (seeded by net id), not
the shared `SimRng`, so other unpinned draws are not shifted.

## Not ported

Engines, fuel burn, collision damage (`DoCollisionDamage`, `maxDamageThisTick`), `PlayerServerInput`
driving, seat swaps, `RPC_ReqForceMountNearest`, `RPC_WantsPush`, vehicle loot RPCs
(`RPC_OpenFuel`, `RPC_OpenStorage`, `RPC_OpenItemStorage`, `RPC_OpenTorpedoStorage`,
`SERVER_OpenAmmo`), siege weapons' fire/reload/pull (`Catapult`, `BatteringRam.SERVER_WantsAttack`,
`BaseSiegeWeapon`), the DPV depth check (`CL_TooShallowToMount`), `PlayerHelicopter.UpdateNetwork`,
horses. Fresh vehicles' seats and storages come from the child-entity spawning (children work).
