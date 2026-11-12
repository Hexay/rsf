# Vehicles port — handover (system 8 of research/porting-plan.md)

Branch `fix-vehicles11` (origin/master merged), worktree /srv/agents/work/rf-veh11. Status and
design: docs/server/VEHICLES.md § Engines and fuel, § World check. Method list:
`task rsre -- packet vehicles`.

## Done (fix-vehicles11)

- Gate: regress combat5-flame-s26 / vehicles3-deepsea (one window, hunt-7 s26) were 57 > 56: the
  DPV set `Reserved6` (asleep, unmounted) 0.5 s after its spawn, an extra entity update each,
  which shifted one AntiHack rejection into `rpc_wantsdismount`. Vanilla's DPV stays awake all
  window. Without a pin the body's sleep now leaves the flag as it is: back to 56, no accept.
- World check `task vehicles:world` 21910 → **24865/25208**: the census keyed the heli's
  `UpdateNetwork` jitter by vanilla's net id (3637), ours is 3623, so ours ran on unpinned draws
  (`census::VanillaIds`, `census_key`). Also: first dump's flags pinned back to the spawn's second
  step; `IsGrounded` one-step wheel contact delay after `TryWakeWheels`.
  out/vectors/vehicles is now the det-invokes capture (the old one was removed).
- `task vehicles2:world` **4611/4611** (pedal bike, tugboat, DPV): pl2 now starts in the tug's
  wheelhouse (vanilla's tug killed it under the deck; on the roof the driver seat is not visible,
  so `GetIdealMountPoint` skipped it); DPV `SteerInput` 0 not −0; scenario bots run
  `BasePlayer.ServerInit`'s metabolism `Reset` (the pedal bike's fuel is the driver's food).
- `entity/invoke_actions.rs`: invoke_handler.rs's action dispatch (it was over 300 lines).

## Open

- Left in the vehicles world check is physics only (VEHICLES.md § World check): h2's 25 m fall
  (463 lines) and h1's resting tilt f66–69 (4). Needs the heli rigid body / `WheelCollider`
  contacts (research/physx-stage14-vehicles.md) or a tap pin of per-wheel `isGrounded`.
- `VanillaIds` is set by `tests/vehicle_world.rs` only. Other scenario world checks (event_world
  harness: trains, io, farming, …) key DoTick jitter by our ids too; set it in `run_scenario` if
  their tagged spawns' ids differ from vanilla's. The bots' metabolism `Reset` adds
  `MetabolismAttribute.Reset` draws to every scenario world check: re-run them before trusting
  old scores.
- No vectors for the human fuel or DPV ports (the oracle has no driver-metabolism or DPV nodes):
  only the world check covers them.
- Not started: hot air balloon remainder, AttackHelicopter, horses, PlayerBoat, Kayak, MLRS, siege
  engines (recon: out/packets/26139947/vehicles.{md,json}).

## Probe recipe (short det capture, own clone)

See git show a470e268:research/vehicles-handover.md § Probe recipe. The full captures are the
commands in the scenario headers (`RSF_DET_INVOKES` is required for the world check's invoke
order); a vehicles2 run takes ~2.5 min. The own clone 26139947-veh11 was deleted: make a new one.
