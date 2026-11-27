# Vehicles: exact pass (wiring and proof)

Index: research/vehicles-handover.md. Playbook docs/server/EXACT-PASS.md. Earlier passes (exact, wiring,
body split): research/vehicles/early-passes.md.

## Wire pass (fix-wire-vehicles, round 7, worktree /srv/agents/work/rf-wire-vehicles, logs out/wirevehicles/)

- Baseline origin/master ab91d4f21 (`porttags progress --systems`): vehicles 391 called, 293 covered, 121 verified,
  98 unported. Per-tag status: `out/wirevehicles/unver0.tsv` (`vec`/`hit`/`unver`/`unported` + sites).
- Reachability probe (negative result): `rsf_vectors::cover::hit` on all 158 unverified rsf-vehicle tag sites, 10
  vehicle entries (`out/wirevehicles/probe-hits.txt`): only BaseVehicle.IsDriver ran (an `env::traced` engine
  answer: not claimable). No unverified rsf-vehicle port is reached by any entry; every gain needs wiring (behaviour
  pushes) or vectors. Don't repeat the probe without new wiring.
- Push 1 (boats; vectors from fix-capture's raw `out/capture/boats-vec`, now `data/vectors/server/veh-boats`):
  - BaseBoat.WaterVehicleDecay is its own static port (`clocks/decay.rs`, `#[port(ent = None)]`: gate, IsOutside,
    depth with Mathf.InverseLerp/Lerp exact); the recorded replay run keeps `water_decay_past_gate`. Kayak.BoatDecay
    and the new MotorRowboat.BoatDecay (`engine/boat_decay.rs`) call it with the `motorrowboat.*` convars
    (`conn::convars::float`). Retired rsf-vehicle `kayak::decay_due`.
  - BaseBoat.CheckDriftToShore: `do_shore_drift`, `drift_speed` convars, `secondsUntil/BetweenShoreDrift` statics
    (`DriftSeconds`, default 7200/120), `lastDriftCheckStatus` on the server `Vehicle` (no new component).
  - Fields: Kayak `timeSinceLastUsed`/`inCinematic`, MotorRowboat `timeSinceLastUsedFuel`, BaseBoat
    `preventDecayIndoors` (truth `prevent_decay_indoors`) / `driftDelayedUntil` / `lastDriftCheckStatus`.
  - Vectors 16/0/0 (WaterVehicleDecay 7, MotorRowboat.BoatDecay 4, Kayak.BoatDecay 3, CheckDriftToShore 2). Not stored:
    CheckDriftToShore boats#10/#11 (pass the drift; fail on the rider's restore: V4 parent.uid, kayak seat rotation
    V3-like), BaseBoat.ServerInit / Kayak.ServerInit (skip: ~40 unmodelled PlayerBoat/BaseBoat fields, e.g.
    `lastNavmeshMoveTime`, `pidController`, `worldAnchors`).
  - A/B (tools/ab-bytes.sh, master ab91d4f21 vs out/wirevehicles/bin1) on decay-vehicles-s20, vehicles3-deepsea,
    mount-dpvshallow, deaths2-carrepel-s31, combat5-flame-s26, alloweditems-bait-s10, car2-damage,
    vehicles2-horseupdate: control 0 diffs; branch only coverage.json (same hit sets).
- Push 2 (wiring): `base_vehicle::vehicle_parent` is the `VehicleParent()` dispatch (BaseVehicleModule /
  BaseVehicle / BaseVehicleMountPoint / SlotMachine / BaseMountable), the mount point's walk stops on
  `is_vehicle_root` (BaseVehicle / BaseVehicleModule). A/B bin1m (c91bedc1a) vs bin2 on 10 mount/car entries:
  control 0 diffs; only coverage.json, +BaseVehicle.IsVehicleRoot in 6. BaseVehicle.VehicleParent and the module
  pair stay unhit: `dismount_pos::points_owner` and `player_flags::get_mounted_vehicle` call BaseMountable's
  non-virtual form (modular-car seats: making them virtual is a behaviour push; check car entries).
