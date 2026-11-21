# Vehicles port — handover (system 8 of research/porting-plan.md)

Branch `fix-vehicles39` (vehicles40 continues on it: origin/master d866cd88 merged in), worktree
/srv/agents/work/rf-veh16. Status and design: docs/server/VEHICLES.md § Horses, § Engines and
fuel (Kayak, AttackHelicopter, HotAirBalloon), § Player boats, § Shore drift, § MLRS, § Siege
engines, § World check. Method list: `task rsre -- packet vehicles` (regenerate out/packets/26139947/vehicles.md:
it predates most ports).

## Install at merge

fix-vehicles56 (InvokeHandlerFixedTime, TrainSignal): none. fix-vehicles54 (SAM heli target): none (tap mod rebuilds at boot). fix-vehicles53 (carshove entry): none. fix-vehicles52 (heli save): none (truth `fuelGaugeMax` is already in entities.json). fix-vehicles51 (GetSpeed pin): none (the tap mod rebuilds at each tap-run boot). fix-vehicles50 (flares): none. fix-vehicles49 (comfort): none. fix-vehicles48 (openvending): none.

fix-vehicles47 (vendor): `out/truth-stage/vehicles47/conversations.json` and
`out/truth-stage/vehicles47/vehiclespawners.json` → `out/truth/26139947/` (ConversationDump,
VehicleSpawnerDump; world 1000/12345). Without them no NPC talks (`provider::conversation_for` is
None) and the vehicles-vendor vectors fail. `out/veh47/vendor-world/` → `out/vectors/vehicles-vendor/`
(`task vendor:world`). Before install: `RSF_VECTORS_TRUTH=<overlay>` (vector bench) and
`RSF_WORLD_TRUTH=<overlay>` (world check); overlay used: out/veh47/truth.

