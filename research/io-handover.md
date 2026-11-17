# Electricity handover (fix-io16)

Branch `fix-io16` (worktree `/srv/agents/work/rf-io6`) = fix-io15 0177c99a + the commit below
(merge origin/master once 0177c99a is on it). IO ports: `cargo test -p rsf-io --test vectors`;
IO world check: `RSF_IO_WORLD=<vanilla server.log> task io:world`. Docs: docs/server/DEPLOYABLES.md
§ IO graph, SearchLight, Igniter. Earlier work: git history of this file.

## Done (fix-io16)

1. **Wire `worldSpaceRotation` ulps** (igniter): `ballista::pose::entity_chain` now takes each
   level's rotation from `entity::bounds::transform_rotation` (the `StoredRotation` quaternion
   while it stands, i.e. `entity.spawn`'s `LookRotation`), not `Quaternion.Euler` of the networked
   angles. Igniter repro r1 (repro-io16): no wire rotation diff left. Also feeds CCTV aim/tick,
   igniter eyes, MLRS/ballista parents. `PlacedRotation` (DoPlace) is not in it yet: a placed,
   non-axis-aligned input may still be ulps off — check with a `place`d input before adding.
2. **Candle.Burn** (`electric/candle.rs`): UpdateInvokes from SetWantsOn, igniter Ignite, splash;
   lockstep → InvokeHandler (`invoke_actions` "Candle.Burn"), else ours' timer (jitter drawn first,
   site "Candle.Burn"). Restored lit candles burn only under lockstep (window phase unknown).
3. **SearchLight.aimDir** (`electric/search_light_aim.rs`): Save writes `autoturret.aimDir`
   (vanilla always does; ours wrote none), MountedUpdate's SetTargetAimpoint (Eyes 0,1.229,0 from
   the bundle). Not live-checked with a user aiming.
4. Bot verbs: `hose` (= `wire` with the hose tool), `rpci <prefab> <method> <i32> [0|1]` (Bool).
5. Repro scripts: `data/repro/sprinkler.txt`, `turret-power.txt`, `elevator.txt` (not run yet).

## Repro status (vanilla `BOTFARM_REPRO_RUN=repro-io16`, install 26139947-io, port 29315)

- igniter r1 (before items 2–3): 1/28 actions differ (missing `client_setjustattacked` in the last
  MakeConnection's window: one fewer igniter self-hurt, health 247 vs 246.5 — edge timing?),
  candle set 50 vs 49.93 (burn, now ported), searchlight `autoturret` absent (now ported).
- Rerun with items 2–3, then sprinkler, turret-power: NOT run (the rebuild raced the clippy
  build in the same target dir, "can't find crate"; rebuild alone first). Logs will land in `out/botfarm/repro-io16.run-{igniter,sprinkler,turret-power}.log`; state diff:
  `target/sim/replay statediff r<n>/window.end.sav r<n>/replay/ours.end.sav --idmap
  r<n>/replay/idmap.json --start r<n>/window.sav` under `out/botfarm/repro-io16/`). Rerun with
  `BOTFARM_REPRO_RUN=repro-io16 target/sim/botfarm repro run data/repro/<s>.txt --reset`
  (needs `repro up --server-dir /srv/agents/work/rust-builds/26139947-io --port 29315 --world
  bigmap` if it was shut down).

## Open (next)

- **Elevator / ElevatorLift: not ported at all** (Elevator.cs 503 lines, ElevatorLift.cs 253).
  OnDeployed (floor = below + 1, Reserved1 top flag, lift spawn at GetWorldSpaceFloorPosition with
  LiftRoot rotation), UpdateHasPower per slot (0/1 call, 2 power ≥ 5 → Reserved8 broadcast over
  Elevator-socket links), lift Reserved5 = IsPowered, Save floor/spawnedLift + lift
  owner/topElevatorHeight, Server_RaiseLowerFloor (IsVisible 3; Reserved1/2/6 for 0.7 s),
  RequestMoveLiftTo (LOS mask 2097152, LeanTween moveY linear over |dy| / LiftSpeedPerMetre,
  Busy on all, ClearBusy after +LiftEndMoveDelay; hurt trigger descending), Cleanup/kill cascade.
  Movement needs LeanTween's per-frame position on ours' frame grid. Run `elevator.txt` on vanilla
  first for the wire/state truth.
- Sprinklers/pumps: the pump needs a spot under water near the rally (no script yet).
- BIG_BROTHER: gated by `server.official` (off on private servers) — nothing to port.
  Reskins (`ComputerStation.Reskin_Preserve/Restore`): only via SprayCan reskin, ours'
  `signs/spray.rs` has no IO preserve; low priority.
- Clan score of the gearbox rotator (`AddClanScore`): not started.
- Gotcha: `wire` picks the nearest prefab by name; `clear 20` at the script's top; `entity.spawn`
  name picks need a unique stem (ours sorts, vanilla takes manifest order on exact ties).

## Install at merge

- No truth changes.
