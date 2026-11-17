# Electricity handover (fix-io17)

Branch `fix-io17` (worktree `/srv/agents/work/rf-io6`) = fix-io16 54d833b6 + the commit below
(merge origin/master once 0177c99a is on it; it was not on 2026-11-17). IO ports:
`cargo test -p rsf-io --test vectors --test prefab`; IO world check:
`RSF_IO_WORLD=<vanilla server.log> task io:world`. Docs: docs/server/DEPLOYABLES.md § IO graph,
Igniter, Elevator, ProcessQueue budgets. Earlier work: git history of this file.

## Done (fix-io17)

1. `PlacedRotation` (DoPlace, `building/spawn.rs`) also inserts `StoredRotation` (the stored
   quaternion stands while the Transform's euler is unchanged), so wire/pose chains of placed
   blocks take the exact quaternion like `entity.spawn`'s.
2. FlasherLight, AudioAlarm → rsf-io `Kind::Plain` (consumption 1; neither overrides anything
   server-side). Turret-power repro: ours refused the turret → flasher MakeConnection (no node),
   so outputs/inputs/powerOrder/rcEntity were absent in the state diff.
3. Elevator / ElevatorLift port (rsf-io `elevator.rs`, host `deployable/elevator/`): see
   DEPLOYABLES.md § Elevator. Not checked against vanilla yet (below).
4. Igniter's missing `client_setjustattacked`: cause found, not a port gap. Vanilla's
   `IOEntity.ProcessQueue` is wall-time budgeted; the generator is queued twice on a connect
   (MarkDirty + OnCircuitChanged) and the second `UpdateOutputs` lands a frame later, so the
   igniter's InvokeRepeating re-adds after its first fire (probes: UpdateFromInput 14.49/14.82,
   16.49/16.59, each followed by IgniteInRange). Ours drains the queue in one frame. The tap's
   RSF_DETERMINISM now unbudgets IO queues too (`tools/tap/src/WorkQueues.cs`; botfarm runs
   without determinism, so repro igniter keeps this diff).
5. `io/wire.rs`: debug lines (`rsf_server::io::wire`) name the failing WireStarted /
   MakeConnection check. `data/probes-io.toml`: Igniter/Elevator probes for `repro up --probes`.

## Repro status (vanilla `BOTFARM_REPRO_RUN=repro-io16`, install 26139947-io, port 29315)

- igniter r5: 4/29 differ: 2× MakeConnection missing `client_setjustattacked` (item 4), kit
  `destroy` noise, `moveitem` extra `updateloot` (the furnace Fill; new, not looked at).
- turret-power r4 (before item 2): 5/29 — kit noise + the missing `targetacquired` (item 2).
  r7 (with item 2, offline rerun: the in-run replay was CPU-starved and timed out; the repro dir
  has no map, pass `--map out/botfarm/ai7/vanilla/proceduralmap.2000.2026.289.map`): turret and
  flasher state now equal; left: kit noise + vanilla's `effect targetacquired` at the
  turret → flasher MakeConnection (the powered turret acquiring the bot; ours' turret target
  scan, `clocks/sentry/` / TURRETS.md, does not run for player turrets) — next.
- sprinkler r6: 2/26, kit noise only — but the barrel never gets water: water can't be given
  (`give`/`fill` → "item not found"). Needs a water source (pump under water, catcher in rain).
- elevator r6: no floor placed on either server: the bot's DoPlace fails IsActiveItem (ours'
  validate: `active item Some(0)`) right after `give` + MoveItem to the belt. Fix the bot's
  active-item handoff for `socket` after `give` (other scripts take the kit's item), then rerun
  for the lift's wire truth (position networking while moving, tween first frame).

## Open (next)

- Elevator truth run (above); then the lift's hurt trigger, VehicleTrigger, MaxFloor/OBB socket
  checks, lockstep invokes for ClearBusy/ClearDirection.
- IO classes without a Kind (truth entities.json, IOEntity chain): Chandelier, StrobeLight,
  StringLights, ChristmasLights, NeonSign, DigitalClock, SpookySpeaker, TeslaCoil, FogMachine,
  SnowMachine, LaserLight/DiscoFloor/AudioVisualisationEntityLight, PressurePad, LaserDetector,
  SmartSwitch/SmartAlarm/StorageMonitor, Fridge, WaterPurifier(s), FluidSwitch, industrial set.
  A wire to any of them is refused by ours (no node).
- BIG_BROTHER: gated by `server.official` — nothing to port. Reskin preserve: low priority.
- Clan score of the gearbox rotator (`AddClanScore`): not started.
- Gotchas: `wait 3000` after `clear 20` (the rally's network groups reach the bot late);
  `wire` picks the nearest prefab by name; `entity.spawn` name picks need a unique stem.

## Install at merge

- No truth changes. Tap rebuild (`tools/tap`, WorkQueues.cs) for RSF_DETERMINISM users.