fix-vehicles39 (vehicles40 commits included), fix-vehicles39-speed, fix-vehicles38, fix-vehicles37, fix-vehicles36: none (fix-vehicles35's trains file still applies).

fix-vehicles35: `out/truth-stage/veh35/trains.1000.12345.json` → `out/truth/26139947/trains.1000.12345.json`
(TrainDump; without it workcarts keep their spawn-point pose).

fix-vehicles34, fix-vehicles33, fix-vehicles32: none needed.

fix-vehicles31: `out/truth-stage/veh31/horse.json` → `out/truth/26139947/horse.json` (HorseDump:
breeds' maxHealth; without it old-capture horse decay is skipped, as before).

fix-vehicles30: `out/truth-stage/veh28/vehiclemodules.json` → `out/truth/26139947/vehiclemodules.json`
(module colliders + conditionals, now committed; without it modules have no colliders, as before).
fix-vehicles29, fix-vehicles28: none needed.

fix-vehicles27: `out/truth-stage/veh27/ch47.json` → `out/truth/26139947/ch47.json` (adds
`servergibs`/`gibs`; built from this branch's tools/truth, default world; the rest of the file is
unchanged). Without it the CH47 still dies, gibless as before.

Gotcha: never edit the worktree while a gate builds, tests or runs clippy: its stages compile the
live tree (a mid-gate edit failed clippy-physx once). Park work as patches until regress starts.

## Done

- fix-vehicles17: RidableHorse (`task horse:world` 1001/1001, vectors 25/25).
- fix-vehicles18: PlayerBoat engine-free port (`rsf-vehicle` `player_boat/`), vectors 64 pass /
  2 skip (out/vectors/playerboat-vec2 → data/vectors; capture out/vectors/playerboat). Lockstep
  start-table rows: loaded PlayerBoat `CheckForPlayersAboard`/`BoatDecay`, loaded BaseBoat
  `CheckDriftToShore` (cadence only).
- fix-vehicles19:
  - Shore map in truth and `rsf_vehicle::shore`; `CalculateAdjustedMaxVelocity` vectors 2/2.
    Both vectors are within 20 m of shore, so the factor clamps to 0.3 and the check is weak.
  - `BaseBoat.CheckDriftToShore` (`vehicle/shore_drift.rs`). Not world-checked: it needs a
    7200 s capture.
  - MLRS (`vehicle/mlrs/`). `task mlrs:world` scores 120/903; the rest is ulps in TrueHitPos /
    HRotation (VEHICLES.md § MLRS). Safe zones are in truth (`world::safe_zones`).
  - Balloon `UpdateIsGrounded` + `CheckGlobal` (`vehicle/balloon_ground.rs`), not world-checked.
  - Boat-building scope for the coordinator: research/boat-building-scope.md.
- fix-vehicles20:
  - Regress blocker. Cause: window replays run off lockstep, on a free clock whose frames hit the
    1/16 s `FixedUpdate` grid only by chance (f32 `Time.time` exactly k/16). So MLRS realign sends
    fired at random frames (the "update after a mount" lines were a spawned MLRS's first chance
    step), and a balloon switched `On` never got FixedUpdate's fuel-off. It stayed global, and its
    later kill sent far players a destroy. Fix: `determinism::start::off_fixed_grid`; MLRS
    `VehicleFixedUpdate` and `balloon_ground` skip such windows. Also: restored MLRSs init after
    the combat data (they had no `Mlrs` at all before); `MLRS.OnChildAdded` storage ids
    (`link_storages`; 3 entries' state≠ −2). All 7 touched entries now pass at or below their
    ceilings.
  - sim.rs split: `sim/{mod,clock,rng}.rs`.
  - Battering ram swing (`vehicle/ram_attack.rs`, truth `ram_fields.rs`): see VEHICLES.md
    § Not ported. Ported, not vanilla-checked.
  - Balloon equipment (`vehicle/balloon_equip/`): VEHICLES.md § Boats and balloons. Repro script
    `data/repro/hab-armor.txt` (new bot step `rpci`: an RPC with one Int32). botfarm's repro
    replay now honours `RSF_REGRESS_TRUTH`.
  - Gotcha for later ports: the engine's `fixed_update` (and every `(time*16).fract()` gate:
    cargo, ch47, heli, bradley) has the same chance-grid behaviour off lockstep, on the live
    server too (the free 240 fps clock rarely lands on k/16). A step counter would fix the live
    server, but it moves every window replay's vehicle sends: plan it as its own change.

- fix-vehicles22: BoatAI (`spawn_group/boat_ai/`, VEHICLES.md § Not ported → deep-sea RHIBs).
  `task npc:world` before and after: `Tally { npcs: 387, state: 308, container: 308, pos_1m: 172,
  health: 383, target: 361 }` both. The ~113 misses are the 12 boat scientists' `pos` (100–350 m:
  vanilla's hulls move under buoyancy + thrust, ours have no rigid body); state/container/
  health/target already matched. No new "draws vanilla doesn't make": the f320 draws (HasFuel,
  OrbitState.GetRandomPointOnCircle, WanderState.PickNewMacroTarget ×3, WanderState.Update) land
  on vanilla's census. Gotchas: vanilla's det tap isolates BoatAI's own draws (RSF_DET_ISOLATE:
  `AvoidObstacles` uses `rand::shared::isolated_range("BoatAI")`), the nested state classes are
  on the shared stream; OnTick runs in the next frame's `ServerMgr.Update` (`BoatWorkQueue`);
  vanilla's boat positions per frame are in npcw1's det-invokes.txt (`AIDriverUpdateLoop … @x,y,z`).

- fix-vehicles23: catapult fire, `DeployableSiegeExplosive`, the battering ram's engine
  (`Kind::Ram`) and its world-check scenario (VEHICLES.md § Siege engines); MLRS launch offset
  0 (was 1); mount.rs split (`mount_anchor.rs`); tools/replay `vehicle_deaths` skips catapult
  ammo. Scratch decoders used for repro diffs: spawns/updates/destroys by net id over a tap
  jsonl (Entities field 1 → baseNetworkable uid 1 / prefabID 3).

- fix-vehicles25:
  - Heli frame merge (9fb881ca): fixed-step `each_step` runs death check then events21's parent
    step.
  - RHIB hull setup order (1f50fa5d): vanilla's `curList` swap-remove order, followed through the
    census (`census::ported_name` maps the `<SetupAI>b__0` closure to `BoatAI.SetupInternal`,
    the queued invoke carries the BoatAI's net id, `start::pin_start_uid` pins ours' id counter
    to det.jsonl's, `install_start_invokes` once, and loadout's `on_given_to_player` creates a
    MedicalTool's held entity). npc:world `Tally { npcs: 387, state: 344→345, container:
    344→345, pos_1m: 259→325, health: 383, target: 377 }`. Vehicle world checks unchanged.
  - MLRS client RPCs (6d87d1fe, `vehicle/mlrs/rpc.rs`): SetTargetHitPos, Fire_Rockets,
    Open_Rockets, Open_Dashboard, guards from surface.json.
  - Bot step `drive <prefab> <ms> [buttons]` (c9dd9c6e), `data/repro/drive.txt` (car + CH47
    scientists). The live fixed-grid repro (goal 2) has not been run yet.
- fix-vehicles26:
  - A `WantsMount` on a modular car picked the car itself (its seats live on modules):
    `GetIdealMountPoint` now walks `allMountPoints` (`car::seats`). A car seat's `Mounted` frame is
    the car's (module transforms are car-local, so the rider never followed the car and dismounts
    picked another closest point). Drive repro r1/r5: 6/19 → 1/20 differ (mount, ModularCarUpdate
    while driven, ForcePositionTo/ForceResetRotation on dismount, remount all match).
  - Reserved7 pins (`track_pins.rs`): the first pin is the state at first sight, set without a
    send; flag = pinned sleep && !AnyMounted (`InUse`; ModularCar ignores riders: its override is
    pose-unchanged). combat6-fire-s28 back to its ceiling (an extra update at a sub's mount).
  - CH47 is `globalBroadcast` (MainIsland group 2), set in `ch47::server_init`: vanilla sends a far
    player the root, marker and seats together; ours sent only the children (the replay counts
    unrooted spawns at distance 0, so it showed as "extra children").
  - `vehicle::nav_settle` dropped: master's `npc::navbuild::settle` ports the same.
  - tools/replay `RSF_REPLAY_UNPIN_UPDATES=1`: drops `vehicle_tracks.updates` to check ours' own
    UpdateClients clock.
- event_world baseline failures (diagnosed, not fixed):
  - `patrolheli_matches_vanilla` (out/ev21/heli-main): 2072/2660. All 588 misses are
    `HelicopterDebris` "only ours": gib physics needs `--features physx` and a staged
    `RSF_PX_WORLDMODELS`; the test's default (non-physx) config cannot pass it.
  - `bradley_crew`: 67/733, the documented NPC combat divergence (BRADLEY.md, 67/730); the test
    asserts equality. Scenario note: `patrolhelicopter.lifetimeminutes 5` is rejected by vanilla
    too (the convar is `heli.lifetimeminutes`): both keep 30 min, not a cause.

## Open (in the brief's order)

- vehicles56 (2026-11-21):
  - InvokeHandlerFixedTime is its own handler (`entity/invoke_fixed.rs`; the shared tick is in
    `entity/invoke_tick.rs`). It runs in LateUpdate after InvokeHandler on `clocks::fixed::fixed_time`.
    Vehicles with PositionTickFixedTime queue `NetworkPositionTick` (0.01, 0.01) there. Fresh
    1000/12345 lockstep (scratchpad `fresh.sh`, out/veh54/fx1): all 9 rows have vanilla's dues,
    takes 3683/3683.
  - TrainSignal ported (`vehicle/engine/train_signal.rs`; walk callback `train_track::move_along_with`).
    Car track users are `TrackUser`. fx4: 10 refresh rows with exact dues, f600 flags equal det-end.sav.
  - Vectors are in `data/vectors/server/train-signal`. known V11 (SetUpSignal ×10) and V12
    (HasOccupant ×2, RefreshLightState ×1): the next signal and the track users hang off
    TrainTrackSpline. It is a MonoBehaviour with no net id, and its only static list
    (SidingSplines) holds splines, not entities, so no static-list root can reach it.
- vehicles57 heli body sleep (2026-11-21; stopped before porting, as it needs velocity).
  - Det capture `data/scenarios/sam-heli.txt` (out/veh57/samheli2). The static SAM sits in a dip.
    TargetScan skips a CenterPoint below the SAM eye, and ours' scan.rs:114 has that too, so a level
    heli is never checked.
  - Vanilla, ha (parked): awake and shot at 2.0–5.9 s, asleep at 6.44, then IsValidSAMTarget false.
  - Vanilla, hb (mounted at 2.0 s, no keys):
    - Asleep at 1.5625, 0.56 s after spawn.
    - Woken by the mount (OnServerWake 2.125). No script calls WakeUp on mount, so this is
      PhysX-side contact.
    - Asleep again at 2.625 and false while idle.
    - FORWARD at 18.75 wakes nothing until the engine is On (23.875, MovementUpdate's AddForce).
      Then true, and the SAM fires.
  - PhysX 4.1.2 (out/physx/src; DyBodyCoreIntegrator.h updateWakeCounter, NpRigidDynamic.cpp):
    - WakeUp and autowake AddForce/AddTorque (non-zero only) set the wake counter to 0.4 s.
    - At ≥ 0.2 s it only decays by dt.
    - Below 0.2 s, the accumulated ½(v² + ω·I·ω/m) is tested against (1 + counted pairs) ×
      sleepThreshold. Sleep comes at counter 0, or from `Sleep()` in ApplyHandbrake once recent
      |v|² < 0.05.
  - Ported, the wake half only: `rsf_vehicle::body_sleep` (Awake/Asleep/Unknown; Unknown → not a
    target). Wakes come from the hover AddForce (engine On, not ground-controlled on the ground,
    up > liftDotMax, y < serviceCeiling 175), from a push (DoPushAction's force), and from the
    0.2 s post-wake floor.
    - Wheel torques mark it maybe-woken, ApplyHandbrake marks it maybe-slept.
    - `sam/targets.rs` body_awake: pins first. Pinned replay bodies have no Engine, so they use
      pins only.
    - Sleep entry waits for S14e. Ours is not checked against the capture: the world-check
      harness's terrain is synthetic, so it has no dip.
  - Full vehicle sim size: research/physx-stage14-vehicles.md § 4 (S14a–g).
- vehicles58 SAM targets (2026-11-21; `deployable/sam/targets.rs`, `rsf_vehicle::balloon`), det capture
  `data/scenarios/sam-targets.txt` → `data/vectors/server/sam-targets`:
  - HotAirBalloon: `!Protected && IsFullyInflated (Reserved2) && (staticRespawn || !safe)`; the lift
    force wakes it every step while inflated. FixedUpdate's inflation (+/− dt/10, Reserved1/2, the
    NetworkUpdate) and Save/Load of inflationAmount/sinceLastBlast are ported. Fuel burn fixed: vanilla's
    `FlagsUpdateScope.Set` writes flags at once (decomp), so an On cleared for no fuel/waterlogged stops
    that step's burn; ours burned on the pre-scope On (no waterlogged capture yet).
  - Parachute (`vehicle/parachute.rs`): `mountTime > 1 && !safe`. PlayerMounted (mountTime stamp,
    startHeight, distanceTravelled = 0) and PlayerServerInput (distance walk from the never-reset
    lastPosition, water dismount, past DeployAnimationLength lerpedInput + R1–R4, the rider's
    PlayHeavyLandingAnimation) ported, vectors pass. Not modelled: the mount's body velocity,
    ColliderAnimator floats, OnCollisionEnter (`collisionDeath` read as its default: ours never
    collides a parachute). The collision-death check can follow on `distanceTravelled`.
  - Drone: uncontrolled → false (ported). Controlled is unknown → not a target: only CCTV_RC is
    controllable in ours (`cctv_view::find`), and `isGrounded` is a SweepTest of the flown body (force
    sim, S14). Vanilla never reaches Drone.IsValidSAMTarget uncontrolled: IsVisible fails from both
    eyes (probed, out/veh58/dbg), so there is no vector for it.
  - Open: raisedBounds/collapsedBounds swap; tap scenario `SetFlag` is gone in 26139947 (`SetFlagLocal`).
  - Open (next; npc62 landed in batch 190): `vehicle/engine/train_car.rs:61` and `:90` direct
    schedules → the shared KillMessage route (`BaseNetworkable.KillMessage`; don't spell the name).
- vehicles62 (2026-11-21; branch fix-vehicles62, on fix-vehicles61 c4c7f47a):
  - Timer families, one commit each, on `invoke_lockstep` under vanilla names: HandleAdminBonus
    (after the modules, tiers 1..3), ClearRecentDriver, CheckInvalidBoat/ActualDeath, SiegeExplode,
    MountedWeapon b__124_0. New ports: MotorRowboat.OnDied/EnterCorpseState (`boat_load::on_died`
    from `melee::on_died`: Broken, BaseVehicle.DismountAllPlayers after 10 s, ActualDeath 300 s;
    BoatDecay skips Broken) and MountedWeapon b__124_1 (`update_client`: SyncVar 0 Snapshot, time on
    ours' sim clock, angles = GetZeroInWorldAngles).
  - Det A/B: scenario `data/scenarios/vehicle-timers.txt`, vanilla recaptured post-npc65
    `out/veh61/vvt2` (clone 26139947-veh61, port 29480), ours `out/veh61/vt62a`; scripts scratchpad
    `veh62/ours-det.sh` + `invcmp.py` (method/sender/due/order). Every family row equal on due and
    order; senders map 1:1 at +78 (ours' scenario ids are 78 lower; boot ids already 3 lower: ours'
    detfill boots fresh, vanilla loads the save, so the boot boat's PostServerLoad CheckInvalidBoat
    has no ours row). Regress 10 vehicle entries: 10 pass (samdip2 1/25).
  - Coordinator rework (same branch): the four invalid Vector-Skip trailers (9f997764, 1d323d42)
    stay in history (no amend); the vectors now exist: `data/vector-probes/server/vehicle-timers.toml`,
    capture `out/veh61/vvt5` (tap-bin master 48396cc2). OnDied/EnterCorpseState/GetZeroInWorldAngles/
    TurretAngleToWorldAngle pass (OnDied vvt5#4 known V4); DismountAllPlayers see Open below.
    Needed: `_flipPitch` and `repair.enabled` fields, the bench skipping PostServerLoad
    (`LoadAwake`: a dying boat was made Broken before OnDied), the scenario's rowboat moved off a
    World rock (ours' SeatClippedWorld dismounted at f66, vanilla's boat slid off and kept the rider).
  - `+rsf.save` A/B (ours `out/veh61/vt62f` vs vvt5): every family row equal on due and order;
    senders +2 everywhere. `replay spawndiff`: the 2 start at boot, f-1 id 3549 burlap.gloves
    (PlayerInventoryProperties.GiveToPlayer) that ours takes at 3706 — boot fill, not vehicles.
  - samdip: `body_pins::next_fixed_step` used the packets' clock (`frames::vanilla_now`, ~21.9 ms
    off Time.time in samdip2) for the fixed grid; now SimTime. samdip2 1/25 → 0/25, 0 causes;
    vehicles-samdip removed (samdip2 replaces it). `replay actions` (REPLAY.md § Actions) on
    `out/veh61/reg62h-samdip2`: hits land within ±4 ms (one ~3.9 ms server frame) of vanilla's
    except 4 that land one fixed step (56-62 ms) late. Those follow ours' launches being 15-30 ms
    late (`tube_launch`), the lag growing over a volley (+3.5, +7.3, +8.8, +10.5 ms); a launch that
    misses vanilla's step hits a step later. Not the WeaponTick reschedule: porting DoTick's
    `reschedule` into `sam::schedule::update` changed nothing (byte-identical `replay actions`), reverted.
    Next: trace WeaponTick's dues and `lockOnTime` per volley on both sides.
  - Balloon bounds: truth already has `collapsedBounds`/`raisedBounds` in entities.json (the old
    line here was wrong).
  - Open, DismountAllPlayers vectors (vvt5 #6, #7): #6 is the PT boat mid-Kill (the probe writes
    no save or prefabID for a dying entity). #7 (the rowboat) skips on `parentBone` of the world
    RHIB scientists' guns: an NPC's restored held entity keeps its parent only in `Restored`, which
    the `parentBone` field (watch/entity.rs) does not read. With that read added locally #7 runs and
    fails on the rider: modelState.flags vanilla 4 ours 516 and the dismount point, vanilla
    (-120.395, 0.264, -250.122) vs ours (-120.055, 0.400, -248.975); next is `dismount_pos` on a
    Broken boat. The flags are `save_player::update_model_state` not porting UpdateModelState's
    `ms.mounted = isMounted`. That port fixes #7's flags but fails 25 other vectors
    (gf31-position-tick ×14, SamSite.WeaponTick ×11: vanilla 516, ours 4) whose riders the bench
    does not seat (V4: HandleMountedOnLoad), so it waits for V4. The `Restored` read also turns
    cap-cargo-crane#8503/#8516 (HarborCraneContainerPickup.CheckMoveQueue) from skip to an
    unexplained fail. Neither change is committed.
- vehicles61 (2026-11-21; branch fix-vehicles61, on fix-vehicles60):
  - SAM scan sleep (23385fa0): VehicleSleepTap also writes `state:"scan"` rows from a
    PlayerHelicopter.IsValidSAMTarget prefix (tt = Time.time); `track_pins::tapped_sleeping` takes the
    scan row within 0.02 s first. veh61 r1: ours' 8 IsValidSAMTarget = vanilla's 8 scan reads (incl. the
    asleep one). Rows were needed: the flip stamp cannot tell which side of a scan a flip fell on.
  - Rocket fixed-step phase (5f975896): `body_pins::next_fixed_step` in a frame-clocked window = next point
    of `Time.fixedTime`'s grid in vanilla Time.time. Phase differs per boot (0.03125 one boot, 0 the next),
    so new tap `FixedGridTap.cs` records fixedTime at each rsf.mark (`clock_ticks.fixed`, key "0", `dt` bits;
    pins.toml [none]). r3 fire→hit ours 0.059/0.004/0.033 vs vanilla 0.065/0.007/0.046. Old captures unchanged.
  - Regress: new `vehicles-samdip2` (out/botfarm/veh61/r3) 1/25. Do NOT touch `vehicles-samdip` until
    fix-vehicles60 (batch 209) lands, then replace it with samdip2 in one branch commit (out/regress is
    shared: a re-pin overwrites the gate's store; store hashes are blake3).
  - OPEN, samdip residual: always the rpc_wantsdismount action (r1 #23, r2 #24, r3 #25). After it vanilla's bot
    gets tube_launch but no rocket_sam destroy/explosion/client_setjustattacked; ours sends them. Rockets
    hit the tree 7293 in front of the SAM on both sides (vanilla ProcessHit probe). Next: who subscribes to the
    rocket after a dismount (network group / ForcePositionTo) — probe ServerProjectile spawn + Kill sends.
  - Probe files: out/veh61/probes-rocket.toml (ProcessHit, FireProjectile, IsValidSAMTarget); script
    scratchpad veh61/sleeprows.py (scan/flip rows by tt), veh61/ours-det.sh (det A/B, port 29474).
  - NEXT, timer families: WIP patch `out/veh61/families-wip.patch` (AdminBonus incl. `after_preset` order +
    tier 1..3 guard, ClearRecentDriver, CheckInvalidBoat/ActualDeath, SiegeExplode, AttachWeapons) — not
    built. Scenario `out/veh61/vehicle-timers.txt` → data/scenarios/. Vanilla det captured: out/veh61/vvt1
    (clone 26139947-veh61, kept for the A/B; delete when done). Vanilla rows (det-invokereg): HandleAdminBonus
    f32 0 (after the modules); AttackHelicopterTurret.RefreshGunState 0/0.25/0.05; MountedWeapon
    `<ServerInit>b__124_0` 0.5 AND `b__124_1` 1 (UpdateClient force: unported) + SendGlobalNetworkUpdate 0;
    MountedWeaponSeat `<InitShared>b__9_0` 0.05; AiMountedWeaponController.UpdateLoop 0/0.05;
    ClearRecentDriver 3 at f80; ActuallyExplode 6.861 at f96; rowboat death: BaseVehicle.DismountAllPlayers 10
    + MotorRowboat.ActualDeath 300 (MotorRowboat.OnDied/EnterCorpseState: not ported in ours); boot load
    CheckInvalidBoat 1. HeliTurretRefresh/TrainSignalRefresh are already on the handler under lockstep.
- vehicles60 (2026-11-21; branch fix-vehicles60):
  - train_car KillMessage (40cf2808): both sites route `invoke_lockstep::invoke(.., Invoke::KillMessage, 0.0)`
    (vanilla name `BaseNetworkable.KillMessage`, npc62). Det `data/scenarios/train-kill.txt`: dues equal.
    Boot-fill tunnel workcarts spawn at boot in ours vs ~64 s in vanilla: handed to events1, not ours.
  - `veh_sleep` clock (`tools/tap/src/VehicleSleepTap.cs`; pins.toml `clock_ticks.veh_sleep`): each
    `prevSleeping` flip in BaseVehicle.VehicleFixedUpdate, mounted or not, stamped at its physics step
    (`tt` = Time.time − fixedDeltaTime), plus every vehicle at rsf.mark (`state:"mark"`).
    `track_pins::tapped_sleeping` reads it; `sam/targets.rs` body_awake takes it before Reserved7/Engine/pinned_wake.
  - SamSite.TargetScan jitter pinned (`sam/schedule.rs`: `rand::jitter::pinned`, ours' draw as fallback).
    r7 before: first scan 5.151/5.150, then drift +0.28..+0.87 s; WeaponTick 63/67, TargetScan 12/12.
    The first-due seed (`seed_restored`) stays: without it r8 is 0.43 seeded vs a +1 s fallback.
  - Regress vehicles-samdip re-pinned on r9 (2/25; was 6/26). The leftover is one SAM (24060) at scan
    wall 17.32 / tt 35.5132: vanilla's IsValidSAMTarget is false, but ours fires from 18.17.
  - OPEN, stamp phase: heli 24062 flips every 0.0625 s around that scan. With the −fixedDeltaTime stamp
    the latest row is awake (vanilla says asleep); with the raw stamp it reads asleep. r8 (raw stamp)
    had the opposite case at tt 151.7298 (row +0.0202 after the scan), which is why the stamp was shifted.
    One-step flip jitter makes either stamp wrong somewhere. Fix: tap IsSleeping at the scan itself
    (SamSite.TargetScan/IsValidSAMTarget prefix) or at the step, instead of inferring the phase.
  - NEXT, the timer families: move the vehicle/ timers still on ours' clock onto `invoke_lockstep` under
    vanilla method names: AdminBonus, AttachWeapons, BoatActualDeath, CheckInvalidBoat,
    ClearRecentDriver, HeliTurretRefresh, SiegeExplode, TrainSignalRefresh. Template: npc55's
    removal-timers det A/B (`data/scenarios/removal-timers.txt`, out/npc55/vrt1 vs rt1; compare
    method/sender/due/order). invoke.rs is a hot file: merge master before each family.
  - Heads-up: npc55 moves scenario::frame after the autoturret/sam update. If samdip or a det A/B
    shifts by one frame-phase after that lands, that's the cause: re-measure, don't fit.
  - Other opens: HotAirBalloon raisedBounds/collapsedBounds swap; Drone controlled/isGrounded;
    Parachute collision death; vehicle sleep falls back to Unknown (not a target) when there are no rows.
- vehicles59 pinned wake + SAM clock pin (2026-11-21):
  - Pinned helis (no Engine) keep a `BodySleep` in `Track.4`; `engine/pinned_wake.rs` runs the
    Engine path's `rsf_vehicle::heli::wake_step` from the On flag, the rider's DUCK, `heli_grounded`,
    the pose's lift and the handbrake. `track_pins::body_sleeping` reads Reserved7 for a Track
    without StationaryPins.
  - `sam` clock (`tools/tap/src/SamClockTap.cs`, `clocks/pins.rs`, pins.toml `clock_ticks.sam`):
    each SamSite.TargetScan run. `sam/schedule.rs` `seed_restored`: on a recorded window, each SAM
    the start save restored takes its first due from the rows (first `tt` after LoadedAt); repeats
    are ours' draws; no rows → ours' +1 s. SAMs now scan and fire on window replays (the
    `replaying()` skip is gone); no pin spawns SAM rockets, so ours' FireProjectile is the only one.
  - Regress `vehicles-samdip` (repro `data/repro/sam-dip.txt`, own vanilla `BOTFARM_REPRO_RUN=veh59`,
    clone 26139947-veh47v, port 28790): restored SAM (13 rows) + spawned SAM (12) vs a fueled
    minicopter. 6/26 differ. randdiff: TargetScan 25/25; WeaponTick vanilla 145, ours 91. The rows
    are the idle-mounted body's sleep: vanilla's stayed awake (probes: valid on all but 2 scans),
    ours' is Unknown under a rider, and runs differ (r3 quiet, r4 firing) — PhysX contact.
  - Repro gotchas: `fuel <heli> <itemid> [n]` (RPC_OpenFuel; `fill`'s RPC_OpenLoot opens nothing on
    it); ours ignores rsf.* console from a player; `god`, or the volley's splash kills the bot.
  - Next (fix-vehicles60, main): tap Rigidbody.IsSleeping transitions for vehicles (on change,
    mounted or not) → BodySleep on window replays; recapture sam-dip, check the 6 rows.
- vehicles54 SAM gap (a) (2026-11-20; `deployable/sam/targets.rs` body_awake, `track_pins::body_sleeping`):
  PlayerHelicopter.IsValidSAMTarget ported. Kinematic = Protected flag; sleep = the body's
  StationaryPins, else Reserved7 while riderless; unpinned or ridden → None (not a target, never
  guessed). Unvalidated on ours: SAM invokes don't run on non-lockstep replays (`sam/schedule.rs`
  `replaying()`). Vanilla repro `data/repro/sam-heli.txt` + `data/probes-sam.toml` (r2/r3: ret true at
  523.8, then 4 FireProjectile). Needs a lockstep det capture or a bench rigidbody-sleep state.
  Open: HotAirBalloon IsFullyInflated, Parachute, Drone. Tap fix: Gen2PhaseTap `checks` written as
  uint (a negative int broke replay's rand.jsonl parse; npc line's tap).
- vehicles53 carshove regress (2026-11-20; `data/regress/vehicles5-carshove.toml`, repro
  `data/repro/car-shove-player.txt`): the heli overlap shoves car 31373 forwards (GetSpeed +2.8..9.5)
  into 29133. With the speed pin ours' PlayerHurtFrontTrigger hits it (11.14) as vanilla's does; with
  GetSpeed stripped from probe.jsonl it doesn't (state≠ 81 vs 83: previousLife totalDamageTaken /
  totalHealing). The shove direction varies per run (r6 backwards, r7 turned car also backwards).
- vehicles52 PlayerHelicopter.Save (2026-11-20; `vehicle/engine/heli_save.rs`): `miniCopter.fuelStorageID`
  (engine tank, else the parented fuel storage, else the loaded id) and `fuelFraction`
  (CalculateFuelFraction over truth `fuelGaugeMax`; no built tank: the loaded value). Pitch/roll/yaw
  save 0 (riderless; TODO: PilotInput / SetDefaultInputState). V10 now only the bench's unlinkable
  mid-spawn fuel child.
- vehicles51 GetSpeed pin (2026-11-20; `vehicle/track_pins.rs` SpeedPins, tools/replay `vehicle_speeds.rs`):
  - Default probe (data/probes.toml): `GroundVehicle.GetSpeed` `within` `BaseVehicle.VehicleFixedUpdate`
    with the new tap key `changes = true` (writes a ret only when it differs from that entity's last;
    cleared at every rsf.mark). The replay holds the last value per uid → `vehicle_tracks[].speeds`;
    `hurt::speed` reads it, else the track velocity.
  - Size: every step was 49 KB/s (21% of probe.jsonl, 27 vehicles); change-only is 8 KB/s (r3: 161 KB
    of 4.1 MB over 20 s).
  - Checked: repro car-shove r4 reads vanilla's jitter (31812: pinned -0.11..0.07 vs track
    0.003..0.009). A/B with no speeds is state-equal in r3/r4: neither window shoves a player.
    deaths2-carrepel-s31's capture predates the probe, so the pin only helps new captures.
- vehicles50 flares (2026-11-20; `vehicle/engine/heli_flares.rs`, `loot/add_item.rs`):
  - Ported: HelicopterFlares (RefillFlares, OnItemAddedOrRemoved as a per-frame uid poll, Load,
    FindFlareAmmo, CanBeLooted, `HasFlares` network-only sync var 0), PlayerHelicopterWithFlares
    (OnChildAdded, GetFlares, Save's `helicopterFlares.flareStorageID`), AddStartingFlares (in
    SpawnVehicle), ItemContainer.AddItem (LimitStack). The minicopter and scrap heli carry it (the
    attack heli's flares are its rocket pod's).
  - Checks: vehicles-flares vectors (`rsf.call fl RefillFlares` twice): all pass but V6 (refill ids)
    and V10 (PlayerHelicopter.Save unported: `miniCopter.fuelStorageID`, fuelFraction, input).
  - Batch 146 miss (fixed): `instance()`'s `try_query::<HasFlares>()?` returned None while no flare
    storage existed, skipping the Restored `flareStorageID` (PlayerHelicopterWithFlares.Load): 11
    server-vehicles-base fails (Minicopter#3637 saved `helicopterFlares {}`).
  - TODO: TryFireFlare / LaunchFlare / HeliPilotFlare (the pilot's FIRE_SECONDARY), FlareFireFailed,
    DoServerDestroy's DropItems, AdminFixUp's refill, PlayerHelicopter.Save (V10).
- vehicles49 comfort (2026-11-20; `metabolism/environment.rs`, `vehicle/comfort.rs`):
  - `BasePlayer.currentComfort` = max(seat `GetComfort`, best `TriggerComfort`) + the `Comfort`
    modifier (a fish pie's tea: 1.0 for 1200 s). deaths2-carrepel-s31: 35846's natural regen from
    30.07 (vanilla heals 14.4 hp before the car; ours now 15.6: one more tick, see (a)).
  - GetComfort vectors: Vector-Skip (only `RunMetabolism`'s `IsConnected` branch reaches it; det
    scenario players have no connection).
  - carrepel (a), open: vanilla's car front/rear trigger hits 35846 and kills 33979 at 59.737 (the
    attack heli debris shoves the car: `GetSpeed` > 1 for one step). The pinned poses barely move
    (cm), so ours' `GetSpeed` stays ~0 and the speed-gated trigger never turns on. PhysX boundary:
    needs a pinned per-step speed or hurt amount (`hurt_enters` lets the enter through, not the
    trigger's activation or the |speed| damage scale).
- vehicles48 openvending (2026-11-20; `npc/shopkeeper.rs`, `deployable/display/vending_invisible.rs`):
  - Ported: InvisibleVendingMachine (SetAttachedNPC, Load's keeper, PlayerOpenLoot, PlayerStoppedLooting,
    CompletePendingOrder, NotifyShopkeeper, KeeperLookAt, CanBeLooted), NPCShopKeeper (NotifyEvent,
    GetVendingMachine), OnConversationAction `openvending`. Shopkeeper aim keeps vanilla's eyes identity
    products (-0 → +0).
  - Checks: vehicles-vendor3 vectors (`rsf.call pa EndLooting`): all pass but SetAttachedNPC (V7).
  - TODO: Greeting, buyEffect, victory gesture.
- vehicles47 boat vendor (2026-11-20; `npc/talking/`, `vehicle/spawner/`, `entity/broadcast.rs`):
  - Ported: NPCTalking's conversation RPCs (begin both overloads, end, response pressed), graph
    walk, conditions (HasHealth, HasScrap, ProviderBusy, ConVar, IsNPCInDeepSea,
    VehiclePadRepaired), OnConversationAction's scrap payment + broadcast; VehicleVendor
    (spawner link, UpdateFlags, IsPadUsable); VehicleSpawner (OnEntityMessage, SpawnVehicle,
    cleanup / nudge, occupancy, starting fuel); BaseEntity.BroadcastEntityMessage (spawner
    receiver only). Generic parts (any NPCTalking): `npc::talking` minus `provider`.
  - Checks: vehicles-vendor + vehicles-vendor2 vectors (rsf.talk scenarios, real conversation
    RPCs; vendor2 = ServerInit links, EndActiveConversation on sleep/death): all pass but known.txt
    V5 (bench drops colliders: pad occupancy, broadcast), V6 (net-id counter), V7 (boot save
    clock), V8 (EntityRef<T> unrecorded), V9 (bench disk-loads a live sleeper: load fall + LifeStoryStart); skips:
    GetFirstSpeechNodeFrom / ConversationCondition.Passes (provider arg unrecorded),
    SpawnVehicle (`&SpawnerDef` signature), BroadcastEntityMessage (Speargun field; H4 behind it).
    `task vendor:world` 170/171: dump 0 (f105) lacks the boat's Reserved7/9, physics pinned only
    from the first dump on (the rowboat is tagged at f104, after its spawn).
  - TODO: AddStartingFlares (blocked: HelicopterFlares / RefillFlares unported), HorseSpawner respawn,
    mission branches (`_activeMissionIndex` held -1), other NPCTalking providers (`provider::PORTED`; the rest are mission providers),
    NudgeTrigger membership (`spawner/area.rs` in_trigger is a point-in-OBB approximation),
    BroadcastEntityMessage's other receivers.
  - Harness bits: `#[port(ent = None)]` Entity params resolve at entry so `+rsf.trace` keeps `ent`
    null (vanilla's for a non-entity `this`); `RSF_VECTORS_TRUTH`; property-convar backing fields
    (`ConVar.Time._missiontimerscale`) set through the property's convar; rsf-vectors `run_all`
    arms callees per capture run (`src` before `#`), not across all vectors (vendor2's new probes
    had broken vendor's callee lists).

- vehicles47 rider pose (2026-11-20; `vehicle/rider_pose.rs`, `entity/bounds_eyes.rs`):
  - Parent seats (truth `mountSyncType`, not names: turret seats, PT boat, RHIB driver, rowboat
    seats, tugboat; ParentAIOnly = steering wheel, SledSeatRear, StandingMounted50Cal for NPCs).
    Scrap-heli/minicopter pilots and horses are RepositionPerFrame. Wire now as vanilla (decoder:
    scratch `riderwire.py`, own-player Entities rows): mount = immediate send parented at the
    seat-local stand pose, then local 0; dismount = an unparented still-mounted send first; the
    rider sits at the seat origin, no position sends while parented. inv5-beartrap 50cal and
    helispawn rowboat passenger match vanilla's rows exactly (pose, rot, unparent pos).
  - MountPlayer's OverrideViewAngles (anchor rotation) ported; bone-hung seats (horse saddle,
    bike) skipped: ours doesn't animate the bone (vanilla horse: anchor = horse yaw + 8.17,
    upright; ours' static frame gives roll 270). Same root cause as known.txt V3.
  - EyePositionForPlayer feeds eyes.position / worldMountedPosition (vectors vehicles-eyes),
    except bone-hung seats (Parented bone != 0): those keep the old eye. Batch 110 found it:
    alloweditems-crateuid-s7 #115 — craneoperator hangs on bone 3042214834; ours' unposed
    frame put the eye > 3 m from the crane's fuel_storage, so PlayerLoot.Check cleared the
    loot silently and the kill's LootableDoesntExist toast + updateloot went missing. Open: the AttackHeliGunnerSeat/BasicCar overrides; HandleMountedOnLoad on a disk load
    (known.txt V4: a Parent rider's disk save lacks ParentInfo; the loader would need to rebuild
    seat-local players). Live snapshots restore the rider from basePlayer.mounted.
  - phase-terrainslice-s1 (accepted): acquaintance weight caps at 60 (+2 per sighting), so 30
    sightings per pair, each a mugshot chance. Vanilla's B (23131) can't see C (24086) on the
    50cal seat 24221 for 2 s (vanilla +22.37: all 3 IsVisibleSpecificLayers rays, B's eye to
    C's centre/position/eye, false on mask 1218519041); ours sees it, caps early and loses
    the last sightings' mugshots (anchor pose: 1 of 2 seen, 1 missing; seat origin: 2 of 2,
    2 missing). The blocking collider: § Physics gaps.
    Trace: scratch `contacts-trace.toml` (SetRelationship, UpdateAcquaintancesFor,
    IsPlayerVisibleToUs, SetRelationship.WantsMugshot) via `RSF_REGRESS_SERVER=+rsf.trace`.

- vehicles47 (branch fix-vehicles47 = fix-vehicles46 + master + per-frame group invoke):
  - Goal 0 cause: the group-invoke pin's wave losses (out/merge-wave/20261119-182153). Ours ran
    `update_network_groups` (the `UpdateNetworkGroup` invoke) in the 16 Hz Network pass, so every
    group invoke fired up to 62 ms late (proj2 tap: teleport + 5.003–5.005 s vanilla, + 5.05 ours).
    With the pin, proj2's pinned fire landed at 1.110 (vanilla 1.057); ours' next schedule
    (1.17 → 6.17) then ran after the 6.123 teleport, vanilla's (≤ 1.12 → ≤ 6.12) before it, so
    the whole own-GroupChange chain forked (+10 differ). Fix: the invoke runs per frame in the
    Inbound late-invoke slot (schedule/mod.rs, with `group_pins::seed`). The same move was a trade
    in vehicles40 (below); with the pin it is not. Own GroupChange series now match vanilla's tap
    to ≤ 7 ms (proj2 10/11, shapes 7/8, turret-flap 18/19; scratch tools veh47/gc.sh, ent.sh).
  - Scores vs master 64f62eab: deaths4 99→87, proj2 31→29, shapes 57→39, turret-flap 96→95,
    itemphys 78→66, combat3-groundwatch 66→53, turret-hostile 48→40, siege-wire 89→88,
    combat4-hurtparent 43→37, deaths2-carrepel 90→88, s38-invalidpos 40→39, inv3-lifestory
    30→26, woundroll 29→27, ramupdate 133→115, ramleave 25→23; msgs-holster, clocks3 =.
    On master a2ccf693's tomls deaths4 = 69 PASS (its bandage destroy at conn 17 #26: ours'
    player is a fresh entity at join, so the pinned 64.150 switch takes it straight to vanilla's
    66.054 group). Accepted (trailers): shapes and turret-flap (first-cause renames:
    the destroys now match, decal entry/exit noise surfaces; turret-flap's later rows are
    pinned `LookupEffect` order), antihack3-utf8tp (33 = 33; own switch Ready+5 ms, vanilla
    +10, base +12; ours' 2 other GroupChanges at +8 ms are vanilla's +117 ms), hurt-fire +1
    (own switch Ready+349 ms, vanilla +357, base +403; vanilla's re-spawns after it missing).
  - Wave 20261119-211405 (batch 63): 17 entries +1..+2 or cause back (hackcrate-hackprogress
    26→38). Every entity's GroupChange series vs the tap warped onto the pins' clock (scratch
    veh47/groups.py, master 42b9a87e vs ef14af9e): ≤20 ms matches up in all 17, ours−vanilla
    median ≈0 ms (master +0.4…+19). hackcrate-hackprogress: player 34903's 30.085 fire precedes
    the 30.0854 teleport by 0.6 ms; vanilla ran both in one frame (messages first, 30.091 send),
    and the capture has no frame stamps or `tt` records to place vanilla's frames. metab: the
    pinned 88.578 switch of 24000 is vanilla's time, the group differs (ours' join kicked
    "Invalid Packet: Client Ready", pre-existing). All 17 accepted, per-entry trailers. Pose work
    parked: out/veh47/poses-wip.patch + step_stamps.rs.wip (built, not measured).
  - Tools: `replay firstdiv` A/B named only "wire order" (no RPC/entity detail); report.txt action
    diffs + capture GroupChange decoding (scratch gc.sh/ent.sh: per-entity GroupChange series)
    answered it. Missing: a `replay groups <dir> --ent N` (own GroupChange series both sides on
    the pins' clock; the tap's warp makes wall stamps ≠ pins' clock, hurt-fire 0.94 s).
  - Goal 1, per-reader pose stamps: measured, NOT landed (negative result). Pins carry each
    pose's physics step (`step` = ours' grid point at/after vanilla's k/16, ≤ `t`); a track
    applies poses by `step` and sends by `t`. p1 = physics in `vehicle::frame` (late), p2 =
    physics before messages (`hurt::frame` → physics → messages), master's `STEP_STAMP_LAG` and
    `GunTicks` case dropped. 16 guards vs master 81bcd7d0, fresh: 14 identical (incl. the
    targets turret-hostile-s7, clocks3-loot-s30: same action diffs), social2-lootcountdowns
    probes 281 → 284 (gun 37120's RotateBallista from seq 203: its pinned ticks aim along the
    stamped pose, vehicles45's case again), phase-terrainslice 51 → 55 (crane 25222's
    `Entities` snapshot steps lost every third at 53.589/53.964/54.339, position sends 4 ms
    later = master's lag gone). p1 and p2 score the same. So the Update-reader premise is wrong
    for the gun, and none of the target diffs exists on master any more (0f46984c's 31547 was
    exact stamps without the lag). Patch: out/veh47/poses-wip-p2.patch. Don't retry without a
    target diff present on master.
  - Tools: ab.sh (fresh A/B, copied run dirs), groups.py `--type EntityPosition` (wire stamps vs
    tap: unchanged ≤20 ms), `replay probes --fn` on both probe.jsonl, raw `Entities` grep by
    uid varint. Missing: a report line naming which entity an `update(target)` diff is.
  - Goal 2, porting (`task port:queue -- vehicles --ready`, callees first). Checkpoint 1
    (5bee56c7): `vehicle/base_vehicle.rs` holds BaseVehicle's own state ports; each replaced
    ours' copies (see the commit). Behaviour changes: AnyMounted reads `InUse` (horse
    UpdateClients, engine env, track_pins); GetDriver walks a car's module seats; hurt triggers'
    initiator is GetPlayerDamageInitiator (driver, else the oldest of `recentDrivers`, cleared
    by a 3 s late invoke per dismount); HasEntityInParents follows a player's TriggerParent
    (shore drift). 20 vehicle entries PASS unchanged; vectors 527/0.
  - Checkpoint 2: vanilla vectors for the checkpoint-1 tags (`data/vector-probes/server/
    vehicles-base.toml`, scenario vehicles on the det clone; recipe at § Probe recipe). Server
    vectors had all skipped as "no truth" on master: the bench's default colliders path was
    crate-dir relative under `cargo test` (fixed in `vector/mod.rs`). Results: AnyMounted,
    IsFlipped, IsMoving, IsStationary, OnlyOwnerAccessible, GetLocalVelocityServer,
    get_IsOnAVehicle, get_Vehicle, VehicleParent pass. 5 fails are save round-trips, not the call
    (known.txt: TrainCar load re-places the train/track time; RidableHorse.EquipmentUpdate not
    ported, so storage capacity stays 48). Skips: the probe can't set `childVehicles`,
    `recentDrivers`, `childMountableHandleDismountPoints` or `timeSinceLastPush` (GetDriver,
    HasMountPoints, PlayerDismounted, ClearRecentDriver, GetPlayerDamageInitiator,
    GetDismountPosition, get_RecentlyPushed); GetSocket/GetNumSocketsTaken take truth data, not
    an entity (no invoker); HasEntityInParents is reached by no scenario.
  - Oil-rig RHIBs (routed): the decision layer is already ported (`spawn_group/boat_ai/`, used
    by `spawn_group/boat.rs` for oil-rig groups and by deep-sea). They stand still because
    MotorRowboat's thrust acts on a buoyant rigid body (S14f, research/physx-stage14-vehicles.md);
    ours' stuck timer then reverses where vanilla drives on. No further port without the body;
    npc:world pins hull poses instead (VEHICLES.md § Not ported).
  - RidableHorse.EquipmentUpdate (`vehicle/horse_inventory.rs`, ServerInit's last step):
    storage capacity from `ItemModAnimalEquipment` (`truth::horse::AnimalEquipment`), wearable
    flags; a loaded horse's storage loads at 0 as LoadContainer does. Protections, speed mod
    and the OnInventoryDirty caller not ported. Vectors: #777/#780 pass; AnyMounted #2/#5 are
    snapshots taken inside ServerInit (storage still 48), known.txt. 20 horse-world entries PASS
    (vehicles2-horseupdate better).
  - RidableHorse.SERVER_OpenLoot (`vehicle/horse_loot.rs`): CanOpenStorage, the equipment or
    storage container in UpdateLoot, MoveItem out (`loot::component_take`, shared with corpses)
    → OnInventoryDirty → EquipmentUpdate. Not ported: moving items into the horse. RPC ports
    reading a body take `vector::RpcRead` (named `rpc`) so the harness can invoke them.
    Vectors: `data/scenarios/horse-loot.txt` (tap `rsf.horsegive/horsetake/horseloot`), probes
    `server/horse-loot.toml`: OpenLoot 2/2, CanOpenStorage 3/4, EquipmentUpdate 4/6,
    OnInventoryDirty 4/6, PlayerIsMounted 1/2; the fails are bench artifacts in known.txt (the
    bench's load runs ServerInit's EquipmentUpdate; a save's `mounted` isn't restored).
    social2-poi-s38 #30 needs gatherfarm30's flip (horse 11755 mapped) to check on the wire.
  - Owner entry (`vehicle/owner.rs`, `base_vehicle::owner`): `OwnerEntry` = creatorEntity,
    safe area, spawnTime; SetupOwner (OwnerID → the disk record's ownerInfo), ClearOwnerEntry,
    the VehicleFixedUpdate safe-area clear, PostServerLoad's clear (skipped on live snapshots:
    replays and the vector bench). MountEligable with the MotorRowboat / TrainCar /
    BaseModularVehicle / ModularCar overrides as vanilla's nesting (`owner::mount_eligable`
    dispatches; WantsMount asks it for every vehicle). GetIdealMountPoint's owner rules
    (`mount_anchor::ideal_seat`). HasMountPoints no longer recurses (vanilla enumerates
    `allMountPoints`); loot.rs's duplicate GetDriver port now delegates. No `VehicleSpawner` yet,
    so in play nothing sets an owner.
  - Vectors: `data/scenarios/vehicles-owner.txt` (SetupOwner via `rsf.call`, stranger / owner /
    cleared mounts on a mini, car and rowboat, a 1 m safe area) → `server/vehicles-owner`: all
    pass but ClearOwnerEntry ×4 (skip: the creator player is not in its probe graph).
    `server/vehicles-load` (boot): PostServerLoad skips on unported state
    (`_transferProtectionRemaining` …), its ClearOwnerEntry 14/14. vehicles-base recaptured
    post-harness3 (`ret` compared): new known.txt groups V1 (get_Vehicle / get_IsOnAVehicle:
    module built without its car) and V2 (GetLocalVelocityServer: no rigidbody velocity in the
    probe); the TrainCar entries renumbered. Vector Fields for the mountable clip constants and
    `childVehicles` (`vehicle/clip_vector.rs`) turned the HasMountPoints / MountEligable skips
    into runs.
  - Vector Fields `_mounted` (`vehicle/mount_vector.rs`: seats the rider without MountPlayer),
    `recentDrivers`, `timeSinceLastPush` (absent = 0, as vanilla's TimeSince), `creationFrame`
    (`vector/fields.rs`), and the shared `vector::net_entity`. GetDriver, ClearRecentDriver and
    RecentlyPushed now run; known.txt V3 = a rider's seat-local save rotation (ours keeps riders
    unparented). PlayerDismounted still skips on `mountSyncType`. RPC_WantsPush now refuses an
    owner-locked vehicle to anyone but its creator.
  - Next (main, 2026-11-20): the vehicle-vendor path end to end. NPCTalking conversation RPCs
    (generic conversation state + action dispatch, reusable by other vendors), VehicleVendor,
    VehicleSpawner, scrap payment; ConversationData via a tools/truth dump staged under
    out/truth-stage/vehicles47/; vectors from a tap scenario that drives the conversation RPCs.
    Later: ModularCar.DoDecayDamage, BaseModularVehicle.get_IsEditableNow (lift),
    BaseMountable.AttemptDismount / DoServerDestroy, TrainCar wheel positions.

- vehicles46 (branch = master + group-invoke pin; pose work on `wip-veh46-poses`, not merged):
  - Group-subscription gap (itemphys-poses-s40, conn 3 joins as 37568 at +4.99 s; vanilla
    sends its SetJustAttacked and belt/wear `UpdatedItemContainer`s to conn 3 only, ours also
    to 1 and 2). Not occlusion: same group 272827664 both sides, `ClientRPC(NetworkGroup)` is
    plain `net.group.subscribers`, the 22-destroy occlusion hide to conn 1 matches. Cause:
    vanilla's 37667 and 45529 change group at +4.52 s, under 5 s after their join, so the
    `TryScheduleUpdateNetworkGroup` invoke predates the window; the save keeps no invokes and
    ours starts it at the first move (+5.46 s, 45529 > +7 s). Fix: tools/replay
    `group_invokes.rs` pins `[join, run]` per user (first own GroupChange after FinishLoading,
    no respawn/teleport command, StartLoading or mount RPC before it, < 5 s after Ready);
    `entity::group_pins::seed` queues it from the join. Gotchas: seeding before the session's
    join (an earlier session owns the player) blocked every move's schedule (turret-hostile
    48 → 57); a dead joiner's `respawn` GroupChange is direct (siege-wire 89 → 97). Both
    fixed. Scores vs master 97d4e363: itemphys 78 → 67, combat3-groundwatch 66 → 53; clocks3,
    worlditem-spoil, social2, msgs-holster, phase-terrainslice, turret-hostile, rotport,
    itemact-throw, siege-wire unchanged. Open: the brief's second case (37667's to conn 2)
    does not occur in the current run.
  - Pose-stamp mapping (measured, not landed). Vanilla steps in the first frame whose
    `Time.time` reaches k/16 (186/188 trigger/`ProcessContentsFixed` probe records on 4 windows);
    the grid on the warped clock is k/16 + the warp anchor, exact. A pose send (`BaseVehicle`:
    `InvokeRepeatingFixedTime` = `InvokeHandlerBase.LateUpdate` on `Time.fixedTime`; other
    bodies: 0.1 s invoke) carries step floor(`Time.time`(send frame)·16). The sampled
    `fixed_grid` (bodies.rs/probe_grid.rs: first record of a step) runs ~9 ms late (median,
    38 ms in turret-hostile-s7). Negative result: one pose application time can't serve all
    three readers: the trigger pass (`hurt::frame`) needs the pre-step pose (vanilla's step k
    trigger sees pose k−1; 0f46984c's exact stamps hurt 31547 a step early, 83.410 vs vanilla
    83.477); network sends/group switches need vanilla's send frame; Update readers (OnTick
    kills, Ballista gun ticks) need the post-step pose. Next attempt: split the pose per reader
    (a pre-step pose for triggers, the stamped one for the rest). f42840f8 (stamp at ours'
    grid point at/after k/16) vs the group pin alone: social2 probes 281 → 284,
    phase-terrainslice +1, itemact +1, siege-wire +1, worlditem −1. Exact grid (e746866c,
    one line) never ran without the (then buggy) group pin, so its guard scores are void;
    the 48-entry re-phase risk applies (memory). Gotcha: every wip run before 9a43ae8d
    carried the first group pin, whose turret-hostile/siege-wire losses I first blamed on poses.
  - Tools: capdiff `dump` (snapshot groups, life state), firstdiv A/B (each regression's first
    stream), `replay probes` (trigger enters). Missing: firstdiv `wire` compares packet types,
    not RPC names, and stops at each conn's join-timing difference, so per-RPC recipient
    lists took a scratch grep (veh46/uidmsgs.py); no probe of `UpdateNetworkGroup` runs that
    leave the group unchanged.
  - RHIB (goal 3, scope only): needs S14f buoyancy (research/physx-stage14-vehicles.md:
    `Buoyancy` point forces over the water level incl. waves, `CheckSleepState`), `MotorRowboat`
    thrust/correction/angular damping, and `RHIBAIController`/`BoatAI` path driving
    (BoatAI.cs, BoatAICoordination.cs) feeding it; no PhysX vehicle SDK (no wheels).

