# Port harness: T6b held kills, T10 extractor (harness9, 2026-11-20)

Branch `fix-harness9` from origin/fix-harness8 (d24fd3dd). Base: research/harness8-handover.md.
Logs: out/harness9/. Scratchpad `harness9/`: `vt.sh <log> [fn]` (vectors, all outcomes), `gate.sh`,
`reex.sh` (rsf-vectors tests + re-extract both harness6 captures + install), `rowsteps.py` (Unity
xorshift steps per rand-log row; `<pre state>` arg = positions from it).

## Done

- T6b fixed (3 kill vectors + 2 TargetTick) and T13 (2 FireGun) with it. Vanilla
  (NPCPlayer.cs:581 CreateCorpse): `TakeFrom` moves main/wear/belt to the corpse
  (`ItemModEntity.OnParentChanged`: a `playerOnlyEntity` item's held entity dies there, else
  `ParentToPlayer`), corpse `Spawn` (`BaseCorpse.SetupRigidBody`: 6 draws), main and belt `Clear` →
  `Item.Remove` → `ItemModEntity.OnRemove` → `heldEntity.Kill()` (not DoRemoves), then `ApplyLoot`.
  Ours (npc/corpse.rs): `kill_held` at both points (`npc::items` = live or saved container),
  `corpse_launch`'s draws after `server_init` (the launch itself is not simulated: TODO), `ApplyLoot`
  moved after the spawn (was before it: draw order). `corpse_launch` now also draws under a lockstep
  `Shared` stream (was: means unless recorded) — affects player/animal corpses in lockstep replays.
- T10 fixed (extractor, crates/rsf-vectors/src/extract.rs `take_kids`, test tests/nesting.rs). Cause:
  the tap's snapshot walks call probed getters (EntityRef.Get → IsValid, get_IsBeingControlled):
  the post walk's calls are written at the caller's depth (Finish decrements before the walk),
  before it, with a larger seq, and took its callees; the pre walk's land as its first callees.
  Now: callees = deeper records with seq > the record's; same-depth records with larger seq are
  dropped (post walk); as many leading callees as the post walk had, same fns, contiguous seq, are
  dropped (pre walk). Tap-side fix (no probes while ProbeState walks) not done: a recapture would
  make the heuristic moot.
- Re-extracted out/harness6/{sentry-target,cap-turret-target}/probe.jsonl (no recapture; --cap 24
  --per-shape 2) into data/vectors/server/{sentry-target,turret-target}. Turret-target RunJob's
  selection changed (5 ids out incl. kill #137117, 5 in); sentry ObjectVisible 4 → 8 (skip: signature).
- `RSF_VECTORS_RANDLOG=<dir>`: ours' draw log per vector (vector/scope.rs; tests/vectors.rs header).
- known: 49 lines fixed (T6b 5, T13 2, T10 13, T2 16, T1 13 — T1/T2 were the same walk artifact).
  New/retagged: TargetScan #51716 T5 (now non-partial: same "vanilla Ignore, ours none"),
  T14 (#68714, #68720, #68733, #68726): vanilla body IsValid(null) callees, e.g. TargetTick →
  OnTargetSeen → AimOffset → TryGetActiveShield → GetHeldEntity (EntityRef.Get); ours' aim_offset
  skips the shield check. T15 (#70242): ours' TargetTick makes a second TryGetAttachedWeapon callee.

## Results

- Gate at 6050763b (`REMOTE_SLOTS=0`, out/harness9/g-*.log): vectors `762 pass, 176 known, 494 skip,
  0 fail` plain and shuffled 7; `--test server` 597 pass; clippy 13 clean; porttags 0 missing.
- After merging origin/master f9a217a1 (9d841c2e): vectors `770 pass, 181 known, 492 skip, 0 fail`
  plain and shuffled; `--test server` 600 pass; clippy, porttags clean.
- Filtered regress at 6050763b (worktree replay, -j 2; out/harness9/regress.log): turret-flap-s12,
  turret-hostile-s7, deaths-npchits-s14, deaths2-npchits-s9, combat-kill-s3, deaths4-corpseorder-s8,
  sja3-npcshots-s25, events27-halloween, physics-corpse-settle, inv3-corpseuids-s8: 10 PASS.
- No vanilla boots, clones or tap-bin made.

## Next

1. T14: port AimOffset's TryGetActiveShield (BasePlayer.cs:6250) with is_valid callees; TargetScan's
   leading IsValid(null) (68714) unexplained.
2. T15, T5 (probe limit: trigger contents), T11/T12 (SetTarget), T8, T9: not started.
3. NPC corpse launch physics (item_physics::settle) not simulated.

## Files read

- NPCPlayer.cs:581 CreateCorpse (Scarecrow: CopyInventoryToCorpse, KeepCorpseClothingIntact, no
  TakeChildren). LootableCorpse.cs:136-190 TakeFrom. BaseCorpse.cs:195-256 SetupRigidBody draws.
- ItemModEntity.cs:51 OnRemove, 107 OnParentChanged. ItemContainer.cs:749 Clear; Item.cs:1271 Remove.
- PlayerInventory.cs:1622 Strip. AutoTurret.cs:2146 TargetTick, 2333 TargetScan, 2752 AimOffset,
  1593 OnTargetSeen. BasePlayer.cs:6178 GetHeldEntity, 6250 GetActiveShield. EntityRef.cs:54 Get.
- tools/tap/src/ProbeTap.cs:117 Prefix, 217 Finish; ProbeValue.cs:149-155 (walks invoke getters).
- out/harness6/sentry-target/probe.jsonl ~67790 (#67801), ~68720 (#68733); det-rand.jsonl 3703-3724
  (vanilla draws of #111885: aim 2, damage 1, corpse 6, loot 22, effects 2).
