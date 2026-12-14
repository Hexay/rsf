# Vehicles port handover (system 8 of research/porting-plan.md)

Goal: identical to vanilla 26139947, world state included; real ports only. Facts: docs/server/VEHICLES.md (§ Horses,
§ Engines and fuel, § Player boats, § Shore drift, § MLRS, § Trains, § Siege engines, § Vehicle vendor, § World check,
§ Not ported). Per-pass history (fix-vehicles17 … fix-vehicles62, split 2026-11-23): `git log -p -- research/vehicles-handover.md research/vehicles/`.

## Index

- research/vehicles/exact-pass.md — wire pass (fix-wire-vehicles) and car rigidbody pass: proof per push, open
  blockers.
- research/vehicles/horse.md — horse legs (FIMSpace LegsAnimator port), breed/health load note.
- World checks: `task vehicles:world`, `horse:world`, `mlrs:world`, `vendor:world`, `npc:world`. Open vector codes
  V1–V12: `grep -rh 'Vehicles V' data/vectors/server/*/known.txt`.

## Exact pass

See research/vehicles/exact-pass.md; wiring state: § Start here.

## Open blockers

- Max health lives in 4 stores (Restored override, balloon `HabEquip`, module item condition, horse breed): wiring
  SetMaxHealth/OverrideMaxHealth needs one `MaxHealthState`.
- DisableTransferProtection: only PostServerLoad reaches it, and a live snapshot skips that: needs a disk-load scenario.
- The engine's `fixed_update` and every `(time*16).fract()` gate (cargo, ch47, heli, bradley) hits k/16 only by chance
  off lockstep; a step counter fixes the live server but moves every window replay's vehicle sends.
- PlayerEyes.set_bodyRotation: probing it throws in BasePlayer.ServerInit at save load; needs a tap guard.
- Per-reader pose stamps: tried, negative; don't retry without a target diff on master.

## Start here

- Breadth pass done: ~313 methods ported unwired into crates/rsf-vehicle. The rest is owner `-`
  (Env leaves, not ports), electricity, ai.
- Extension (census methods with no system on vehicle types): seeded per candidate with `task port:queue --
  <Type.Method> --ready`; ported into boat_ai(_states), boat_tick, car_tick, ground_parts, ground_tick,
  horse_body, vehicle_base, vehicle_children, train_collide (+ dpv, train, car_save). Done: only the
  construction-only methods below stay ready. BoatAI's think/avoid/states stay in rsf-server and are `BoatAiEnv` leaves.
- Breadth layout: one module per family, each with an `XEnv` sub-trait of `env::Env` for the engine's answers
  (`entity::EntityEnv` ← `mountable::MountEnv` ← `ground::GroundEnv` / `mount_points::SeatEnv`;
  `inventory::InventoryEnv` ← `modular::ModularEnv` ← `module_storage::StorageEnv` ←
  `modular_inventory::ModularItemEnv` ← `car_save::CarEnv` (+GroundEnv); `horse_parts::HorseEnv`;
  `train_car::TrainCarEnv` ← `train_set::TrainSetEnv`; `marine`, `crane`, `games`, `stats`, `mlrs`, `world`).
  rsf-server's `vehicle::engine::WorldEnv` implements EntityEnv, InventoryEnv, HorseEnv, ModularEnv, StorageEnv,
  ModularItemEnv; the rest have no server side yet.
- Exact pass (wiring): implement the sub-traits in rsf-server and switch its inline code over to these ports.
  Dual implementations to retire: `BaseEntity.IsOutside()` (rsf-server privilege/outside.rs:15 tags it without the
  `()` hint, so it never resolved).
- `TODO(exact)` (15): TimeSince.PassedSince not in the decompile (`marine::boat_save`); null CreateEntity / null
  GetContainer throw in vanilla (`module_storage::create_storage_entity`); culture ToLower
  (`stats::lookup_name_lower`); HashSet<ITrainTrackUser> order (`train_car::register_track_user`); null
  `child as StorageContainer` throws (`vehicle_children::dpv_on_child_added`); 10 Unity built-ins routed
  through `EntityEnv` (`v_*`/`q_*`): implement each with rsf_server::math::unity (ProjectOnPlane has none yet).
  Never hand-write Unity Vector3/Quaternion math in rsf-vehicle (math.rs header).
- Not ported (construction only, no server-observable logic): `GetWheels` (Bike, ModularCar), `PreInitShared`
  (Bike, RidableHorse), `GroundVehicle.CreateFuelSystem`, `HotAirBalloon.InitShared`, `BoatAI.SetupStateCache`,
  `BaseVehicle.Enumerator.Box.Enter/LeavePool`, `BaseVehicle.add_*` event accessors.
- Work comes from `task port:queue -- vehicles --ready` (callees first); ai, vehicles and electricity go first.
- Read docs/net/FIX-AGENT-BRIEF.md first. Method list: `task rsre -- packet vehicles` (regenerate
  out/packets/26139947/vehicles.md; it predates most ports).

## Gotchas

- Never edit the worktree while a gate builds, tests or runs clippy: its stages compile the live tree (a mid-gate edit
  failed clippy-physx once). Park work as patches until regress starts.
- out/regress is shared: a re-pin overwrites the gate's store (hashes are blake3). Retire an old entry and pin its
  replacement in one branch commit.
- Vanilla's det tap isolates BoatAI's own draws (RSF_DET_ISOLATE; `rand::shared::isolated_range("BoatAI")`); the
  nested state classes use the shared stream. BoatAI OnTick runs in the next frame's ServerMgr.Update.
- `FlagsUpdateScope.Set` writes flags at once: an On cleared mid-step stops that step's burn.
- Vector probes: a piece's `graph` needs `parentEntity.uid` to reach its vehicle. Near shore, static colliders
  interfere (seat clipping, dismount points): use open water (`rsf.spawnat … y 0`); a horse wants flat field
  (`(-45,100)`); a gallop into rough ground ragdolls it.
- Repro: `fuel <heli> <itemid> [n]` (RPC_OpenFuel; `fill` opens nothing on a heli); ours ignores rsf.* console from
  a player; give the bot `god` or a SAM volley's splash kills it.
- A det A/B whose vanilla loaded a save needs `+rsf.save`; without it boot ids and PostServerLoad rows differ.
- PlayerBoat.cs is 2420 lines: read it in ranged slices or via `task rsre -- xref`, never whole.