- vehicles45 (origin/master merged in; accepts: life-seconds-s2, itemact-throw-s31):
  - life-seconds-s2 33 (CooldownHack spear, #105 at 87 s): not a ServerFall bug. The window's own
    probes (22750 = ours 22736) match ours' `+rsf.trace` bit for bit: RespawnAt y 1.186356,
    ServerFall in the respawn frame (a 124 ms frame: num 0.099999905, so same Time.time),
    ApplyFallDamageFromVelocity -1.2262489, MovePosition y 1.1715589, then the tick's
    UpdateEstimatedVelocity dt 0.13049224 back to 1.186356; the other two respawn falls match too
    (22968's y 0.07012114 vs 0.07012126, a SphereCast ulp). The trial revert falls a 16 Hz step
    late, i.e. off vanilla; its 32 was luck. Accepted on that evidence.
  - itemact-throw-s31: car 38330 (spawned 969.407 into the deployables at ~695,4,-682) rises
    0.63-0.675 m per 1/16 s step: Unity's default `maxDepenetrationVelocity` (10 m/s; nothing
    sets it for cars), i.e. a depenetration push that leaves `linearVelocity` near 0. Ours reads
    the pose step (`GetSpeed` 2.35 at step pt 45.7028), turns the front trigger on, and its box
    takes 37171; from the next step the box is above his head. Vanilla entered him into some
    trigger in that step (`OnEntityEnter` 969.7778 = pt 45.7022) but never ran `IsInterested`
    on him (2 records in the window, none his), and an enter's first `OnTick` runs in its frame.
    Fix: `hurt_pins::player_may_enter`: a speed-toggled trigger takes a new player only where
    vanilla's `IsInterested` took that user within the step (pins `hurt_enters`) or the probe was
    capped (new pins `hurt_capped`). 43/582/241 → 41/582/238, 37171 unhurt; causes back =
    re-keys (unported `rpc_triggeralarm`; an item_drop now keyed by 37171's NoClip line, present
    before too). Accepted.
  - Wave 20261119-090642: combat3-groundwatch-s40 (probes≠ 2906→2918) and
    social2-lootcountdowns-s23 (281→284) moved by 654f3d5e's `STEP_STAMP_LAG`: riderless gun
    37120 on moving Ballista 37119 runs pinned `GunTicks` aimed along the owner's pose, which the
    lag applied up to 10 ms early (ClampYaw targetYaw runs: vanilla f758×5 f512×4, base the same,
    lagged f758×4). Lag 0 restored both; now tracks with `GunTicks` take poses at the stamp, the
    rest keep the lag (clocks3/worlditem/phase-terrainslice unchanged). Found by diffing ours'
    probe.jsonl Ballista records base vs merged, then a lag-0 trial build.
  - Tools: `replay probes` on the window and on ours' `trace.jsonl` answered both (ServerFall
    chain; IsInterested/OnEntityEnter); `replay watch` + pins.json `vehicle_tracks` gave the car's
    poses. Missing: `OnEntityEnter` records don't name the trigger (or its host), so which
    trigger vanilla's 37171 enter was is inferred; `firstdiv`'s window mode needs a watch.jsonl
    for values.

