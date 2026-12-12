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

## fix-livesig2

- Vector capture (tools/vectors-run.sh → determinism-run.sh) boots vanilla's save once, then
  `pre` = Save(forDisk) at the probed call. Mid-run vectors: a running server's state, no
  PostServerLoad pending. Load-path vectors (*-load, PostServerLoad fns): state at the call's
  entry, before it ran. Either way the bench's pre build (vector/scope.rs `build_nodes` →
  `persist::load::spawn_records` → `post_load`) must not apply PostServerLoad effects, so the
  vectors' `live_save = true` is right. The call under test runs through the emit table, not
  our gated port fns.
- So the four `live_snapshot`-only gates were the bug (false in a vector: no frame clock):
  io/fog.rs `post_server_load`, io/spawn.rs (turret branch; oil/life), vehicle/boat_load.rs
  `check_invalid_boat`. All now `live_save`.
- `task vectors` before/after (on c36047ca7): 2554 pass, 298 known, 452 skip, 56
  fail-unmodelled, 0 fail both; no per-fn tally moved.
- After fix-detclocks7 lands, `persist::live_snapshot` has no reader left; delete it then.