- Push 3 (a232db334): untagged those three (a Vector-Skip only for a hit tag); push 4 re-tags them, now hit.
- Push 4 (behaviour, 0 byte changes): `points_owner` asks the virtual `vehicle_parent` for the seat and for
  each vehicle up (BaseVehicle's is none, a module's its car); `is_vehicle_mount_point` checks `allMountPoints`
  (the seat's vehicle lists it, up module parents to the asked vehicle); `get_mounted_vehicle` (no caller)
  takes the virtual. A/B bin3 (a232db334) vs bin4 on 16 vehicle entries: control 0; only coverage.json:
  +BaseVehicle.VehicleParent (7), +BaseVehicleModule.IsVehicleRoot/VehicleParent (deaths3-mountpickup-s33),
  -BaseMountable.VehicleParent in 4 (it had run on vehicles: a false hit, gone).
- Push 5 (8ec48e3e0): `ignoreVehicleParent` (truth `Dismount.ignore_vehicle_parent`: ballista, mortar,
  boat-building cannons and steering wheel). A/B on 16 gun/siege/vehicle entries: 0 diffs, coverage included.
- Push 6: BaseVehicle.PrePlayerDismount (empty base every override calls first) in `dismount::leave_seat`;
  `all_mount_points` tagged BaseVehicle.get_allMountPoints. A/B bin5m vs bin6 on 14 mount entries: only
  coverage.json (+PrePlayerDismount in 8, +get_allMountPoints in 2). Open: BaseCardGameEntity's override,
  PlayerMounted (callers in HorseSaddle/BaseSubmarine/Snowmobile/BaseVehicle.AttemptMount).
- Push 7 (331f20c47, 31bf82d84): BaseMountable.GetMounted is the virtual `mount::get_mounted` with Ballista's
  override (`GetDriver()`); `mounted_on` stays the `_mounted` field read. A/B on 53 mount/vehicle entries
  (out/wirevehicles/ab7.entries): only coverage.json (+GetMounted in 20). Gotcha: a Ballista without mount points
  recurses GetDriver ↔ GetMounted (vanilla overflows); only a test fixture has one, so it returns none there.
- Push 8 (76715cbec + untag): RidableHorse.get_HasSingleSaddle in `engine::horse::saddle`; HasDoubleSaddle wired,
  untagged (no entry mounts a double saddle). A/B 53 entries: only coverage.json (+HasSingleSaddle in 3).
- Push 9 (a4de0f51b): BaseVehicleModule.get_PropagateDamage in ModularCar.ModuleHurt; the vector field keeps the
  untagged `propagates`. A/B bin8 vs bin9 on 53 entries: only coverage.json (+get_PropagateDamage in 3 car entries).
- Push 10 (cff2b84d6, behaviour, 0 byte changes): BaseVehicleModule.OnHealthChanged is rsf_vehicle's port from
  the health setter (`conditionals::on_health_changed`), over modular_env hooks base_on_health_changed,
  module_item (module-container item at the module's socket), set_item_condition (Item.condition clamp + ceil
  dirty; new: the item follows the module's health), module_reached_zero_health (now in the setter, as vanilla,
  not after Hurt), refresh_conditionals. A/B bin9m vs bin10 on 53 entries: only coverage.json
  (+BaseVehicleModule.OnHealthChanged, +BaseCombatEntity.OnHealthChanged in 19).
- Push 11 (2f8659117): RefreshConditional's adjacency asks rsf_vehicle's TryGetAdjacentModuleInFront/Behind
  (lazily, past the health/lock checks) over first_socket_index (get_FirstSocketIndex), num_sockets_taken,
  try_get_module_at. A/B: only coverage.json (+the three in all 53: every world has cars).
- Push 12 (ede656a57): AcceptPropagatedDamage is rsf_vehicle's port over set_propagate_damage and EntityEnv.hurt
  (`hurt_call::hurt_amount`); `hurt_info` routes every vehicle module to BaseVehicleModule.Hurt, ahead of the
  Combat check (e0c42c0c0). The server fn keeps the tag: server vectors trace calls through server probes only.
  A/B vs merge control: 0 byte changes, hit set unchanged.
- Push 13 (c67612310, pure): the WorldEnv trace bridge. rsf_vehicle `traced` enters through
  `Env::trace_enter/exit`, and WorldEnv opens `+rsf.trace` records (`probe::open_bridged`). probe::record
  dedupes the same fn opened directly inside itself by the other side, so a server `#[hit]` keeps its tag and
  vector invoker. Moving tags to rsf_vehicle would skip their vectors. A/B over 204 entries: 0 byte changes,
  coverage.json identical.
- Push 14 (939862a42): ModularCar.ModuleHurt, PropagateDamageToModules and AcceptPropagatedDamage run
  rsf_vehicle's bodies. The new hooks are attached_modules, kill_gib, propagate_damage, base_module_hurt and
  `Env::random_end_call`. The draw is at the PropagateDamageToModules site, and the server fns stay as the
  vector entries. A/B vs bin13 over 204 entries: 0 state diffs, coverage.json identical. randlog.jsonl changes in
  4 entries (car-spawn-wear, car2-damage, tapclock-loottags-s22, vehicles5-carshove), and only in the `at`
  source location: the PropagateDamageToModules draw moved from car_damage.rs:204 to engine/env.rs:56, and the
  OnModuleDamaged draw from car_damage.rs:245 to car_damage.rs:229. Site, seq and stream states are unchanged.
  Vectors: PropagateDamageToModules 4/4 and AcceptPropagatedDamage 7/7 pass, with 0 skips. Only
  AcceptPropagatedDamage is claimed. Its body (set_propagate_damage, hurt, set_propagate_damage) doesn't read
  attached_modules.
- Blocked: ModularCar.PropagateDamageToModules claim. It draws once per `AttachedModuleEntities` entry, and
  attached_modules is net id order (TODO(exact)). Vanilla's list is `ModuleEntityAdded`'s `List.Add` order, the
  `Invoke(0)` that `OnChildAdded` queues. Net id order matches it on every path we run: fresh spawn adds modules
  in socket = spawn order, a load spawns in net id order (children/restored.rs), and kills keep the order of the
  rest. All 16 multi-module `<AttachedModuleEntities>` lists in data/vectors/server are in net id order. Unblock:
  a per-car attach list filled where `ModuleEntityAdded` runs (modular_preset, modular_load::modules_added, the
  invoke's one-frame delay), read by attached_modules, clocks/decay.rs and engine/car.rs.
- Blocked: ModularCar.ModuleHurt claim. BaseModularVehicle.ModuleHurt is `DoExplosionForce(info)`, and
  base_module_hurt is empty (TODO(exact): no rigidbody impulse). Its 9 vectors pass anyway, since none of them
  records the body's velocity. DoExplosionForce (BaseVehicle.cs:835) checks !IsDead, !IsTransferProtected and a
  non-kinematic rigidBody. Then, with num = Explosion + AntiVehicle × 0.5 > 3, it calls
  `AddExplosionForce(min(num × 100, 10000), HitPositionWorld, 1, 2.5)`. That changes only the body's velocity,
  so the car's later poses. rsf_vehicle has it exactly (`mountable::do_explosion_force`), but WorldEnv implements
  neither `add_explosion_force` nor `body_kinematic`.
- Prerequisite for the ModuleHurt claim: a simulated car rigidbody (wheel colliders, suspension,
  PhysX-matching integration in rsf-physics). Today cars move by pinned poses (vehicle/track.rs), which already
  carry vanilla's push. Decided against (superseded by the car rigidbody pass below): wiring the guard with a no-op force sink, and a per-car attach list
  for the PropagateDamageToModules claim. Both would be 0-byte claim-enablers that aren't worth their cost.
- Claims of this pass: BaseMountable.GetMounted, RidableHorse.get_HasSingleSaddle,
  BaseVehicleModule.get_PropagateDamage, BaseVehicleModule.OnHealthChanged, BaseCombatEntity.OnHealthChanged,
  BaseVehicleModule.TryGetAdjacentModuleInFront/Behind, BaseVehicleModule.get_FirstSocketIndex,
  BaseVehicleModule.AcceptPropagatedDamage. Blocked: ModularCar.ModuleHurt (car rigidbody),
  ModularCar.PropagateDamageToModules (attach order). Unreached modular_env hooks (editing, lift, storage) stay
  `unimplemented!()`.

## Car rigidbody pass (fix-car-rigidbody, worktree /srv/agents/work/rf-car-rigidbody, logs out/car-rigidbody/)

- Attach order (59a61394b): the "net id order on every path" above is wrong for a boot. SaveRestore.Load
  spawns records in file order (saveList's HashSet order, persist/save_list.rs), and each child's Load parents it,
  so OnChildAdded's Invoke(0) adds modules in file order. Det vanilla boot of out/botfarm/veh26/r6/window.sav:
  car 151633 lists [151646,151638,151642] while net id order is [151638,151642,151646] (out/car-rigidbody/savorder.txt).
  `ModularInventory.attached` holds the order: vehicle/attached_modules.rs `added` (preset spawn, children/spawn.rs,
  modular_load), with `load_order` = save-list order on a real boot. Every reader (car_damage, collision_damage,
  decay, engine, modular_env) goes through `attached`. TODO(exact) left: a live-save window keeps net id order
  (vanilla's is the server's history), and the add happens at spawn, not on the next LateUpdate.
- Vectors data/vectors/server/hurt-load (scenario data/scenarios/hurt-load.txt; its header has the capture
  command, run it with `SAVE=out/car-rigidbody/veh26r6/proceduralmap.2000.2026.289.sav`: the .map must sit beside
  the save): 22 vectors, 12 pass. Control on base 8ab529d04: the PDTM/ModuleHurt vectors skip "not settable (ours
  [151638,151642,151646], vanilla [151646,151638,151642])" (out/car-rigidbody/vec-control.log).
  H2 fixed (16a1e5c97): include.txt `*VehicleModule*.Hurt state <AttachedModuleEntities>`, hurt.toml regenerated
  with `--fns` (out/packets/26139947/hurt.json is gone), recaptured; the Hurt vectors' module healths now pass.
- PostConditionalRefresh (16a1e5c97): vehicle/conditionals/camper.rs, run after a module's RefreshConditionals
  (modular_env) and SetUpModule; it was live-only behind `rsf.camper.live 1` until exact (gate since dropped,
  below). coverage.json differed in all 221 A/B files because its two new
  #[hit] tags raise `instrumented` 5449 → 5451. Neither is in any entry's `hits`. Truth: VehicleModuleDump writes `seatConfig` per conditional (camper conditionals
  35/36/37). Staged: out/truth-stage/car-rigidbody/vehiclemodules.merged.json = the installed file plus only the
  seatConfig keys (merge-seat.py; a fresh full dump differs elsewhere by random-spawn noise: collider centres 1 ulp,
  2module_fuel_tank reached). Installed 2026-11-24 after a byte A/B on all 221 entries (installed vs staged
  truth, branch binary: identical; backup vehiclemodules.json.bak-20261124-seatcfg). With it the bench re-places the oven and
  seats but 1e2–1e3 ulps off vanilla (known H1, TODO(exact)); the frame chain (car held q, module local from the
  save Euler) and the 5-level target chain are the unverified inputs. Negative result: the bench's hold_rotation
  puts a child's recorded WORLD rotation into its StoredRotation; skipping or unwinding it for children broke 3
  cap-cargo-crane vectors (the container needs the world q) and didn't move the seat numbers, so reverted.
  PDTM stays unclaimed: H1 is in its callees.
- Per-level check: include.txt `*VehicleModule*.Hurt state transform.position` (recaptured). vehicle/car_pose_vector.rs
  reads a car hierarchy's world position through rsf-unity's Transform over entity_chain, held at pre, so the
  first level that differs fails. First divergence found: level 1 (modules). The bench's hold_rotation stored the
  recorded WORLD q as a restored car child's local rotation, giving car_q². Unwinding it (local_for_world) left the
  seats and locker 1–2 ulps off. Skipping the hold for car children (vanilla's local = the load's Euler) makes every
  pre level match: car, modules, oven, locker, seats. With `RSF_VECTORS_CAMPER_LIVE=1` the bbq re-place is exact.
  Seats and storage, resolved: neither was math. (1) The seats were never written. `mountables` read
  `Restored.base_vehicle`, but Restored is the network form (`network_form` drops baseVehicle), so it now reads
  `DiskOnly`. The earlier "1 world ulp" was the unwritten seat, within an ulp of the target. (2) A restored storage
  child had no StoredRotation, so only the Euler of the assigned rotation was kept and rebuilt 1–2 ulps off; the
  assigned quaternion is now kept. UnityPlayer.so (set_position 0xd19650 → InverseTransformPosition 0x817e30;
  set_rotation 0xd19400 → 0x817f80 + normalize; get_rotation 0xd1b410) matches rsf-unity's inverse_transform_point,
  local_for_world and world_rotation lane for lane at unit scale, and an offline f32 replay of the storage write hits
  vanilla's bits, so no oracle extension was needed. Unit-scale caveat: the inverse multiplies by a rcpps+2-Newton
  reciprocal (0x40000002 then 2.0), not a divide.
  - Reader: car_pose_vector's transform.rotation reads only a transform holding its assigned quaternion
    (`bounds::held_rotation`). Spawned modules hold a socket quaternion their save's Euler can't rebuild (vanilla
    module ≠ car q by 1 ulp with a zero saved Euler, server-hurt#39). entity_chain no longer re-stores a held
    quaternion (StoredRotation/RestoredEuler), since store is not idempotent: this fixed the car roots' 1-ulp reads.
  - Gate dropped (its own push): rsf.camper.live, ServerConfig.camper_live, RSF_VECTORS_CAMPER_LIVE and
    hurt-load/known.txt are gone. PostConditionalRefresh runs by default, and every hurt-load vector passes.
    Its #[hit] first sat above the camper class check, so 88 entries without a camper "hit" it (the #[hit]
    pitfall). The untagged virtual dispatcher now checks the class first.
  - Claims (all vectors pass, 0 skip, no known line):
    - Claimable: EngineStorage.OnModuleDamaged (4), ModularCar.ModuleReachedZeroHealth (2), ModularCar.OnDied (1).
    - Unclaimed, a TODO(exact) callee: ModularCar.ModuleHurt (13) and BaseVehicleModule.Hurt (29) reach
      DoExplosionForce → mount_env add_explosion_force (no car rigidbody sim).
    - Unclaimed, a TODO(exact) callee: VehicleModuleStorage.Hurt (14), VehicleModuleEngine.Hurt (14),
      AcceptPropagatedDamage (11) and PropagateDamageToModules (6) reached VehicleModuleStorage's then-unported
      TrySpawnExplosion (ported since: see TrySpawnExplosion below).
- Control flake (determinism lead for round 9): a base-vs-base A/B on bin5 (base 28d5f2b23) diffed 6 inv*
  entries. inv2-sash-s28, inv3-corpseuids-s8, inv3-lifestory-s14, inv4-droplos-s21 and inv4-partialname-s28 differed
  in ours/randlog/det-spawns; inv3-pickupeat-s13 failed "replay: our capture has no FinishLoading". A rerun was
  all same. Log: out/car-rigidbody/flake-control-bin5/bin5-control.log. The run dirs (last-rf-car-rigidbody-2351233,
  -2362321) were pruned before they were copied.
- maxStackSize (ea7b129ed, behaviour, its own push): container_io::server_init applies the prefab's allowedContents,
  allowed items and maxStackSize to fresh containers only. A loaded one keeps its saved values, as ItemContainer.Load
  does (a crude tank saves 2000). Found by hurt-crude: 63 vectors failed on it.
- TrySpawnExplosion (97777a4d0): vehicle/crude_explosion.rs. It runs inline in VehicleModuleStorage.Hurt, before the
  base Hurt, as vanilla does. The stamp lives on Vehicle.last_explosion_spawned (no new component). The unit is found
  through modular.crude.storage_unit (`storage.storageUnitPrefab`): vehicle storages don't list it. The boulder goes
  through weapons::explosive::spawn_and_explode, which is shared with the siege explosive. The draws are the
  explosive's per-site ones, and vanilla's stream equals ours through the car's PropagateDamageToModules.
  - Observed: scenario data/scenarios/hurt-crude.txt (the tap's Give adds a car module); vectors
    data/vectors/server/hurt-crude (83): 77 pass, 2 skip (ignoreModule null), 4 known.
  - Sibling include rule: include.txt `VehicleModuleStorage.TrySpawnExplosion graph <Vehicle>k__BackingField`
    (+ AttachedModuleEntities, children, transform.position, PropagateDamage), hurt-crude.toml regenerated, recaptured.
    The TrySpawnExplosion vectors now build the engine 4009 and fail by the same ulps as the Hurt ones.
  - Known cause, open: Vis.Entities order. The blast's hit points and damage are bit-exact, but vanilla hits car 3572,
    tank 4015, engine 4009, while ours goes by net id (car, engine, tank). That moves the second hit's propagation
    draws onto other modules. Not to be inferred from samples (a heuristic): it is round 9's "physics query order
    parity" line (PhysX broadphase/BVH order, with NoClip's on worlditem-spoil).
  - Claims: none. VehicleModuleStorage.Hurt and TrySpawnExplosion have known lines; the rest of the module tree still
    reaches DoExplosionForce's TODO(exact).
- Final handover (line stopped). Open items, each blocked on a missing input:
  - Car rigidbody sim: ModularCar.ModuleHurt, BaseVehicleModule.Hurt and the module tree stay unclaimed through
    DoExplosionForce → add_explosion_force (TODO(exact)). Missing: a bit-exact PhysX rigid solver, WheelCollider and
    CarPhysics in rsf-physics, a new subsystem rather than a line.
  - Vis order: the 4 hurt-crude known lines. Missing: PhysX's overlap query order (round-9 physics query order line).
  - Control flake: base-vs-base diffs on 6 inv* entries (below). Missing: the run dirs (pruned) and a repro; next
    base-vs-base A/B that diffs, copy its last-* dirs before anything prunes them.
  - Attach order on a live-save window (TODO(exact) above): missing vanilla's server-history order.
- DoExplosionForce (79e365cb3): base_module_hurt calls rsf_vehicle::mountable::do_explosion_force with the
  prefab's explosionForceMultiplier and explosionForceMax. engine/mount_env.rs gives isKinematic (false on a car
  with a body) and a no-op AddExplosionForce. The replay track pin carries the push. ModuleHurt stays unclaimed
  (TODO(exact) live). Size of a real car body: WheelCollider suspension and friction, CarPhysics, and PhysX's rigid
  solver, bit-exact. That's a new rsf-physics subsystem and out of scope for a line.
- Trains (parked): the tap now names a spline by its truth path (SplineRef.cs) and veh-trains was recaptured;
  the bench reader is still missing (research/recapture-handover.md § Train spline identity).
  MoveAlongSpline's `MoveResult` records `ret: null`.