- vehicles44 (origin/master 49d2fc60 merged in; no accepts):
  - msgs-holster-s36 36/256 → 35/244 (master 35/255). Cause: vanilla's `GetSpeed` is
    `linearVelocity`·forward at the step's start (0 when `ModularCar.DetermineIfStationary`: pose
    unchanged since the last FixedUpdate); a spawn pop's depenetration moves the body without
    leaving that velocity, ours reads the pose step. Repro r1 (out/botfarm/veh44/r1, probe
    `GroundVehicle.GetSpeed` ret): the car pops 4.48 → 4.81 and tilts; speeds -0.41, 1.25, -0.20,
    -0.85, 0.17… while the pose steps say +0.92 m/s at step 2; rear never on, no enters. What
    popped it: the window's deployables inside its footprint (window.sav = window.end.sav there:
    SAM site 36791 at 1.5 m, confetti cannons, woodboxes, slot machine, mortar patterns; scratch
    decoder veh44/savnear.py). r26's 3-bot stack never stood at spawn time: bots join ~2.5 s
    apart and run the script on their own clocks (bot 0 spawned the car before 1/2 arrived);
    car-calf.txt now waits for them and spawns the cluster first. Not reproducible as a port
    (no rigid body), so a pin: `hurt_npc_enter_times` (every non-player `OnEntityEnter`, window-
    spawned included; tools/replay probe_hurt.rs) — a speed-toggled trigger takes a new NPC only
    in a step where vanilla entered one (`hurt_pins::npc_may_enter`). One-sided: never refuses an
    enter vanilla made. Players are not gated (no case seen).
  - Batch 37 (wave-attrib +1s on fix-vehicles39-pin): clocks3-loot-s30 / worlditem-spoil fixed
    (654f3d5e): a step's pinned poses are stamped ~6 ms after it (clocks3 heli 32037: enter
    55.2801, vanilla kill +3 ms, pose 55.2859), so ours' same-frame `OnTick` kill saw the pose
    before (attackerDistance 0.7995 vs vanilla's 0.8095: the heli's 1 cm x jitter); poses within
    `STEP_STAMP_LAG` (10 ms) now apply in a stepped frame. Also phase-terrainslice-s1 55 → 51.
    Not vehicles44: life-seconds-s2 (33, CooldownHack spear) comes from vehicles40's ServerFall
    late-invoke slot (96f6e27e): trial revert → 32/30 causes = base; first divergence player
    22736 y 1.5 cm at frame 321 (`firstdiv` A/B). The slot is a measured port, kept; open.
    itemact-throw-s31: a cause re-key only (same 43/582/241/41; the unported `rpc_triggeralarm`
    at #31 is keyed by the nearest validate line). Underneath, car 38330's front trigger hurts
    player 37171, which vanilla never did (window end health 58.28; master 48.87 = one 9.41 hurt,
    branch 16.91 since 654f3d5e): open, no accept (ours matches vanilla on neither side).
  - Tools: the window's probe.jsonl named the car (42463, not 42295: that is a BatteringRam)
    and, through `GroundWatch.OnPhysicsNeighbourChanged` at the spawn, the deployables around
    it; bot.log timestamps showed r26's staggered bots. No tool lists a .sav's entities near a
    point (needed a scratch protobuf decoder); `spawndiff` needs det-spawns.

- vehicles43 (origin/master 2e48c23f merged in; no accepts):
  - siege-wire-s4 99 → 90 (= master; Regress-Accept for 5 re-keyed causes: master and ours
    have the same 90 differing entries with identical missing/extra actions, the causes moved to
    other reason lines with vehicles39's 60 ms earlier repel enters; 24124's death in #46 is
    master's divergence too: vanilla's corpse is gone by 29.49, both kill at ~29.85-29.91, no
    window probe to time vanilla's enter). The 9 extra differs and the cause back (too_far on the hazmat
    destroy) are one event: master's scrap heli (vanilla uid 34017, ours 34023, spawned 80.42 at
    -37,31,-60.8) kills player 33063 at 80.59; ours never did, so his later ticks ran too_far.
    The heli's kill triggers read `Track::velocity_before`, made for master's one-step overlap lag;
    vehicles39 moved the overlap to the step itself, so a fresh heli's triggers came on one pose
    late (velocity_before is None at the first pose) and 33063 had walked from 2.75 m to 3.3 m
    off the box centre (half-length 2.28 m). Fix: the heli reads `Track::velocity` (the last
    recorded move = the `linearVelocity` the step's FixedUpdate sees); `velocity_before` removed.
    Evidence: ours' RSF_WATCH (ids 34023,33063) poses + truth box; master vs ours server.log.
  - msgs-holster-s36 still 36/256 (master 35/255): the lead is disproven. Test: hurt boxes at the
    post-step pose (the pinned pose stamped before the next step) still took calf 40508 at the
    same step, and moved car 42295's repel scene (+38624 hit, 39/262). PhysX runs trigger overlap
    in the narrow phase before integration, so the pre-step pose (ours) is right; reverted.
    Not the COM either: `GetSpeed` = `rigidBody.linearVelocity` (COM, `GroundVehicle.Velocity`
    while not stationary), but for any COM height < 1.2 m the k1→k2 move stays < -1 m/s forward.
    Not the layer matrix (truth drop-answers `collides 11` ⊇ `collides 17`). Left: vanilla's
    rigid-body velocity after the spawn pop (depenetration moves the body without leaving
    velocity), which the window can't show. Scene: the 3 bots stood ~0.8 m off the car's front
    (36793 at 699.36,4.08,-679.5; 38493/38624 stacked at 700,4.04,-680; ours' RSF_WATCH). Repro
    r25 (data/repro/car-calf.txt, one bot at 36793's spot, data/probes-carhurt.toml): vanilla's
    car settles (|v| ≤ 0.2, both triggers off from step 2), no enters: still no bounce. r26
    (`up --bots 3`, per-bot `only <i> teleport` to all three window spots, vanilla
    RSF_WATCH car+calf): the identical settle trace, no IsInterested; the bots' standing spots
    are not the pop source either (their positions in r26 not verified: check the vanilla
    watch/tap). Open: what lifted the window's car +0.38 m at its first pose. Candidates not yet
    tried: the bots' held items/mid-air states at 452.58, entities spawned in the window before
    85.14 (`replay spawndiff` needs det-spawns; ours' world at 85.14 via RSF_WATCH prefab lists).
    Without the pop, vanilla's post-pop `linearVelocity` can't be measured, and the entry stays
    one calf-health row over master (no reachable pin: the window has no body probe).
  - Goal 2 (oil-rig RHIBs, scoped, not built): BoatAI logic is already ported
    (`spawn_group/boat_ai/`, `spawn_group/boat.rs`, EVENTS.md: oil-rig boats "ported"); only the
    rigid body is missing (`boat_ai::steer` → `engine/boat.rs` `boat_ai_input` stores
    steer/gas; fuel burn in `rsf-vehicle/src/boat.rs`). Vanilla chain: `BaseBoat.RunAIDriverTick`
    → `BoatAI.OnTick` (RunGlobalMethods: EnsureHasFuel, AvoidObstacles raycasts, RunThink; state
    Update; steer/gas) → `MotorRowboat.VehicleFixedUpdate` → `BaseBoat.VehicleFixedUpdate`
    (`ApplyCorrectionForces` PID torque + water-height force, thrust `AddForceAtPosition`,
    `UpdateDrag`, `Buoyancy` per-point forces). A contained port = buoyancy points (prefab data,
    not in truth yet), drag/thrust/PID, an integrator, water/terrain contact, ~600–900 lines;
    it would move the boats and give the plugin counts (183 = `EnsureHasFuel` → `AddFuel` under
    50, gated by sleep/`HasCloseConnections`/`AI.move`; zone enters need positions over time) but
    not bit-exact trajectories (raycast hits, arrival times and Random draws drift without
    PhysX). The plugins43 comparison is a live run (no replay pins), so pinning poses is no
    option there. Recommend: wait for the PhysX vehicle stage (research/physx-stage14-vehicles.md)
    unless approximate counts are wanted.
  - Tools: `statediff --ab` named msgs-holster's one moved row (calf 40508 health) at once.
    `firstdiv` (window mode) on siege-wire named only a frame-0 loot draw surplus (the window has
    no det-spawns/watch/probes). `spawndiff` needs det-spawns (windows lack it). RSF_WATCH's
    `time=` filter matched nothing in a window (ours' tt runs ~+506 s off pins; use ids only).
    The watch save decoder is still a scratch script (veh42/watchpos.py): a `statediff --watch
    --series` over ours alone (no vanilla side) would replace it. `+rsf.trace` can't name
    entities, so a temporary debug line was the only way to see per-trigger occupants.
    The build queue held non-merge builds ~1 h behind a merge wave; a queued locked.sh blocks on
    the lock it picked even when the other slot frees.

- vehicles42 (ced63067 fixes, aac4bd26 docs; no accepts; master not merged in, origin/master is 2e48c23f):
  - drops-backpack-s21 state 721→716 (master 718): vanilla's cow 36723 (spawned in the window)
    left the repel trigger in the step 22729 entered; 22729's `IsInterested` 4 ms after its enter
    (423.5404) shows `OnObjects` restarting `OnTick`, so its 2nd tick (424.540, 1.004 s) hurt it.
    Ours swapped the two in one step without emptying, keeping the cow's tick phase. Fix:
    `hurt::frame` cancels the ticks when the leaves empty a trigger, before the enters.
  - clans-results-s33 state 232→215 (= master): boar 29124's pinned track (pins.json `animals`) has
    a 19.1 s gap (24.98–44.09, no viewer). Ours held it inside the box (67 steps in a row, the debug
    occupancy log) and killed it. Vanilla's boar kept the ~0.31 s enter+tick cycle all window
    (331 pairs, max gap 0.345 s): `TriggerPlayerForce` pushes it out (`BaseNPC2.ApplyInheritedVelocity`
    → `RustNavMeshAgent.Move`, not ported) and its brain walks it back. Where pinned, the sawtooth
    shows in its poses (+0.27 m jumps every ~0.31 s). Fix: pin `hurt_npc_enters` (tools/replay
    `probe_hurt::npc_enters`: an `OnEntityEnter` + `IsInterested` ≤ 10 ms later, non-player,
    not window-spawned); ours re-enters such an NPC it holds. Ours' pinned stretches still hold the
    boar 2–4 steps per cycle vs vanilla's 1–2 (possibly the NPC47 clock offset; not measured).
  - msgs-holster-s36 36/256 (master 35/255) open: an admin `entity.spawn car_2mod_01` (#163,
    vanilla 452.584 wall = pins 85.14) lands on something, bounces (+0.38 m, then -0.3 m back:
    3 pinned poses 85.174/85.238/85.301), killed at #164. Ours: the rear trigger is on at the step
    at pins 85.2975 (velocity = pose diff k1→k2, -4.9 m/s along forward) and calf 40508 (layer 11,
    in the mask 0x40020800) overlaps the box at all 4 steps. Vanilla has no `OnEntityEnter` at all
    in the car's life. Unproven lead: `hurt::frame` runs before `track::frame` and the poses are
    stamped ~3 ms after the step, so ours' boxes sit one pose behind vanilla's post-simulate overlap
    (k3 moved the rear box ~0.2 m away from the calf). Repro `data/repro/car-calf.txt` +
    `data/probes-carhurt.toml` (r1): same spawn, calf in place. The car settles without bouncing,
    and neither side has enters. Measured: at the spawn step both front/rear are `activeSelf` true at
    `VehicleFixedUpdate` start and SetActive(false) before the step. Next: find what the window's
    car hit (window.sav entities within 3 m of 697.8,-676.94), add it to the repro, read the
    per-step `linearVelocity` from the probe file and compare the rear box at k2 vs k3.
  - siege-wire-s4 99 (no probes): not started. Cause back: AntiHack too_far on a
    hazmat_youtooz destroy. Same car-spawn-onto-player scene: reuse car-calf.txt with the player.
  - Tools: the window's probe.jsonl (vanilla enters/ticks per NPC) + a temporary `veh42` debug
    target in `hurt_volume::occupants` (host, box, refs, sim and pins time; removed) answered
    clans and drops. `+rsf.trace GroundVehicle.GetSpeed` gave no ret and no time (all
    t=1800000000, v={}), and no entity, so it was useless for speed. ours' RSF_WATCH + a
    scratch decoder gave the boar/car poses. `statediff --watch` (fix-tool8) on the repro paired
    frames but showed ours' car first at vanilla tt +84 ms (spawned late, or the clock offset).
    `statediff --ab` named the moved rows (boar corpse extra, the id shift after it).
    `OnEntityLeave` is not in probes.auto.toml: windows never record leaves.

- vehicles41 (batch 25 attribution of 905690c6; origin/master a71550cc merged in; no new accepts):
  - phase-terrainslice-s1 (now = master 55/533): a car spawned next to a player. Vanilla probe:
    spawn 381.986, `TriggerBase.OnEntityEnter` 382.042 (the first step after the spawn), OnTick
    382.046 (DamageDelay skip), hurt 30 at 383.046, AdminKill 384.015, 31 ms before the third
    tick. vehicles39's in-step enter put ours' enter 27 ms after the spawn and the third tick
    before the kill (player died); base's one-step lag was right by luck (+90 ms). Two causes:
    (1) Unity runs FixedUpdate's trigger callbacks before Update's messages: `hurt::frame` now
    runs in Inbound before `dispatch` (a car spawned in a step's frame is entered at the next
    step); (2) the 16 Hz grid's phase in windows without bodies was arbitrary: tools/replay
    `probe_grid.rs` adds vanilla's step records (depth-0 `TriggerBase.OnEntityEnter/Leave`,
    `TriggerPlayerForce.ProcessContentsFixed`) to `fixed_grid`. Either alone leaves it at 129–131.
  - turret-hostile-s7 48/173 (master 49/177) and rotport 163 better; deaths4 95/432 (vehicles40's
    accept).
  - Still worse vs master (G2 binary out/veh41/replay-g2):
    - clans-results-s33 state 215→232: boar 29124 (Gen2) in a parked car's PlayerRepelTrigger.
      Vanilla takes it (331 `IsInterested` 29124 true) but it re-enters every 5 steps (662
      OnEntityEnter, ticks 0.3125 s apart, each one inside DamageDelay), so it is never hurt
      (no OnDied). Ours' pinned boar stays inside and dies at its third tick (60). Not
      `RemoveInvalidEntities` (its ClosestPoint is 0.43 m from the trigger pivot). Why vanilla's
      boar leaves every 5 steps is unknown: next, a repro probe of `TriggerBase.OnEntityLeave` +
      `OnTriggerExit` stacks with a boar parked in a car's repel box.
    - drops-backpack-s21 state 718→721: vanilla hurts 22729 at the repel trigger's 2nd tick
      (424.540); ours' 2nd tick (36.12) hurts no one of its 4 occupants. `+rsf.trace` can't name
      the occupant (Entity params aren't recorded): next, trace with a net-id param.
    - msgs-holster-s36 36/256: extra PlayerHurtRearTrigger hit on 40508 (host 42463) at 85.99;
      vanilla never `IsInterested` 40508 (probes end 461.7, check the window covers it).
    - siege-wire-s4 99 (no probes): same car-spawn scene; player 24124 dies at 29.85, vanilla's
      corpse is gone by #46 (29.49), so vanilla's player likely died earlier. Needs a probed run.
  - Next (main, 2026-11-19; keep the NPC-occupant half, measure each, no reasoned accepts,
    commit each fix with its entry's score), in order:
    1. clans boar 29124: why vanilla's boar leaves every 5 steps. Compare its pinned positions
       with the trigger bounds on vanilla's leave steps (probe/tap); `statediff --ab` (fix-tool8,
       build from /srv/agents/work/rf-tool4) master run vs ours for the rows that moved. Pins
       outside the box on leave steps = ours' trigger test or bounds wrong.
    2. drops-backpack: name the occupant of the repel trigger's 2nd tick (36.12).
    3. msgs-holster: why ours takes 40508 into the rear trigger (layer / interest mask).
    4. siege-wire last (no probes).
    Runner: scratchpad veh40-one.sh `<entry> <out> "+rsf.trace <toml>" <bin>`; G2 bin =
    out/veh41/replay-g2 (= d411ac52).
  - Tools: `replay firstdiv` named each window's first moving stream (kills/takes), but its draws
    stream flags a pure line-number shift (`loot/mod.rs:154` vs `:155`) as the first divergence.

- vehicles40 (1 Regress-Accept: deaths4-sleeperwound-s23, the vehicles39 re-pairing's 10 causes back):
  - Respawn timer (social2-poi-s38 conn 1 #76). Tools: `+rsf.trace` with `stack` on RespawnAt /
    ServerFall / MovePosition / UpdateNetworkGroup / SendNetworkGroupChange (ours) vs the window's
    probe.jsonl (vanilla). Vanilla's ServerFall (StartSleeping's `InvokeRandomized(ServerFall, 0, …)`)
    runs 3–4 ms after RespawnAt, same frame; its MovePosition starts the 5 s group invoke. Ours ran
    `server_fall::update` in the 16 Hz Network schedule. Now in the late-invoke slot: ServerFall
    times match vanilla's probe to 1–3 ms (35.8017 vs 35.8046, 16.3078 vs 16.3086, 43.5851 vs
    43.5866). No score moved (10 respawn/sleeper entries). The "extra own GroupChange" was a
    misread: vanilla's tap sends it too (35.802, one message to 3 conns).
  - Still open: `update_network_groups` fires on the 16 Hz grid, so conn 1's group change lands at
    40.858 (vanilla 40.8068 = due + 2 ms). Moving it to the late slot too
    (out/veh40/groups-per-frame.full.patch; binary out/veh40/replay-B) gives 40.8052 / 35.5588
    (vanilla 35.5603) and s38 differ 53→47, inv3-lifestory 30→26, woundroll 30→28, ramupdate
    135→117, ramleave 25→23. But: s38 state 300→303 (the idmap pairs vanilla 40919 and 42681 both
    to ours 43043), antihack3-utf8tp "server_requesttrees missing spawn player" back, and differ
    +1 on combat4-hurtparent-s16 (#137 extra bardoors destroy/spawn), deaths2-carrepel-s31,
    hurt-fire-s33. The same holds under `RSF_REGRESS_FRAME_GRID=1` except hurt-fire, so frame
    phase is not the whole cause.
  - combat4 #137 traced (`+rsf.trace` stacks, ours A = master bin vs B, vs the window's tap/probe).
    The group/destroy messages are identical between A and B except one ordering flip. Player
    33353 (0x8249) respawns:
    - Vanilla: RespawnAt at 74.7245 wall, ServerFall + MovePosition at 74.7624/74.7630, and the
      5 s invoke's GroupChange at 79.8120, i.e. 5.049 s after the MovePosition. The bar door
      0x8703 (StabilityCheck kill) is destroyed at 79.7666, before the GroupChange, so conn …344
      doesn't get that destroy.
    - Ours B: RespawnAt, ServerFall and the schedule all at 74.8558, the invoke at 79.8597
      (+5.004 s), the door's destroy at 79.8697, after it. So conn 2 gets 2 extra destroys and 1
      spawn.
    - Ours A only got it right by luck: the 16 Hz grid fired at 79.875.
    - The gap is vanilla's due being +45 ms later on the wall clock: the invoke runs on Time.time,
      which lags wall time in botfarm windows (memory time-time-lag). It is not a different rule.
      Under `RSF_REGRESS_FRAME_GRID` it remains, so check whether the grid's frame times carry
      vanilla's Time.time for the respawn frame. The utf8tp cause and the s38 idmap double-pair
      (vanilla 40919 + 42681 → ours 43043) are not traced yet. Probably the same ordering class
      (a group change landing just before or after a spawn or destroy), but unverified.
  - populate/pinned.rs split: pin placement is now `populate/pin_spawn.rs`.
  - Trains `TryFindTrackNear` (train_track.rs `find_track_near`), read from the decompile, not
    measured: vanilla never tests `distance <= maxDist`. Its candidates are the splines found by
    `GetComponentsInParent` from Terrain-layer (65536) colliders in
    `OverlapSphere(pos, maxDist)`, and of those the nearest wins with a strict `<`, in overlap order.
    Ours filters by distance over every spline. A real port needs to know which colliders belong
    to which spline. Neither trains.json (spline `path` only) nor the WRLD bake (statics have
    owner 0, no instance id) records that. Next: TrainDump could write each spline's Terrain-layer
    collider bounds (truth stage under out/truth-stage/, explicit world), then do the overlap
    against those. Dropping the filter alone would be wrong, so it is not done. No corpus window
    tells the two apart (npcw1 has one candidate spline).

- vehicles39 (no Regress-Accept; deaths4-sleeperwound-s23 95/432 vs master 99/445,
  rotport-canrotate-s36 163 = master):
  - fix-vehicles39-speed: `children::parented_children` (only parent-linked entities, cached
    query) for `car::children` / `child_storage`: attacked-fireball user 101.9 → 21.3 s,
    inv3-lifestory-s14 132.2 → 28.4 s, outputs byte-identical.
  - deaths4 ram cause: not DamageDelay. Wolf 26468 (wolf2, unsaved pin) entered the ram's
    `PlayerRepelTrigger` (`interestLayers` = AI + Player_Server, `ignoreNPC` false) at fixed
    step 734.0 and set the `OnTick` phase (IsInterested 26468 at probe 18.091; 34408's first tick
    19.071 is inside its 1 s DamageDelay). Ours took players only. Now: NPC occupants
    (`hurt_volume::interested`, `npcMultiplier`, no Flesh on Gen2), `DoTick` reschedule, and no
    one-step overlap lag (vanilla's enters land in the step; the lag put wolf + players one step
    late). 20 vehicle/hurt entries unchanged or better with the lag gone.
  - rotport crate 30502: not a saved crate. Junkpile crates are unsaved (`BlockSpawnedEntitySaving`;
    not in window.sav), but its pager's held entity 30506 is saved. Pin `held` (tools/replay
    probe_held.rs: saved uids in an unsaved pin's probed `Kill` cascade) → `loot::unsaved_held`
    kills them in the crate's `on_destroy`. Its rolled contents stay unseedable (not compared).
  - Next (vehicles40; 1–3 done, see the vehicles40 bullet):
    1. When batch 24 lands, merge origin/master into fix-vehicles39 and re-check deaths4,
       rotport and social2-poi-s38 scores.
    2. Goal 3: the player's 5 s `UpdateNetworkGroup` invoke must start in the respawn frame
       (social2-poi-s38 conn 1 #76; vanilla 35.80, ours 35.858 + an extra own GroupChange). See the
       vehicles38 bullet below; code: entity/respawn.rs `RespawnAt`, entity/network.rs. Try
       master's `RSF_WATCH` / `replay statediff --watch` and probe `stack`/`callees`/`when` /
       `+rsf.trace` before writing temporary traces.
    3. Split populate/pinned.rs (304 lines, over the 300 limit).

- vehicles38 (1 Regress-Accept: social2-poi-s38):
  - s38 73 vs 55: per-action diff (d56efcde vs b85cc483 binaries) = 18 heli-death rows, not sinks
    (probe_sinks fixed 3 rows). Two causes: (1) `hurt::force_update` dropped a teleported player from
    an off trigger's `seen`, so the next step's pinned enter missed it; (2) an observed heli's
    velocity sign misses vanilla's enters (u2 32.84 missing, 36.38 extra). Fix: with the probe
    present the pins decide (`hurt_pins::due` → `Some`), else the old velocity path. Every s38 heli
    kill now lands within a 16 Hz step of vanilla's `IsInterested` (+0.7044 save gap). differ 53.
  - The accept: conn 1 #42 "missing spawn player" = the replay's 12 m label rule. Vanilla sends the
    teleported player's own EntityPosition before the frame's Entities (tap 30.9959 < 30.9963, all
    s38 teleports to -308,16,-298); ours sends it at the frame's end. Hidden before because ours
    killed u0 at the teleport (30.997; vanilla 31.070, ours now 31.046). An immediate send at
    teleport is NOT vanilla's rule everywhere: alloweditems-crateuid-s7 conn 4's far teleport
    (9.444) sends none; same for a respawn (s38 conn 1 35.80 sends, conn 8 0.415 does not).
    Tried both, reverted (+2/+1 differ on combat3-groundwatch-s40 / alloweditems). Open.
  - Conn 1 #76 extra sink destroys (pile 29700 at 40.947): ours, not windowing. Vanilla's conn 1
    left that area's groups at 40.851–40.854; ours at 40.974 (enter 40.858 vs 40.805). Root: the
    respawn at 35.80 — vanilla's 5 s `UpdateNetworkGroup` invoke starts at 35.80 (own EntityPosition
    35.805), ours at the next client tick 35.858 (+ an immediate own GroupChange vanilla lacks).
    Player-network area, not vehicles.
  - Trains: `spawn` moves the colliders after the snap (they stayed at the spawn point);
    tests/train_space.rs (ignored, real bake) checks the workcart's 14 Vehicle World parts follow,
    `space_is_clear` holds, and a second car there is not clear (A/B: without the move, a car spawned
    6 m above the track has 0 hits in its bounds). `killofftracktrains` ported. Still TODO:
    Terrain-layer track candidates, couplings.

- vehicles37 (no Regress-Accept):
  - Heli kill triggers between poses: `UNSEEN_AWAKE` (fitted 0.65 s) gone. Measured on an own
    repro (`data/repro/heli-kill.txt`, probes `data/probes-heli.toml`, r1): a riderless grounded
    scrap heli never sleeps (33 s, `Reserved7` never set; `ApplyHandbrake`'s 10-step v² < 0.05
    ring never fills), `linearVelocity.y` flips sign every few 16 Hz steps, the kill lands
    0.4–1.9 s after a teleport. Unseen = noise, so it is a pin: vanilla's
    `TriggerHurtNotChild.IsInterested` true records → pins `hurt_enters` (tools/replay
    probe_hurt.rs) → `vehicle/hurt_pins.rs` turns an unseen heli's triggers on in the step
    holding one (player within 12 m). Windows without that probe: unseen helis' triggers off.
    6 heli entries PASS; social2-poi-s38 differ 73 (toml 125), probes≠ 0.
  - social2-poi-s38 cause-back fixed: not a subscription difference (conn …412's GroupEnter/Leave
    sets equal vanilla's at 40.945). Vanilla's `SinkAndDestroy(29700)` kills crate 30299 2.4 ms
    before its `CLIENT_StartSink`; world.rs's 1 ms wire rule dropped it from `sink_group`, ours
    never killed the crate. Now probe-derived (tools/replay probe_sinks.rs: depth+1
    `BaseNetworkable.Kill`s under `JunkPile.SinkAndDestroy`; wire group kept in a capped second).
    A/B: without it the cause is back (FAIL). 18 other piles in s38 also differed (wire extras /
    misses). 8 junkpile entries PASS. Conn 1's #76 extra sink destroys = action-boundary straddle
    (pin 40.947 vs window 40.951), present before too.
  - Trains: `SpaceIsClear` ported (`train_car::space_is_clear`, kill via `KillMessage` 0, skipped
    while loading). npcw1 (`RSF_TRAINS_JSON=out/truth-stage/veh35/…`): both workcarts clear, as
    vanilla (no train KillMessage in its det-invokes); tally unchanged 380/380/371/383/383.
    Weak: not checked that a workcart's own colliders exist on Vehicle World in ours. Terrain-layer
    candidates and couplings: not measurable on npcw1 (workcarts, no couplings; one candidate
    spline) — still TODO.

- vehicles36 (no Regress-Accept):
  - social2-poi-s38's 37341 Teleport 28 vs 14: vanilla's bot loops `teleportpos` onto a fresh
    scrap heli + `respawn`; vanilla's player dies on the heli's kill trigger, so its next
    `teleportpos` skips (`IsAlive`). Two causes, both fixed: (1) `MovePosition`'s
    `ForceUpdateTriggers` for hurt triggers (`hurt::force_update`: probe `TriggerBase.OnEntityEnter`
    at depth 6 inside Teleport, 31.917); (2) the heli's EntityPosition gaps (no subscriber, still
    jittering, `Reserved7` off): kill triggers on within `UNSEEN_AWAKE` 0.65 s of the last pose
    (measured bracket 0.642 on / 0.658 off; 0.5 s lost 31.917, always-on killed 33404 at 38.37).
    Now Teleport 14/14, deaths match vanilla's except timing ±0.1 s; differ 125→55, state≠ 423→300.
    Still FAIL: cause back `ConsoleCommand missing destroy crate_tools` — junkpile 29700's
    `SinkAndDestroy` at 41.65 destroys crate 30299 for conn …412 in vanilla; ours never networked
    30299 to that conn (a subscription difference after the now-matching respawns; vanilla
    `FindSpawnPoint` at 32.168/37.441/42.496 for 37341, ours has no spawn probe). Not accepted:
    no evidence yet. Next: log 37341's respawn positions vs vanilla's (`BasePlayer.RespawnAt`).
  - Trains: `rearAtEndOfLine` re-walk, bogie yaws, spawned cars' `baseTrain` (yaws, itemStorageID;
    `time` per send). npcw1 unchanged (380/380/371/383/383, poses still vanilla's bits; neither
    workcart's rear is at the end of the line). Yaws not checked against det-end.sav (no sav
    decode tool at hand). SpaceIsClear, Terrain-layer candidates, couplings: still TODO.
  - Car code locks (`vehicle/modular_car/lock.rs`): `CanSwapToThis`, `ModularCar.MountEligable`,
    module looting (General); loaded `lockCode` is now disk-only (was leaked to the network
    form). No corpus window measured with a locked car.

- vehicles35 (no Regress-Accept; VEHICLES.md § Trains "Spawn"):
  - Workcarts: TrainCar.ServerInit (invokes + `Random.Range(20,40)`), Spawn's track snap over
    truth `trains.1000.12345.json`, spawn-group vehicles get ServerInit children (6 ids/car, draw
    order = vanilla's f2002). Snapped poses equal vanilla's f2003 bits exactly (42b30326,c232d70a,
    4318fffb / 42fd1078,c232d70a,427c001c). npcw1 Tally pos_1m 371 vs 375 with it disabled (A/B):
    TunnelDweller ids shift by the 10 new ids — **npcw1 ids after f2003 do not pair yet**.
  - Blocker (npc/events infra, not vehicles): SpawnHandler's group walk reaches WorkCartSpawner
    at f2052 vs vanilla f2002. Ours' cycle ≈106 groups vs vanilla ≈103: the NPCDwelling
    "spawner_normal_crates" groups registered at t≈4–9 s (spawn_group/npc.rs `awake` →
    tick::register, more at 60.75 s) are never removed; vanilla's SpawnGroup.OnDestroy does
    SpawnGroups.Remove. Vanilla det run: "spawn groups sorted: 101".
  - Seat swap: social2-poi-s38's 38190 clipping hits = the bot's `vehicle.swapseats` (bot.log
    12:27:28.9). Ported `vehicle/seats/swap.rs` (TryMovePlayerToSeat/SwapSeats/IsSeatVisible,
    horse saddle rule). social2-poi-s38 differ 122<125; IsSeatClipping 38184/38190 12 vs vanilla
    14; Teleport 37341 rows ours 28 vs vanilla 14 still open.
  - TODO: SpaceIsClear kill, bogie yaws, `rearAtEndOfLine`, TryFindTrackNear's Terrain-layer
    candidate set, UpdateClients/DecayTick bodies, ModularCarSeat code-lock swap gate.
- vehicles34 (no Regress-Accept):
  - `vehicle/push_rules.rs`: all 16 `CanPushNow` overrides, vanilla's short-circuit order;
    BasePlayer predicates in `entity/standing.rs`. RPC_WantsPush's `rigidBody == null` refusal
    now reads truth (`VehicleFields::has_rigid_body`): sofas, benches, arcades, car modules.
    Exact −3 calorie rows gone: dropmove-eggs-s35 (37150, RHIB not stationary), herd2-puppetpose
    (23918), bagpose-savedlaunch-s6 (29510, a mountable sofa). 7 other push entries unchanged.
    `rsf_server::vehicle::push` debug target logs class, CanPushNow and `Reserved7` per push.
  - TODO in the port: `swimmingState` hysteresis (`IsSwimming` uses the 1.17 m entry bar),
    `OnLadder`'s TriggerLadder membership, `IsEditableNow` (car lift), `IsBuildingBlockedByVehicle`,
    PlayerBoat `Anchored`, `OnlyOwnerAccessible` (creators untracked), Tugboat's wave height.
  - HotAirBalloon.FixedUpdate now sets `Reserved7` (grounded) and `Reserved8`
    (`CanModifyEquipment`); `HotAirBalloonArmor.Removed`'s `DelayNextUpgrade` on kill. Neutral on
    parent-balloon/ai5-roam/ai6-roam: no corpus window shows a balloon flag transition.
  - Stale: "Turret InSafeZone (Reserved10)" below is done (`engine/attack.rs`
    `on_safe_zone_change` over `world::safe_zone_trigger`).

- fix-vehicles31 (2026-11-18). Ranking of vehicle causes (`tools/regress-causes.py`, main checkout's
  out/regress):
  - Rigid-body end poses: rowboat (51 entries), balloon (40), Nmodule cars (26). They are ulp-to-cm
    settles of unobserved bodies. A pin would be the answer, and the port needs PhysX vehicles
    (research/physx-stage14-vehicles.md; S14a bake not started).
  - Decay: horse, balloon and car-module health (25/12/12 entries). Old captures had no ClockTap
    `tt`, so `decay_ticks::derive` dropped their probed `IsOutside` runs. Fixed: `vehicle_decay` is
    derived untimed and `anchor`ed in tools/replay (start save clock + time since origin; runs past
    the end-save mark are dropped). The server runs `decay::run` for it even when `!recorded`.
    Horses use `horse::decay_recorded` with truth horse.json. A capture without `IsOutside` probes
    (ai9-bears' balloon) stays unfixable.
  - batteringRam.time (23 entries): `persist::clocks::advance` now writes FixedTime.
  - Reserved7 on unobserved motorbikes and cars (10–13 entries): vanilla's flag 0 at the live
    window.sav and set at the end. `OnPhysicsNeighbourChanged` wakes the bodies, and that is not
    pinnable. Open.
  - IsSeatClipping probes (42 entries): `BaseVehicle.VehicleFixedUpdate`'s `clippingChecks ==
    Always` CheckBox → `CheckSeatsForClipping` is not ported. All rets are false, so it is
    probe-only. Calling it from AttemptMount under a Reject pin made clocks2-warp-s13 probes≠ 1,
    so it was reverted.
  - wantsmount/dismount missing updates: these are downstream player-position divergence (an
    AntiHack too_far before the mount), not mount code.
  - RotateBallista/ClampYaw are quaternion ulps (memory ballista-aim-exactness).
- Batch-15 failures:
  - (a) itemact-throw-s31's snowmobile: the rest rule slept a body whose last pose came 0.22 s
    before the end save. Vanilla's was still awake and moved after that pose. Fix:
    `vehicle_tracks::mark_moving_at_save` (`REST_QUIET` 1 s) → `TrackPin.moving_at_save` → no
    rest. The evidence cases' gaps were ≥ 5.4 s.
  - (b) combat5-rad-s9 #60: fixed in vehicles32 (f069b995, landed in batch 17). c8501410's
    SEND_LAG made a Reserved7 pin fire one frame before its own snapshot step, so two updates
    went out. A pin stamped on a pending snapshot step now waits for that step.
  - (c) life6-lifeclock-s2: 56 = ceiling on this branch.
- clocks2-warp-s13 horse: with horse.json installed (staged run, 2026-11-18), no ridablehorse
  state diffs are left (state 175 → 168). The anchor line is absent because this capture has no
  untimed vehicle decays. Closed.
- vehicles33 (mergeable; 3 Regress-Accept trailers on 6d02b307, all vanilla kicks):
  - helispawn #73 fixed (66). Two causes: (1) tools/replay `send_rounds`: one vanilla send is
    captured once per viewer (per-player queue drains, 0.03–0.116 s apart); a later delivery to a
    not-yet-reached viewer is no step when the first delivery became one. Held-back sends for
    unchanged-pose openers were tried: every entity streamed in to 2 viewers became a send
    (~800 one-step tracks), reverted. (2) server `track_sends`: a step ≤ 0.05 s after ours' own
    send of that body (the mount's flags) is that send's delivery.
  - AttemptMount's IsSeatClipping now runs under a Reject pin; a mountable without
    eyePositionOverride (car module) throws → "RPC Error in RPC_WantsMount" kick, as vanilla.
  - Open: horse fixed-update seat clips 175 vs vanilla 176 (horseupdate). Not a count bug: the
    calls land in different windows (vanilla #25/#57/#30/#40, ours #50/#16/#41), i.e. the
    VehicleFixedUpdate CheckBox hit timing on the ridden horse's pose. Pose-class, like the
    rigid-body items above.
- vehicles32 (2nd commit; its helispawn failure is fixed by vehicles33):
  - `clipping::vehicle_fixed_update` ports VehicleFixedUpdate's `clippingChecks == Always`
    CheckBox → CheckSeatsForClipping. It runs per fixed step for Engine vehicles and for a
    replay's pinned bodies (no Engine). Truth `clippingChecks`/`clippingAiChecks` come from
    entities.json.
  - `horse::saddle` now drives the live mount (RidableHorse.AttemptMount: mountPoints[0], double
    saddle [1]/[2]) instead of GetIdealMountPoint. Ours had ridden seat 2 and its dismounts
    failed.
  - `update::horse_dismounted` is PlayerDismounted's forced UpdateClients for pinned horses.
  - vehicles2-horseupdate: differ 63 → 55, probes≠ 6 → 0, horse seat-clip calls 179 vs vanilla
    176. mount-dpvshallow: 38 → 34. Other mount entries are unchanged.
  - Open: helispawn #73, a remount 0.28 s after a dismount. Ours sends an extra horse
    update(target) 0.127 s after the mount's. It is not the snapshot step at 33.217 (tried
    suppressing the first snapshot after an own mount update: no change, reverted). Before the
    saddle fix, that dismount failed and this mount was a no-op. Next: log every NetworkDirty
    insert on the horse between 32.9 and 33.2 s.

- Catapult repro (`data/repro/catapult.txt`): 1/25 actions differ — an extra `update(target)`
  in the first `SERVER_WantsFire` (boulder ammo). Ours sends `UpdateLoadedAmmo`'s immediate
  update at the next DoRemoves heartbeat, 0.3 s after the shot; vanilla's comes 1.96 s after
  (its heartbeat phase in the window). Not a catapult bug: a heartbeat-phase question.
- Siege explosive: vanilla-checked (fix-vehicles24). Four repro runs (shared r10, own
  repro-veh24 r1/r2, `data/repro/siege-explosive.txt` unchanged): 0/18–0/20 differ, no
  post-teleport AntiHack rejection, no end-state diff on the charges; r2 (all three go off) is
  pinned as `siege-explosive-r2`. r7's rejection did not recur and its run dir was overwritten;
  ours' Teleport/tick path reads as vanilla's (MovePosition resets the tick cache, same
  ShouldIgnore/tick-distance rule). If it shows again: compare the bot's first post-teleport tick
  position with the tick cache's end point in replay.log.
- Ram MLRS-style roll: the ram world check is 903/903 on out/vectors/ram2 (VEHICLES.md § Siege
  engines). The wall's own damage is not dumped (only the head's).
- Catapult end state: fireballs now spawn (incendiary); their rest positions are ~0.5 m off
  vanilla's (`flame_explode` rolls; the replay's `fireballs` pins are only taken by
  `create_on_impact`/flame ticks, and our impact point is a step from vanilla's).
- Deep-sea RHIB hull motion: pinned in npc:world (fix-vehicles24, `rsf.pose`; 221 → 254/387).
  Not feasible as a port that matches to 1 m. Vanilla's hull is a PhysX rigid body moved by:
  `Buoyancy` per-point forces (`BuoyancyForceAccumulationBurst`: point size/force, random
  offsets, wave frequency/scale, flow direction) over `WaterSystem.GetHeightArray` with the
  deep-sea `OceanSimulation` (3 octaves, 256² spectra, 72 physics frames at 4 fps blended by
  Beaufort weather; data baked in the client bundles), MotorRowboat/RHIB thrust and rudder
  forces, drag, and the PhysX solver. Our PhysX path (`item_physics/physx/`) runs dropped items
  and bodies only ("Vehicles are not bodies", PHYSX.md); the hull's Rigidbody mass/inertia/
  centre of mass and convex colliders are not in truth, and the ocean simulation is not ported.
  Any ulp of drift in the wave height compounds over a 100–350 m track, so even a full port
  would need bit-exact ocean + PhysX to hit 1 m.

PlayerBoat.cs is 2420 lines: read it in ranged slices (method list: `grep -nE '^\t(public|private|protected)[^=;]*\('`)
or through `task rsre -- xref`, never whole.

- PlayerBoat, server side: boat building comes first. Plan and work breakdown:
  research/boat-building-scope.md (scoped, not started). A world check can then run on
  data/scenarios/playerboat.txt (dumps exist: `[rsf-tap] pboat`).
- `HandleBeachedPushing` (PlayerBoat.cs:1197): runs in `VehicleFixedUpdate` and pushes the
  hull's rigid body with per-plane-fit-point forces after 10 s beached. Blocked on boat building
  and a hull rigid body; the shore map is in place.
- MLRS leftovers:
  - The rocket owner's kill credit.
  - Vector probes: none. The world check covers it.
- HotAirBalloon:
  - Equipment leftovers: `Removed`'s `DelayNextUpgrade`, `Reserved8`, `IsSafe`.
  - `UpdateIsGrounded`: a balloon scenario capture would world-check it (not done).
- Kayak vectors: no probes/oracle yet (`Kind::Kayak` in `vector/`).
- Horse leftovers: leading, hitching, equipment/double saddle, `ReplenishStaminaCore`, towing,
  ragdoll, collision damage; saved horses stay dormant records.
- Turret `InSafeZone` (`Reserved10`): truth now has the safe zones' centre and radius
  (`world::safe_zones`). `BaseEntity.InSafeZone` walks the entity's `triggers` (Unity trigger
  membership of its colliders) for a `TriggerSafeZone` whose `GetSafeLevel` (maxDepth/maxAltitude
  height checks) is > 0. Ours has no general trigger membership; heli targets, BoatAI targets and
  the NPC/animal brains stub it too, so port it once as a shared server fn, not per turret.
- Live drive repro (`data/repro/drive.txt`, own run `BOTFARM_REPRO_RUN=veh25`; d1b3faa2):
  - Mount: the first r2 failure was the bot's walk stopping at once (`blocked`, 5 m off;
    `IsVisible(3)` is the head ray into the bounds, else eyes → CenterPoint/ClosestPoint within
    3 m). precond::mount now teleports beside a seat a walk could not reach; vanilla mounts.
  - Spawned car settle: vanilla's 6 extra `update`s were `Reserved7` (`DetermineIfStationary`)
    flipping as the body sleeps/wakes. tools/replay pins the flips per vehicle
    (`vehicle_tracks.stationary`, not ballista/ram); `track_pins::StationaryPins` replays them.
    A real rigid body (WheelCollider settle) is not feasible to match; pins are the design here.
  - fix-vehicles26 (own vanilla `BOTFARM_REPRO_RUN=veh26`, clone rust-builds/26139947-veh25,
    port 28740): r5 1/20 differ (6 `update`s in the drive, Reserved7: fixed after r5 by the
    ModularCar rule, rerun pending: r6 panicked on master's `CargoData` resource missing
    (events/cargo/mod.rs:122, a cargo ship in the window; not ours)).
  - Live UpdateClients clock (`RSF_REPLAY_UNPIN_UPDATES=1`, r2): ModularCarUpdate counts match per
    action; mean interval vanilla 0.157 s vs ours 0.151 s (72 vs 69 sends over 10.9 s, drift −0.37 s).
    Vanilla's invoke overshoots by its server frame (~70 fps); ours' free clock at 240 fps. Not a
    port gap: the frame rate.
- CH47 at the origin (fix-vehicles27): probed (own vanilla, `data/repro/ch47-origin.txt`, probes
  BaseCombatEntity.Hurt/Die, BaseHelicopter.ProcessCollision/DelayedImpactDamage/OnDied; capture
  out/botfarm/veh27/r1). Death = two pinned impacts (VEHICLES.md § Collision damage); ours already
  died, the gap was `ServerGib.CreateGibs` (now ported, truth ch47.json `gibs`). Replay of r1 with
  the staged truth: 0/15 actions differ, 7 gibs + 11 fireballs each side, unpaired (fresh ids).
- Modular car module colliders + conditionals: committed in fix-vehicles30 (VEHICLES.md § Modular
  car modules' colliders; install vehiclemodules.json). The veh29 tile loss was not the patch's
  geometry: tile 28_44's changed tris were junkpiles/barrels, a different junkpile picked after
  a spawn bounds check rejected junkpile_j at (-136.8,17.6,-83.1) on car 2568's module 2573
  `Main_WorldCOL` (layer 15). Vanilla probes (out/vectors/veh30phys*: tap `rsf.overlapbox`,
  `rsf.dumpcolliders`, probe ApplyBoundsChecks args + entity.bounds + rejectOnLayer) showed the
  same module pose and a full-bounds overlap at f1930–1938, yet ApplyBoundsChecks true: its OBB
  goes through OBB(position, size, rotation), so the box is half the bounds. Fixed in
  `populate::validate::bounds_check`. npc:world tiles: 414/53/0 (modules + rest pin), 392/75/0
  without the car-911 rest pin (kept); npcw1 tallies 387/367/367/348/383/383 after the master
  merge (387/365/365/354/383/383 before it, with or without modules). Vehicle
  world checks (all 11) identical with and without module truth. No regress entry reaches
  `BoundsCheckEx.ApplyBoundsChecks` (coverage.json). Car entries with module truth (8) pass.
- combat7-woundedhold-s7 #50–54 (wounded player's gun RPCs failing IsActiveItem): already clean
  on this branch after the master merge (and in main's 05:45 run); the remaining #52
  Server_SetSpinButton miss was `SpinUpWeapon.UpdateConditionLoss` (now ported): 32 → 28 differ.
- mount-staletick state≠ 134→135 (Regress-Accept): car 11930's last observed Reserved7 is False
  (pins 119.75); vanilla's end save has it True (an unobserved re-stationary after the viewer
  left). Before the pins ours kept the save's flag, a match by accident.
- npc:world on fix-vehicles27 (no module colliders): tiles 382/85/0, npcw1 387/365/365/354/383/383.
- Drive repro r7 Reserved7 (fixed, fix-vehicles28): vanilla's flag goes out through
  `FlagsUpdateScope(SendNetworkUpdate)` → the player-tick queue, which ours already matches. The
  lag came from the pins: a pin is the snapshot's capture stamp, up to ~2 ms after vanilla's grid
  tick, so ours applied it one frame after its tick and sent at the next (+0.125 s). Pins now apply
  `SEND_LAG` early (as ballista tick pins do). The last missing update was a snapshot repeating
  every flag (7.88, 10.13: the body slept/woke between two sends); tools/replay pins repeats too and
  `apply_stationary` re-sends on one. r7: 1/20 → 0/20 differ.
- Reserved7 repeats/rest (fix-vehicles29, VEHICLES.md § Ballista/vehicle Reserved7): the veh28
  repeat rule took every unchanged snapshot as a flap. Discriminators measured on the corpus:
  repeats are per viewer (the merged capture interleaves conns), reset by GroupEnter/GroupLeave/
  EntityDestroy (deaths3's bursts at 2.8/7.7/… s were respawn resubscribes: 228 GroupEnter, no
  leave), and only within 0.3 s of a real flip (vehicles4's magnet crane repeats every 0.125 s).
  Track ending awake + seen asleep → set asleep 0.04 s after its last pose, no send (mount-staletick,
  sja2, turret-hostile end saves; vehicles4's RHIB viewer got no update). Never seen asleep (fresh
  taxi/flatbed/camper) stays awake.
- Server_SetSpinButton + SpinUpWeapon.OnHeldChanged ported (`autoturret/spin.rs`, `guns::on_weapon_rpc`;
  OnHeldChanged fixed mount-dpvshallow's held minigun end flags). combat7-woundedhold-s7 #52 still
  differs: ours fails IsActiveItem for every gun RPC of that wounded player (#50–54, not spin's:
  a combat/held divergence upstream). `UpdateConditionLoss` (spinning condition loss, vanilla's
  `updateditemcontainer(own)` there) not ported.
- CH47/heli/bradley gibs (fix-vehicles29): `ServerGib._gibName` (truth gibs' `name`) saved as
  `servergib.gibName`; `HelicopterDebris.ServerInit` OnFire + 480 s `OnCooledDown`
  (`item_physics::gib`). veh27 r1: ours' gibs now have gibName/flags 4 as vanilla's (scores once
  fix-tool2-pin's burst pairing is in). event_world heli/bradley not re-run.
- vehicles4's 2 lines (f658–659): physics; a ` gr=` IsGrounded column + pin would close them.

## Physics gaps

- Vanilla blocks line of sight to a PT boat 50cal rider that ours lets through (likely a bake
  miss: PT boat / turret part colliders). Measured in phase-terrainslice-s1
  (out/botfarm/hunt-9/s1, map 2000/2026): at vanilla +22.37 s, all three
  `IsVisibleSpecificLayers` rays (mask 1218519041) from 23131's eye (702.662, 5.669, -678.32)
  to the rider 24086 on InternalMountedDouble50CalTurretSeat 24221 are false: centre
  (701.166, 5.307, -683.328), position (701.233, 4.41, -683.292), eye (700.972, 5.67, -683.789).
  Ours' `IsPlayerVisibleToUs` returns true for the same pair (trace recipe: § Open, vehicles47 rider pose). Check: which
  collider the probe's `ClosestPoint`/`IsVisibleSpecificLayers` hits there in a vanilla
  `rsf.call` raycast, then whether colliders5.bin / the child-collider bake holds it.
- Root gap: bone poses for mounted seats. Vanilla animates the bones bone-parented seats hang
  on (horse saddle, bikes, craneoperator bone 3042214834); ours keeps the static frame. Behind
  known.txt V3 (bike seat eye), the skipped OverrideViewAngles (`rider_pose::face_anchor`) and
  the eye guard in `entity/bounds_eyes.rs` (`world_mounted_position`: a bone-hung seat keeps
  the old eye, an approximation). Posing the bones would retire all three.

## Probe recipe (short det capture, own clone)

`cp -a --reflink=always /srv/agents/work/rust-builds/26139947 /srv/agents/work/rust-builds/26139947-<x>`,
then from the worktree: `OUT=out/vectors/<sys> FRAMES=720 PORT=<free> SERVER_DIR=<clone>
TAP_BIN=out/tap-bin/<name> RSF_DET_RANDLOG=1 RSF_DET_INVOKES=0-720 RSF_SCENARIO=$PWD/data/scenarios/<sys>.txt
tools/locked.sh vanilla sh tools/determinism-run.sh` (~2–3 min, background); delete the clone
after. Vectors: `SYSTEM=<sys> … tools/locked.sh vanilla sh tools/vectors-run.sh` (same scenario,
writes data/vectors/; ~2 min for 1400 frames). A probe's `graph` needs `parentEntity.uid` for
a piece's vectors to reach its vehicle. A scenario near the shore meets static colliders (seat
clipping, dismount points): use open water (`rsf.spawnat … y 0`); a horse wants flat field (map
query: `(-45,100)`).
