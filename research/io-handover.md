# Electricity handover (fix-io15)

Branch `fix-io15` (worktree `/srv/agents/work/rf-io6`) = origin/master dbdd5ca0 + the commits
below. IO ports are checked by `cargo test -p rsf-io --test vectors` (`RSF_IO_VECTORS=<absolute
dir>` runs one). IO world check: `RSF_IO_WORLD=<vanilla server.log> task io:world`. Earlier work:
git history of this file. Docs: docs/server/DEPLOYABLES.md § IO graph, CCTV, ComputerStation,
SearchLight, Igniter.

## Done (fix-io15, 9313181c)

1. **CCTV ServerTick** (`electric/cctv_tick.rs`): lerp + `Locked` = IsObstructedByGeometry on a
   viewed non-static camera. Only cameras with `rcControls` != None are queued (`skipMoveUpdate`):
   fixed cameras never tick. Check `data/repro/cctv-wired.txt` (r12): PTZ ends Locked, fixed not,
   both as vanilla's window.end.sav; before the queue fix ours locked the fixed one (r11).
2. **ComputerStation**: ShouldDrainBattery (ComputerStationIO drains only while the station is On,
   `Io::world.stations_on`, `computer::sync_drain`); AddRemoteVoiceListeners (`conn/voice.rs`).
3. **Igniter** (rsf-io `igniter.rs` + host `electric/igniter.rs`) and **SearchLight** (consumption
   10, Hurt(25) on HasPower while flickering). Check `data/repro/igniter.txt` (r13): 0/29 actions
   differ; igniter/furnace/candles/search light equal at window end.
4. Bot verb `front <prefab> <dist>` (teleport in front of an entity, face it).

## Findings

- Deployed station mounting: vanilla refuses every mount at (-259, 437) on the bigmap window
  (something there fails AttemptMount's LOS trace); (-253, 438) works. Static stations cannot
  AddBookmark (`!isStatic`). Server_SetID needs a cupboard auth (CanChangeID): the repro uses
  Server_AdminUpdateIdentifier (moderator). An unwired station dismounts on the first input.
- Debug print trap: `debug.debugdismounts` lines come from RPC_WantsDismount too, not only mounts.
- Gap (vehicles area): ours does not port AttemptMount's LOS trace / maxMountDistance check
  (`vehicle/mount.rs`, the pin decides); unpinned ours mounts from 4 m.
- Wire `worldSpaceRotation` 4–5 ulps off for a non-axis-aligned spawned input (igniter r13);
  `wire_check::handle_direction` over the spawn's LookRotation. Not fixed.

## Open (next)

- Elevators, sprinklers/water pumps, auto turret power: not checked live yet.
- Clan score of the gearbox rotator (`AddClanScore`): not started.
- BIG_BROTHER achievement, reskins: not ported.
- Gotcha: `wire` picks the nearest prefab by name; `clear 20` at the script's top.

## Install at merge

- No truth changes.
