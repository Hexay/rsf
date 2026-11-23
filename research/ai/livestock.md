# Livestock FSM host (fix-livestock)

Round 6–7. Goal: rsf-server runs vanilla's `LivestockAnimalFSM` (rsf-ai `livestock_fsm`) per herd
animal and replaces the HerdTap pins. Today it runs in **shadow mode** beside the pins, which still
drive the bytes.

## The task (from the round-6 brief)

- A livestock brain host implementing `livestock_fsm::env::BaseStateEnv` (MoveToTarget, Flee,
  PlayAnimation(RM), Hurt stagger, PlayServerAdditive) and `LivestockEnv` over livestock/* (herd,
  husbandry, trust, familiarity, overgrazed, sync), plus rsf-ai's `LifeEnv`/`HerdEnv`/`TrustEnv`.
- It replaces pins `clock_ticks.herd_state` (FSMComponent.SetState), `clock_ticks.herd_flag`
  (LivestockAnimal.SetGrazing/Drinking/Sleeping/Mating/Resting/Frisky/LyingIn), likely `herd_familiar`
  (OnPlayerSensed/AddFamiliarity) and `overgraze` (OvergrazedArea.MarkOvergrazed); `herd_pose` (save
  cache) and `needs`/`dung` stay until their own ports are wired.
- Risk: livestock-herd, herd2-savepose and misc15-familiarity move; needs the FSM's Random draws as
  per-site streams (rng-census memory) and the herd's navmesh agent (unbatched MoveInternal).
- Slice plan: (1) shadow + trace, (2) reached env leaves, (3) switch the -r3 animals to the FSM once
  the trace matches; retiring the original pins is main's push. Slice 3 must walk the herd: the
  herd_state pins step livestock between marks, so a predator's DoDamage range check misses them.

## Shadow mode

- Code: crates/rsf-server/src/animal/brain/livestock/. Thread-local `SHADOW` (never a Resource: a new
  one reorders bevy iteration), reads `&World` only, drops flag/RPC writes, own navmesh, per-animal
  copy of its draws.
- Flags: `+rsf.livestock data/ai/livestock-26139947.jsonl +rsf.livestock.shadow <dir>
  +rsf.livestock.navmesh out/regress/<e>/window.navmesh +rsf.livestock.native <libRustNative.so>
  +rsf.livestock.ai data/ai/prefabs-26139947.jsonl`. Trace: `<dir>/<entry>.jsonl` (van / ours /
  unported / hit / target / arrived lines).
- Tools (out/livestock/, untracked): shadow.sh (`LIVESTOCK_DATA`, `SHADOW_EXTRA`, `--no-build`),
  score.sh (default path + `+rsf.framegrid 1`; `SCORE_E` overrides the entries), cmp.py, onoff.sh
  (one entry per call), ab.sh `<base> [b-rev]` (`AB_EXTRA` entries; control first).
- Restore: each animal's first `herd_mind` at/after the save; FSM clock from `_lastTickTime` /
  `nextRefreshTime`; owner timers raw; state names from the InitShared record. Navmesh-ready pin = the
  animal's first vanilla exit. `fsm_skip` (rand.jsonl) skips a pass. Draws come from rand.jsonl's call
  records (`ent`), since single-session pins carry no draw tags. Needs are pinned from `clocks::needs`.
- Gates compare `Time.time` as f32 with no epsilon (`Ls::nav_ready`, `Animal::started`).
- Hurt hook (livestock/hurt.rs, from combat/structure.rs for brainless entities), vanilla's order:
  NoteAttacker, SenseComponent.Hurt, `livestock_fsm::hurt` (TurnAndRun/Hurt triggers, ShouldStagger),
  then `LivestockAnimal.Hurt`'s owner side (defence.rs over a shadow `DefenceEnv`: RememberAggressor,
  AlertHerdOfDistress → mates' OnHerdMateHurt/Spook, queued and run per mate after the victim, since
  it is Hurt's last call). No RNG on that path. Mate order is ours' net id vs vanilla's
  `Query.Server.GetBrainsInSphere` (OwnEnv TODO(exact)); per-mate effects are independent.
- `lend` refreshes `lastAttackedTime` from the world each pass (`brain::host::last_attacked_of`).

## Gotchas

- Without `+rsf.livestock.ai` the shadow has no senses: the tick and hurt hook use the world's `Ai`,
  absent without `rsf.ai` (which starts the brains). Before 8b4dcc0ea no traced entry ran senses.
- Senses' team comes from data/ai/livestock-26139947.jsonl `Senses.team.*` (ai-gen2-fill, fix-truth-gaps).
  Without it every stance is Ignore, TrySetTarget fails and Flee ends the tick it starts.
- gen2.json's other sense params equal the defaults for Cow/Sheep (vision 6/30/60, cone 100/30, touch
  6, cooldowns 5, forget 30); hearingRange/fireDetectionRange have no consumer.
- ReturnToHerd's record has minSpeed 4 > dependentMaxSpeed 1: `Mathf.Clamp(int)` (min wins), rsf-unity
  `clamp_int`, not Rust `clamp`.
- livestock-herd-r4's bitten 12710/12711/12668 carry `gen2_state` clocks, not `herd_*`: not herd-tapped,
  not shadowed; that entry doesn't test the hurt path. herd2-savepose-r4 (cow 12640, 3 bites) does.
- Regress passes despite missing damage: health diffs sit in the ratcheted `max_state_diffs`, and gen2
  predators are in neither end save.

## Trace scores

Strict = same state within 0.05 s; state-only = same state. Grid = `+rsf.framegrid 1`; the default
path's frames sit up to ±16 ms off vanilla's (replay timing, not the FSM).

| grid strict / state-only | herd-r3 /114 | herd2-r3 /76 | misc15-r3 /69 | herd-r4 /89 | herd2-r4 /82 |
|---|---|---|---|---|---|
| push 3 (senses not running) | 44/65 | 62/69 | 40/51 | 81/89 | 16/25 |
| + predators (fix-npc-spawn) | 44/65 | 62/71 | 40/51 | | |
| + shadow Ai, herd fan-out | 50/74 | 65/71 | 45/51 | 86/89 | 20/27 |
| + lastAttacked, stagger, team, IsSoreAt | 50/72 | 65/72 | 45/51 | 86/89 | 20/29 |

TurnAndRun/Flee entered, ours vs vanilla (grid), latest: herd-r3 21/17, herd2-r3 3/4, herd2-r4 6/5.
Before the team data: 27/17, 7/4, 14/5.

## Open

- No reached leaf is unported (TrustOf 6812ed186; TrySetTarget, PlayServerAdditive after it).
- Victim timing is frame phase. herd2-savepose-r4 cow 12640: wolf 26310's bite lands late in frame
  tt 77.60857, GetUp on the next frame 77.61795 (frames bracketed from rand.jsonl's per-frame records
  by a22f73b748b834d78). `LivestockAnimalFSM.Hurt` only calls ForceTickOnTheNextUpdate. The bite is
  `State_AnimalBite.ScheduleDamage`'s `Invoke`, and InvokeHandler runs in LateUpdate, after
  ServerMgr.Update's `FSMComponent.defaultWorkQueue.RunList`. So every invoked bite lands after
  that frame's whole FSM queue, wherever the biter sits in it. Ours lands pinned bites in
  `animal::puppet::frame`, before `animal::brain::frame`: GetUp at 77.60857. Queue order (save-record
  order at load, append on spawn/wake, swap-remove, RunList start kept unless the budget cuts) only
  matters for damage dealt inside the queue.
- Open: where a player's hit falls relative to the FSM work queue in vanilla's frame. Needs a
  player-hit capture.
- Suspected pin gaps (one pair short of vanilla), unverified. 0bef08281 (a hurt puppet's update stays
  local) left these one ordered snapshot under vanilla; snapcount conn index, uid ours = vanilla:
  combat-kill-s3 26981 #13, 28366 #13, 25715 #18, 28367 #18, 26987 #31; combat-bites-s4 28302 #1;
  deaths-npchits-s14 12640 #2; livestock-herd-r3 28880 #12. Verified on combat-kill-s3 25735 #17:
  the pins lack one of vanilla's 62 deliveries, and the removed double send had masked it.
- herd2-savepose-r3 12681's first entry (RaiseHead 20.381) is off the 0.5 s phase all 12 restore with.
  Not a queue skip, not ShouldRefreshFast, no draw before 22.08.
- Predator timing (fix-npc-spawn): 12683's hit lands at 75.20, vanilla's at 69.20.
- TODO: wire TickCondition on the pinned needs path (clocks/queues.rs `tick_needs`; rsf-ai
  `tick_condition` is ported). It did not cause the missing damage (contentment ~0.85 > 0.5).
- Explained, not a wobble: the "join frame 236 vs 254" on/off diffs were my scripts. The "on" dirs
  were score.sh's `+rsf.framegrid 1` runs (the grid joins at 236), compared against default off runs.
  The old onoff.sh copied the newest run dir instead of the one its own run created; its per-entry
  "SAME" results compared off against off. onoff.sh now checks each side's own new dir and flags.
