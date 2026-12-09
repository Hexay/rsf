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

Tools: out/critters/rank.py (critter state≠ by prefab/field), classify.py (ours' end value vs
vanilla's start save per row), ab.sh (A/B wrapper).
