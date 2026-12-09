# fix-detqueues handover (2026-12-09)

Ours under `+rsf.lockstep` mirrors det mode's unlimited wall-clock budgets (out/det/handover.md, item 4):
tools/tap DetMode pins Stopwatch elapsed at 0 and forces ObjectWorkQueue/PersistentObjectWorkQueue
budgets to infinity. `determinism::unbudgeted(world)` (= `determ.lockstep > 0`) gates it.

## What changed (lockstep only; other replays keep the fitted values)

- Spoil queue (clocks/mod.rs → spoil_queue::run): the whole `workList` once per frame from `current`
  (vanilla's RunList with an infinite budget stops when the index wraps). Outside lockstep: JOBS_PER_FRAME 7.
- TreeManager.SendPendingTrees (entity/trees.rs): every pending cell per player per frame, in ring order
  (top row, side columns, bottom row; `num++` only after a full pass), as the vanilla loop runs with
  elapsed 0. Outside lockstep: one non-empty cell per player per frame [inferred].
- Nav tiles (npc/navbuild): `rsf.navtiles.sync` defaults on, so tiles build and land at their request.

## Audit: vanilla's 34 work queues (ServerMgr.Update)

- Already run whole each frame by ours (no cap): BaseOven, BoatAI, BotCollider ("never hit"), CCTV,
  ChickenCoop, Discharge, DroppedItemUnderwater, EggDrop, GrowableEntity ("det drains it"), GunTrapScan,
  JunkpileWater, LifeStory, LivestockNeeds, Sorting ("all of it, as RSF_DETERMINISM"), StabilityCheck and
  UpdateSurroundings (100 000-job cap, never reached), SunUpdate, Swim ("never hit"), TickFSM (all live;
  replays pin fsm_skip), AutoTurret ammo/scan/tick, FlameTurret, MissionValidState, WaterCatcher, WaterWheel.
- IndustrialProcessQueue (IndustrialEntity.Queue: conveyors, crafters, hoppers) is io/industrial::run_queue,
  drained whole. UpdateSkinWorkQueue: building/skin::run_skin_queue drains whole (no cap).
- Unported: FarmableAnimalNeeds (only ChickenCoop's FarmableAnimal chickens), HopperAnimation,
  BeeSwarmThink, FishingRod, WeatherEffect (an empty RunJob that nothing adds to). fix-det's corpus
  (rf-det data/det/corpus.txt, 31 scenarios, 2026-12-09) reaches none of them: no coop, hopper, beehive or
  fishing in any script, and the ai-console chicken is Gen2 Chicken (BaseNPC2). Port them when a
  scenario needs them.
- MissionValidState: under lockstep (no pins) ours finishes the queue in the request's frame. Inbound is
  one chain, so missions::frame follows dispatch. That matches det, where Net.sv.Cycle runs before RunQueue.
- AIThinkManager: no budget in ours; `ai.spliceupdates` (odd frames from the start frame) is a frameCount
  rule, not a budget.
- Fitted budgets left for non-det replays: spoil 7 jobs, trees 1 cell. Vanilla's real logic is wall time
  (foodSpoilingBudgetMs 0.05 ms, PlayerBudgetMS 0.01 ms), so it can't be ported exactly.

## Proof

- Regress replays don't run `+rsf.lockstep`, so the full A/B should show no change. The det scenarios
  (fix-det) are the real test: check spoil, tree sends and nav landings there first.
- Also see research/gridon-handover.md § Fitted-to-free-clock suspects for det divergences.
