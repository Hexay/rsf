# Vehicles port — handover (system 8 of research/porting-plan.md)

Branch `fix-vehicles`, worktree /srv/agents/work/rf-veh. Status and design: docs/server/VEHICLES.md
§ Engines and fuel. Method list: `task rsre -- packet vehicles` (out/packets/26139947/vehicles.md;
gotcha: it marks all of MotorRowboat ported from one type tag at dismount_pos.rs:158, and lists the
ported car_damage.rs PropagateDamageToModules as unported).

## Done (family 1: ground engine core)

- crates/rsf-vehicle: fuel system, engine state machine, ModularCar/Bike/Snowmobile input and
  requirements, car getters, VehicleModuleEngine perf/fuel. Vectors: `task vectors`.
- Server: fuel-powered Bike + Snowmobile run it (`vehicle/engine/`). No regress entry moved; no
  pin existed for engines/fuel (vehicle flags and fuel were never pinned), so none removed.

## Capture recipe

`SYSTEM=vehicles FRAMES=3200 PORT=29540 OUT=out/vectors/<x> VEC_OUT=out/vectors/<x>-vec
SERVER_DIR=<private clone of the 26139947 install> TAP_BIN=out/tap-bin/veh RSF_PROBE_MAX_MB=3000
tools/locked.sh vanilla sh tools/vectors-run.sh` (~5 min, ~450 MB probe log: delete after).
Gotchas: probe `like` copies state/graph/statics/clock/rng/invokes but NOT `watch` — repeat it;
per-fixed-step getters run thousands of times, keep caps ≤ 20 or the 1 GB default truncates.
`RSF_VECTORS_DIR=<dir> cargo test -p rsf-vehicle --test vectors` checks a fresh capture.

## Next, by value/effort

1. Modular car on the server: port `EngineStorage.RefreshLoadoutData` (parts → isUsable, boosts)
   with vectors, then run the car model (`car::*` already verified) from `vehicle/engine/`.
2. World check: mirror `rsf.input` / `rsf.fuel` / `rsf.dumpveh` and `rsf.call AttemptMount |
   EnsureDismounted` in ours (`scenario.rs` is at 300 lines: put them in `vehicle/engine/`), then
   diff the `[rsf-tap] veh` lines per frame like event_world (docs/server/HELI.md).
3. Extract `WaterloggedPoint` local positions in truth (stage privately; never overwrite
   out/truth) and test there.
4. Feed live throttle/steer/brake into `update.rs` UpdateClients (today resting constants).
5. Helicopters (PilotInput, PlayerHelicopter.DecayTick, BaseHelicopter.DelayedImpactDamage),
   boats/sub (rowboat EngineToggle, WaterVehicleDecay; their EntityFuelSystem vectors already
   skip as "owner not ported"), trains (throttle stepping, DecayTick, ApplyCollisionDamage),
   Bike/Snowmobile decay, Bike.DoCollisionDamage. Physics (WheelCollider, buoyancy) stays pinned.
