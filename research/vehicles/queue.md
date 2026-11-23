# Vehicles: live queue and parked hunts

Index: research/vehicles-handover.md.

## Live queue

0. Breadth leftovers (owner `vehicles`): `BaseEntity.IsVisibleAndCanSee(Vector3,Single)` waits on electricity's
   `BaseEntity.CanSee`. `TrainTrackSpline.MoveAlongSpline(float,…)` (vehicle/engine/train_track.rs `move_along`)
   resolves now; unverified because no entry runs a train spawn walk (needs a train scenario's vectors).
1. `task port:queue -- vehicles --ready`. Known unported callees from earlier passes (check the queue's order):
   - Flares: TryFireFlare / LaunchFlare / HeliPilotFlare (pilot FIRE_SECONDARY), FlareFireFailed, DoServerDestroy's
     DropItems, AdminFixUp's refill (`vehicle/engine/heli_flares.rs`).
   - PlayerHelicopter.Save pitch/roll/yaw: PilotInput / SetDefaultInputState (`vehicle/engine/heli_save.rs`, TODO).
   - Vendor: Greeting, buyEffect, victory gesture; HorseSpawner respawn; mission branches (`_activeMissionIndex`
     held -1); other NPCTalking providers (`provider::PORTED`); BroadcastEntityMessage's other receivers;
     NudgeTrigger membership (`spawner/area.rs` in_trigger is a point-in-OBB approximation).
   - Trains: SpaceIsClear kill, bogie yaws, `rearAtEndOfLine`, TryFindTrackNear's Terrain-layer candidates,
     couplings, UpdateClients/DecayTick bodies, ModularCarSeat code-lock swap gate.
   - Cars/mounts: ModularCar.DoDecayDamage, BaseModularVehicle.get_IsEditableNow (lift), BaseMountable.AttemptDismount
     / DoServerDestroy, TrainCar wheel positions, AttackHeliGunnerSeat/BasicCar EyePositionForPlayer overrides.
   - Push predicates: `swimmingState` hysteresis, OnLadder (TriggerLadder membership), IsBuildingBlockedByVehicle,
     PlayerBoat `Anchored`, Tugboat wave height (`vehicle/push_rules.rs`).
   - HotAirBalloon: raisedBounds/collapsedBounds swap (truth has both in entities.json), `Removed`'s DelayNextUpgrade.
   - Parachute collision death (`vehicle/parachute.rs`; follow on `distanceTravelled`). MLRS rocket owner kill credit.
   - Horse: moving items into the horse, protections, speed mod, the OnInventoryDirty caller; rest in VEHICLES.md
     § Horses "Not ported".
2. known.txt V4: HandleMountedOnLoad (a Parent seat rider's disk save lacks ParentInfo; vehicles-eyes/known.txt).
   It unblocks porting UpdateModelState's `ms.mounted = isMounted` in `save_player::update_model_state` (alone it
   fails 25 vectors: gf31-position-tick ×14, SamSite.WeaponTick ×11) and DismountAllPlayers vvt5 #7.
3. DismountAllPlayers vectors (vvt5 #6, #7). #6: PT boat mid-Kill (the probe writes no save/prefabID for a dying
   entity). #7: the `parentBone` field (`watch/entity.rs`) doesn't read a restored NPC held entity's parent from
   `Restored`; with that read #7 fails on the rider's flags (V4) and `dismount_pos` on a Broken boat (vanilla
   (-120.395, 0.264, -250.122), ours (-120.055, 0.400, -248.975)). That read also flips cap-cargo-crane#8503/#8516
   (HarborCraneContainerPickup.CheckMoveQueue) skip → fail, unexplained. Neither change is committed.
4. Other open V-codes (legend: `grep -rh 'Vehicles V' data/vectors/server/*/known.txt`):
   - V5 bench drops colliders (pad occupancy, vehicle broadcast: vec-vendor #63/#65 "buyboat" reaches no spawner;
     vanilla draws 3: MotorRowboat.ServerInit, DecayEntity.ServerInit ×2). Shared with research/npc-handover.md item 4.
   - V11/V12 TrainSignal: next signal and track users hang off TrainTrackSpline (MonoBehaviour, no net id; the only
     static list SidingSplines holds splines), so no static-list root reaches it.
   - V1 (module without its car), V2 (no body velocity), V3 (bone-hung seats, see item 7), V6–V10: bench/probe state.
5. SAM body sleep: wake half ported (`rsf_vehicle::body_sleep`, `deployable/sam/targets.rs` body_awake); sleep entry
   waits for S14e. Drone controlled/`isGrounded` (SweepTest of the flown body) also S14. No-rows fallback = Unknown
   (not a target). Det capture `data/scenarios/sam-heli.txt` → out/veh57/samheli2.
6. PhysX stage 14 vehicle sim: research/physx-stage14-vehicles.md § 4 (S14a–g). Oil-rig/deep-sea RHIBs stand still
   without S14f buoyancy + MotorRowboat thrust (BoatAI decision layer is ported); npc:world pins hull poses.
7. Bone poses for bone-hung seats (horse saddle, bike, craneoperator bone 3042214834): ours keeps the static frame.
   Retires V3, the skipped OverrideViewAngles (`rider_pose::face_anchor`) and the eye guard in
   `entity/bounds_eyes.rs` (`world_mounted_position`).
8. Boat building (scoped, not started): research/boat-building-scope.md. Then a PlayerBoat world check on
   `data/scenarios/playerboat.txt`, `HandleBeachedPushing` (PlayerBoat.cs:1197; needs a hull body), Kayak vectors
   (`Kind::Kayak`, no probes yet).
9. Live-server fixed grid: the engine's `fixed_update` and every `(time*16).fract()` gate (cargo, ch47, heli,
   bradley) hits k/16 only by chance off lockstep (free 240 fps clock). A step counter fixes the live server but moves
   every window replay's vehicle sends: plan it as its own change with a full regress A/B.

## Parked (hunt-era)

- samdip2 launch lag: `tube_launch` 15–30 ms late, growing per volley; 4 hits one fixed step late. Next would be
  WeaponTick dues + `lockOnTime` per volley both sides (DoTick reschedule tried, byte-identical, reverted).
- Per-reader pose stamps: negative result, patch out/veh47/poses-wip-p2.patch; don't retry without a target diff on master.
- carrepel (a) / carshove: vanilla car hurt from a debris/heli shove (GetSpeed spike); PhysX boundary, speed pin only.
- Horse fixed-update seat clips 175 vs 176 (horseupdate): CheckBox hit timing on the ridden pose.
- PT boat 50cal rider line of sight (phase-terrainslice-s1, out/botfarm/hunt-9/s1): vanilla's 3 rays from 23131's eye
  are blocked, ours' pass; likely a PT boat/turret collider bake miss. Check with a vanilla `rsf.call` raycast.
- event_world baselines: `patrolheli_matches_vanilla` needs `--features physx` + `RSF_PX_WORLDMODELS`;
  `bradley_crew` 67/733 is the BRADLEY.md NPC combat divergence.
- Catapult fireball rest positions ~0.5 m off (impact point a step from vanilla's).
- Boot-fill tunnel workcarts spawn at boot in ours vs ~64 s in vanilla: events line, not vehicles.
