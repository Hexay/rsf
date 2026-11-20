# Port harness: turret known causes (harness7, 2026-11-20)

Branch `fix-harness7` from origin/fix-harness6 (9fe4d44f); not merged with harness6/master (known.txt is
being split per vector dir there: on merge, apply this branch's known.txt edits to `<dir>/known.txt`).
Baseline: vectors `617 pass, 171 known, 173 skip, 0 fail` (harness6 gate). Logs: out/harness7/.
Runner: scratchpad `harness7/vt.sh <log> [fn]` (locked build, `RSF_VECTORS_ALL=1`, nocapture); gate: `harness7/gate.sh`.

## Done

- **T4 ammo (9 → 2 left, both probe limit).** A restored turret's gun had no `Held`/`Magazine`
  (`persist::rehydrate::held` returned for non-player parents), so `gun()` was None and ours never fired;
  `SetAmmoCount` only updated a player's item. Fix: rehydrate turret guns (owner = turret, magazine as saved);
  `set_ammo_count` writes the owner's `LootInventory` item when the owner has no `PlayerInventory`
  (autoturret's own `set_count` removed). Firing now exposes T6 on 6 of the 7 (retagged T6) and T1 on 1
  (#72299). Left: #267411, #84526 — `HasReserveAmmo` reads `totalAmmo`, not recorded by the probe (legend reworded).
- **T3 username (6 → 2).** `privilege::save::pooled_name_ids` (shared with BuildingPrivlidge) for turret
  users; the vector bench primes `NameIdPool` from the pre saves' user lists (vanilla's pre save pooled them).
  Left: ScanQueue #108777, #85878 (behind T5 state; not re-checked).

## Open (priority)

1. **T6 scarecrow save (8 + 6 retagged).** Ours damages the scarecrow correctly (debug: health 200→171.00497
   = vanilla's), but the post save's `basePlayer.metabolism.{bleeding,health}` stay at pre. Vanilla
   `BasePlayer.OnAttacked` (BasePlayer.cs:17262) adds `bleeding += total*0.2` for NPCs too, and
   `PlayerMetabolism.Save` (PlayerMetabolism.cs:529) writes `health = owner.Health()`. Tried: writing both
   into the NPC's `Restored` record (npc/damage.rs, combat/hurt.rs set_health): no effect → the scarecrow's
   save takes metabolism elsewhere (likely `entity/save_player.rs:42` `combat::metabolism::save` from the
   `Metabolism` component + `metabolism::send::health`, i.e. it has a `Player`). Next: confirm which path,
   put bleeding on that `Metabolism` and make its health read the NPC's `Combat.health`.
   Kill (#111885, #122523, #137117): vanilla keeps `basePlayer.heldEntity` (svActiveItemID) and empties the
   belt; ours clears heldEntity (`npc::corpse::strip`) and keeps the belt (strip clears the `Restored`
   record; the belt save likely comes from a `PlayerInventory` too).
2. **T5 timers (10): probe limit.** Every case = the turret's trigger contents absent from pre (players in
   `targetTrigger.entityContents` not in the graph; e.g. #70917 IsAuthed 1106/1409/1194, none in pre).
   Fix: turret-target.toml `graph += ["targetTrigger.entityContents"]`, `state += totalAmmo` (T4), recapture
   (harness6 cap.sh recipe; own TAP_BIN/clone/port). Seq ids may shift: re-key known.txt.
3. T8 Ignore (2), T9 elevator (2), map-sentry rcEntity.password (#10092, 1), T7 ulps (4): not started.
4. Hand invokers (TargetTick, TargetScan, SetTarget, FireGun) and stale-id cleanup: not started.
5. T1 observation: filtered `RSF_VECTORS=AutoTurret.UpdateAutoTurretTick.RunJob` passes the T1 entries;
   the unfiltered run fails them (callee recording depends on what ran before).

## Files read

- AutoTurret.cs:1825 Reload, 1947 EnsureReloaded, 1778 HasReserveAmmo, 2146 TargetTick, 2333 TargetScan,
  1569 SetTarget, 1660 FireGun, 2700 Save (users: Pool.Get PlayerNameID). Item.cs:1852 ammoCount = contents+1.
- HeldEntity.cs:551 PostServerLoad → InitOwnerPlayer. BasePlayer.cs:17262 NPC bleed.
- ours: persist/rehydrate.rs:95 held, guns/magazine.rs:95 set_ammo_count, vector/scope.rs:139 build_nodes,
  vector check stops at the first differing node (rsf-vectors check.rs:137) — a turret diff hides the gun's.

## Results

Gate at 93728112 (out/harness7/g-*.log, local `REMOTE_SLOTS=0`): vectors `621 pass, 167 known, 173 skip,
0 fail` plain and `RSF_VECTORS_SHUFFLE=7`; `--test server` 590 pass; 13-package clippy clean; porttags lint 0
missing. Filtered regress (worktree replay, -j 2): turret-flap-s12, turret-hostile-s7, life5-tod,
siege-anchor-s12 all PASS (out/harness7/regress.log). Not merged with origin/master (cc14a888, per-dir
known.txt): successor merges, applying this branch's known.txt edits to sentry-target/ and turret-target/known.txt.
No vanilla boots, clones or tap-bin made.
