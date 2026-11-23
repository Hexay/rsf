# Core handover: Bench gaps (round 6, fix-bench-gaps)

Index and conventions: research/core-handover.md.

Bench 1741/203/496/0 at the start → 1749/202/494/0 (pass/known/skip/fail).
Pushes: 5b241bf33, 4a2f0f907, 86986786e, 134e357cf, then the Task 2 redo with the dedupe and the
StartBeingDemolishable claim. Every push was byte A/B'd against a control; all identical apart from coverage.

Claims (41 in push 1, then):
- Hurt (3). Vectors recaptured after the probe-trace fix: a killed entity now resolves to its net id at flush
  (`probe::trace::note_killed`, so it no longer shows up as `"e<id>"`).
- `BaseCombatEntity.set_LastAttackedDir`. The component was folded into CombatState (wide A/B, 25 entries).
- `BaseCombatEntity`/`BaseNetworkable`/`DecayEntity.ResetState`, `DecayEntity.StartBeingDemolishable`.

Task 2. `block::set_flag` is gone. Starts go through `base::flags::set`, stops through `block::stop_flag`
(`set_local` + NetworkDirty).
- The extra packet in the first try came from the placement-window close being pinned twice:
  - `stream_pins.window_closes` is inferred from the next snapshot, so it's late (34257 at 104.33);
  - the clock pin `demolish_stop` sits at 74.79;
  - vanilla's probe has StopBeingDemolishable at load +69.57.
- `arm_window_closes` now skips a stream close when a recorded clock pin covers it.
- Vanilla sends no packet at the stop because SendNetworkUpdate queues subscribers only. Ours'
  admission does the same.

Open:
- Streams with no clock pins: clocks3-loot-s30's uid 32037 closes (flags 256/128 at 17.36) are stream-inferred.
  Its A and B streams are identical, but vanilla's only StopBeing in that window is for 35190, so the close is
  suspect. Recapture with the invoke probes rather than special-casing a change-only stream. building-demolish-s1,
  social2-demolish-s30 and build2-portal have no window closes.
- `BaseEntity.ResetState` is an untagged helper (`entity/networkable_port.rs`). Its TODO(exact) holes are
  parentEntity, ResetSyncVars and _spawnable. Claim it once those are filled.
- HasBrain is read-only: false for players and non-brain prefabs. NPC brain hosts aren't modelled.
- Load gaps (still skip): basePlayer.heldEntity, buildingBlock model/colour, SleepingBag favourite/compass
  (saved::Disk), IsBuildingBlockedBy*, gestures, radiationLevel.
