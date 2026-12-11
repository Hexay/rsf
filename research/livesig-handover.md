# fix-livesig handover (2026-12-11)

Task (main): the `live_snapshot || live_save` PostServerLoad gates, checked against vanilla.

## Finding

- All three are PostServerLoad effects vanilla runs only on a save it loaded from disk:
  - crates/rsf-server/src/deployable/sam/heal.rs `post_server_load`: SamSite's static self-heal invoke.
  - crates/rsf-server/src/io/disk_fields.rs `post_server_load`: ContainerIOEntity's Open off.
  - crates/rsf-server/src/vehicle/owner.rs `post_load`: BaseVehicle.ClearOwnerEntry.
- So the question is "did vanilla load this save from disk", which is `SpawnPins.live_save`:
  tools/replay multi.rs passes `sel.from.is_some()` (a from-mark window, a running server's
  save), and vectors set it at bench build (vector/mod.rs).
- `persist::live_snapshot` is broader: any non-lockstep replay with wall-clock samples
  (multi.rs `frame_origin`), windowed or not. It would also skip a full-session replay booted
  from a save vanilla really loaded from disk.
- Change: each gate is `live_save` only. No regress entry loads a save without a from-mark
  window (data/regress: 0 of 265 non-det), so no bytes should move; det runs are lockstep
  (`live_snapshot` false) either way.

## Open

- The `live_snapshot`-only PostServerLoad gates make the same proxy choice: io/fog.rs
  `post_server_load`, io/spawn.rs (turret PostServerLoad branch; oil/life post_server_load_all),
  vehicle/boat_load.rs `check_invalid_boat`. Not changed: vectors have `live_save` without a
  frame clock, so these still run in a vector's pre load today, and switching them would move
  vector results.
