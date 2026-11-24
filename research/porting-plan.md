# Porting the unported systems: plan (2026-11-11, trimmed 2026-11-24)

Goal: port every remaining vanilla server system exactly, with a test that proves it. Unported
inventory: the "Not ported" sections of `docs/server/*.md`; live queue: `task port:queue`. The
2026-11-11 record (agent cost, merge failures, disk) and the done first-week plan are in git history.

## Decision 2026-11-21 (current)

- Agents work from `task port:queue` (callees first, `--ready`): ai, vehicles, electricity first.
- Divergence hunting only for merge-blocking regressions.
- Bigger branches, each from origin/master (never stacked on another fix branch); land in batched merge waves.
- Measure with `porttags progress --merges`.
- Handovers: one per area, Start here / Tools / Live queue, ≤150 lines (research/INDEX.md).

## Method: port by system, verify by function, then by world

For each system: inventory → port with function-level oracle tests → deterministic long-run world
comparison → one botfarm pass to catch interaction bugs. Hunts are the final check, not the driver:
random bots rarely exercise an unported system, and replay pins hide it.

## Tooling (built)

- T1 system packets: `rsre packet <Type.Method|system>` (tools/rsre/README.md § packet).
- T2 vanilla call census: ranks unported methods by vanilla call counts (`tools/census-run.sh`).
- T3 probe vectors: a method's read and write sets recorded in vanilla, replayed against our port
  (docs/net/PROBES.md § Vectors).
- T4 deterministic vanilla: seeded RNG, fixed frame step (research/determinism-spike.md).
- T5 directed scenario packs: `data/scenarios/`, `data/repro/` (docs/net/REPRO.md).
- T6 native RE where C# hands off to Unity native code (UnityPlayer.so; docs/WORKFLOWS.md § 3).

## Process rules

1. Agents never ratchet ceilings: only the merge wave runs `--update`; agents `--accept` real trades only.
2. Selective gate: `porttags select` picks the entries a diff reaches; the merge wave runs the full set
   (docs/net/replay/REGRESS.md § Selective gate).
3. `regress bisect` over archived binaries (`out/bin/<sha>`), no rebuilds.
4. All agents stay on Opus. One agent per system or line for its whole life.
5. The coordinator acts on finished reports only; no per-notification status turns.
6. Disk: keep segment and regress outputs only for failures; hunts keep pinned windows only.

## System order

Value = live-server behaviour gained. Test = how exactly we can prove it.

| # | system | test path | notes |
|---|---|---|---|
| 1 | Electricity (IOEntity graph, power flow, batteries, switches, door controllers, card readers) | T3 + T4 | managed, deterministic; unlocks powered deployables, ovens, turrets |
| 2 | SpawnHandler, collectibles, ore respawn, monument spawn groups, PuzzleReset | T4 (RNG) | removes `danglingSpawnedInstances` and spawn pins |
| 3 | Farming: growables, genes, growth, hatching | T3 + T4 time warp | |
| 4 | Small deployable families: vending/shopfront/market, bear trap, signs/media storage, door extras, ovens/composters, mailboxes, mannequin/racks | T3 + T5 per family | batch by `surface.json` family |
| 5 | Player-deployed AutoTurret (targeting, ammo, auth) | T3 + T5 | after electricity |
| 6 | Scheduled events: patrol heli, CH47, cargo ship, Bradley, airdrops, deep sea | T4 + T5 | decision layer exact; paths from data |
| 7 | AI decision layer (BaseAIBrain FSM, senses, targeting) for animals and NPCs | T3 | locomotion approximate on Unity's navmesh (exported via the truth mod); exact steering needs T6 |
| 8 | Vehicles: engines, fuel, driving input, collision damage | T3 + T6 | WheelCollider = PhysX vehicle SDK |
| 9 | PhysX for vehicles (stage 14 sizing) | oracle | prerequisite for exact piles near vehicles |
| 10 | Remainder: safe zones/PvE/game modes, clans table trigger, missions, water weapons | T3 | |
