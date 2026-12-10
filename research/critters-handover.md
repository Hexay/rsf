# Critters handover (fix-critters)

Critters (CritterAnimal: frog, rabbit, squirrel, crabs; SwimmingNPC jellyfish/seaturtle) are
replay puppets: `brain::live_class` drops them unless `RSF_LIVE_CRITTERS`. Their state≠ split:

- Flags (fixed): pins carried no flags. Snapshot steps now pin `BaseEntity.flags`; the puppet takes
  the FSM-set bits (`pins::brain_flags`). `shadow` replays Deactivated/Interested from gen2_state
  state entries (enter/leave Deactivate, leave Interested), seen or not.
- Spawned critters (fixed): pinned spawns took population 0 (LIVE prefabs skipped for placing;
  `pin_spawn` now takes the listing population); `animal::critter_save` ports
  CritterAnimal.AutoSaveSyncVars (4 zero bytes; Frog writes none).
- Open, class 2: a critter waking near a viewer re-deactivates unseen (no player within 128 m) in
  captures without gen2_state: 22 entries accepted worse. Pose after the last pinned step
  (vanilla keeps moving to its end save) and unseen spawns' Deactivated/y need live critters:
  port CritterAnimalFSM exactly (first divergences: ai8-roam2, ai8-hunt; docs/server/ANIMALS.md
  § Pins) and flip `RSF_LIVE_CRITTERS` only on a net-better full A/B.

## Open items (fix-livestock stopped 2026-12-09; unowned)

1. Class 2, live critters (not started). Port CritterAnimalFSM exactly against vanilla: run ai8-roam2
   and ai8-hunt with `RSF_LIVE_CRITTERS=1` for the first divergences (ANIMALS.md § Pins: npc44/npc45
   notes), then measure on the 22 accepted entries (829d5497f trailers) and det-critters. Flip the
   default only on a net-better full A/B with every regression explained.
2. det-critters: fix-det holds the scenario I sent (data/repro/critters.txt bot script: walk near,
   teleport 320 m away 20 s, back 15 s; data/det/critters.scenario.txt: 2 frogs, 2 rabbits, 2
   squirrels, a crab group at frames 400–460 around -256 440; ~2400 frames, gen2_state on). Recording
   waits for the randall install.
3. ai13-herdkick 27204 (bear over-sends ~5×): vanilla's Chase fails on entry (SetDestination: path
   not Complete, RustNavMeshAgent.cs:1863) → Flee; ours paths and keeps chasing, so the navmesh state
   differs. Capture spec: data/repro/animals.txt with RSF_TAP_NAV=1, probes
   RustNavMeshAgent.SetDestinationWithParams (ret) and CalculatePath (ret, tempPath.status), then
   `cargo test -p rsf-nav --test oracle`. (Detail: fix-seenpose 79f8a8607, never landed.)
4. combat4-hurtparent-s16 chicken 34370 dies ~0.7 s early: vanilla's Die→corpse waits for the
   chicken's next TickFSMWorkQueue turn (FSM budget), ours takes the next frame; no fsm_skip pins there.
5. ai15-hunt 26024 restores speed 0.0084 and reads 0 by t 0.09 (probably idle_speed's < 0.005 snap);
   not compared to vanilla. The replay's zero-dt first step itself is fix-clocks'.

Tools: out/critters/rank.py (critter state≠ by prefab/field), classify.py (ours' end value vs
vanilla's start save per row), ab.sh (A/B wrapper).
