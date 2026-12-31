# Player parenting (`crates/rsf-server/src/parent/`)

Vanilla parents a player to a moving entity through a `TriggerParent` on its prefab (hot air
balloon, boats, trains, elevators, modular car modules, tugboat): the player's transform becomes
a child, the client ticks in the parent's space and names it (`PlayerTick.parentID`), and leaving
pauses three movement checks. Riders on seats are not this (they stay `vehicle::Mounted`, never
parented, as before).

## Data

`components.json` (tools/truth `ParentDump.cs`): every `TriggerParent` / `TriggerParentEnclosed`
/ `TriggerParentDelayedExit` / `TriggerParentElevator` of an entity prefab with its fields,
`$interestLayers`, `$associatedMountable` and colliders in prefab space →
`truth::parent_triggers::ParentTrigger` → `PrefabInfo.components.parent_triggers`. An older dump
has none: nothing is ever parented.

A mesh trigger (`excavator_yaw`, cargo ship, tugboat, ghost ships) is tested as its convex hull, never as its
bounds: the dump's `meshCenter`/`meshSize` find the part in the collider library's `.trig` sidecar
(`ColliderLibrary::mesh_trigger`, `parent::checks::shape`); its posed bounds only cull. A dump without these two
keys (before 2026-12-21) has an empty box there and parents nobody.
Gotcha: a dump's `Rigidbody.solverIterations` can be 6 instead of 3 on every prefab: vanilla loads prefabs while
`Bootstrap` sets `defaultSolverIterations`. Boot again until only the wanted keys differ from the installed file.

## Mechanics

| Vanilla | Ours |
|---|---|
| `TriggerBase` enter/leave in the physics step | `parent::trigger::step`: the step's overlap of the trigger box with player server colliders (`hurt::physics_step_due`), before the frame's messages and before the hosts move |
| `TriggerParent.ShouldParent` / `RunOnTick` / `Parent` / `Unparent` / `FindSuitableParent` | `trigger.rs`; occupancy on `Player::parent_triggers`, corpses' and dropped containers' in the `Contacts` component (`parent/contacts.rs`) |
| `InitialShouldParentChecks`' movement masks: a content is re-checked only when it or the trigger moved | `parent::moved` (a sleeper that wakes in place stays unparented) |
| `TriggerParentEnclosed.IsInside` (TriggerPoint / PivotPoint, `Padding`) | `is_inside` |
| `TriggerParentDelayedExit` (1 s, `PlayerCanReparent`) | `on_exit` / `run_on_tick` |
| `TrainCar.AnyPlayersOnTrainCar`: a player in `platformParentTrigger.entityContents`, parented or not | `parent::contents::platform_has_player` (the field's path from fieldposes.json; sleepers and the dead are out) |
| `TriggerParentExclusion` (`FindTrigger`, `IgnoreIfOnLadder`) | `Kind::Exclusion` in the same contents; `checks::excluded` (inverted in the batched re-check, as vanilla's jobs) |
| `BaseEntity.SetParent(…, worldPositionStays, sendImmediate)` + `BasePlayer.OnParentChanging` (`TransformState`) | `parent::set_parent`: tick path re-expressed, `UpdateNetworkGroup`, immediate snapshot |
| `transform.localPosition`; the child follows its parent | `Player::parent.local`; `Transform` stays world, `parent::follow` every frame |
| `UpdatePositionFromTick`: `tick.parentID != parentEntity.uid` → drop; `tick_max_distance_parented` | `entity::antihack::receive_tick` |
| AntiHack checks through the parent's `localToWorldMatrix` | `parent::antihack`: checks on a world copy of the local path, verdict back in local space |
| `ForcePositionToParentOffset(localPos, parent uid)` | `entity::antihack::force` |
| Snapshot `pos` = local + `ParentInfo`; `EntityPosition` local + parent id | `entity::save`, `entity::network`; on disk (none under an unsaved parent) and back: `parent::disk` |
| `EndSleeping` → `SetParent(null)`, `RemoveFromTriggers`, `ForceUpdateTriggers` | `parent::disk::on_end_sleeping` |
| `Unparent`: `UpdateUnparentTime`, flyhack/speedhack/tick-distance paused 5 s | `parent::unparent` |
| A killed host's contents leave, unparented ones too (its `Entity` is null) | `parent::host_gone` |
| `Teleport` → `MovePosition` (local reset) → `ForceUpdateTriggers` (leaves, then enters: a teleport onto a lift parents at once) | `entity::antihack::teleport` → `trigger::force_update` |
| `RespawnAt` → `SetParent(null)`; `MountPlayer` → `SetParent(seat)` | `respawn_at`; `parent::drop_for_mount` |

## Not ported

- A trigger's second collider (the tugboat's box trigger has two): only the first is tested.
- A mounted player's `associatedMountable.HasValidDismountPosition` test, and the job path's cap of 6 clip hits.
  `associatedMountable` (`checks::associated`) is the host itself, or a vehicle module's vehicle.
- On unparent: a sleeper's delayed `SetServerFall`.
- AntiHack: the hot air balloon's noclip exemption for 5 s after unparenting
  (`IsColliderBlocking`), the elevator-lift recheck, tick history in parent space.
- Dropped items are parented by triggers whose `interestLayers` hold layer 31: tugboats, player boats, trains, the cargo
  ship, ghost ships, balloons, lifts, planks, not rowboats, RHIBs or cars (`parent/contacts.rs`, `item_physics/parented.rs`).
- Corpses, dropped backpacks, vehicles and NPCs are not trigger-parented yet.
- The batched re-check uses the base clip test, so `TriggerParentElevator.IgnoreParentEntityColliders`
  only matters on enter; a ride stays parented because the floors' shaft-top colliders are off
  below the top floor (`deployable/elevator/colliders.rs`).
- Triggers a prefab adds at runtime (`PlayerBoat` blocks, `Lift`, `BaseVehicleModule`).
