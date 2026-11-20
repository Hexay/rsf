# Port harness: turret T6 scarecrow save, hand invokers (harness8, 2026-11-20)

Branch `fix-harness8` from origin/fix-harness7 (c2836e61). Base: research/harness7-handover.md.
Logs: out/harness8/. Runner: scratchpad `harness8/vt.sh <log> [fn]`; gate: `harness8/gate.sh`.

Merged origin/master 3b378600 (harness7 landed) at start.

## Status

- T6 cause found: a restored NPC's disk save (`persist::disk::npc_player`) re-emits its loaded
  `DiskOnly` basePlayer wholesale (metabolism, all containers); only flags/held/modelState were live.
  Port bugs, fixed: bleeding onto the DiskOnly metabolism (`npc::disk_state::add_bleeding`, from
  `npc::damage::on_attacked`), `metabolism.health = Combat.health` in npc_player, `corpse::strip`
  also clears the DiskOnly containers and keeps `heldEntity` (vanilla Strip never touches
  svActiveItemID; both NPC types' ShouldDropActiveItem = false).
- Exposed next: `ScarecrowNPC.unHostileTime` — ours wrote the BaseCombatEntity field for an NPC;
  vanilla's NPC is a BasePlayer → `State.unHostileTimestamp`. Fixed: `combat::state::state_userid`
  (restored NPC's saved userid keys `UnHostile`).
- Hand invokers added (autoturret/vector.rs): target_tick, target_scan, set_target, fire_gun.
  Surfaced and fixed: `SetTarget`'s `nextShotTime += 0.1f` is the float literal widened
  (`scan::RETARGET_DELAY`); turret-brain callee records had no `ent` (Brain is now a `ProbeHost`,
  `with_brain` sets the host).
- Surfaced, open:
  - T10 extract limit: TargetTick's vanilla `calls` are empty — the tap writes some
    `BaseNetworkableEx.IsValid` skip records inside TargetTick at depth 1, and the extractor
    (rsf-vectors extract.rs:51 `take(pending[depth+1])`) hands them TargetTick's depth-2 kids
    (out/harness6/sentry-target/probe.jsonl lines 67795-67819). Fix: a skip record takes no kids
    (then TargetTick is `partial`), re-extract + re-key known.txt.
  - T6b kill: vanilla kills the belt item's held entity (BaseMelee/GrenadeWeapon) inside the death
    (CreateCorpse containers `Clear` → Strip's `ItemManager.DoRemoves` → `Item.DoRemove` →
    heldEntity.Kill); ours keeps it to the next frame's KillMessage cascade. Fix in
    `npc::corpse::strip`: kill the record's main then belt items' `heldEntity` ids (proto
    `Item.held_entity`) in order, before clearing. Touches regress (destroy timing) for NPC deaths.
  - TargetScan nextShotTime +1 behind (8): T5 (trigger contents not in pre → ours returns early).

## Results

- T6 (14 known): state fixed on all 14; 11 now fail first on an older call-record cause
  (sentry RunScheduledTick 6 → T2, turret-target RunJob 5 → T1), 3 kills → T6b.
- Hand invokers: TargetTick 15 (13 T10, 2 T6b), TargetScan 24 (2 pass, 14 T5, 2 T10, 2 T11 …
  see sentry-target/known.txt), SetTarget 4 (2 T11, 2 T12; nextShotTime fixed), FireGun 8
  (6 pass, 2 T13).
- Gate at 8be76626 (out/harness8/g-*.log, `REMOTE_SLOTS=0`): vectors `667 pass, 209 known, 478 skip,
  0 fail` plain and shuffled 7; `--test server` 594 pass; clippy 13 clean; porttags 0 missing.
- After merging origin/master 7ce32347 (c1feed87): vectors `709 pass, 229 known, 490 skip, 0 fail`
  plain and shuffled; `--test server` 597 pass; clippy and porttags clean.
- Filtered regress (worktree replay, -j 2; out/harness8/regress.log): turret-flap-s12, turret-hostile-s7,
  deaths-npchits-s14, deaths2-npchits-s9, events27-halloween, sja3-npcshots-s25, combat-kill-s3,
  deaths4-corpseorder-s8: 8 PASS.
- No vanilla boots, clones or tap-bin made.

## Next (priority)

1. T6b (3 + 2 TargetTick): kill held entities in `npc::corpse::strip` (above).
2. T10 (15): extractor skip-record depth fix + re-extract sentry-target, re-key known.
3. T11/T12/T13, T8 Ignore (2), T9 elevator saves: not started.

## Files read

- BasePlayer.cs:17219 OnAttacked (NPC bleeding += total*0.2*clot).
- ours: entity/save.rs:44 save chain (Restored clone, then `save_player` only with a `Player`),
  npc/corpse.rs:121 strip (clears Restored containers + heldEntity), npc/damage.rs on_attacked/hurt.
- persist/disk.rs:137 npc_player (DiskOnly basePlayer re-emitted), npc/spawn.rs:83 restored NPCs
  (Restored + DiskOnly, no Player). BasePlayer.cs:12225 OnDied → CreateCorpse → Strip;
  NPCPlayer.cs:581 CreateCorpse (TakeFrom, Clear but wear); PlayerInventory.cs:1622 Strip.
- BasePlayer.cs:15165 MarkHostileFor (State.unHostileTimestamp); BaseCombatEntity.cs:838.
- AutoTurret.cs:1569 SetTarget (`+= 0.10000000149011612`), 2333 TargetScan, 2146 TargetTick.
- rsf-vectors check.rs:230 compare_calls, extract.rs:40-90; probe/host.rs ProbeHost.
