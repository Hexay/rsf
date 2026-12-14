# Porting the unported systems: plan

Goal: port every remaining vanilla server system exactly, with a test that proves it. Unported
inventory: the "Not ported" sections of `docs/server/*.md`; live queue: `task port:queue`.

## Decisions

- Agents work from `task port:queue` (callees first, `--ready`): ai, vehicles, electricity first. How they work:
  docs/net/FIX-AGENT-BRIEF.md; pipeline lines: porting-workflow-v2.md.
- Divergence hunting only for regressions that block landing.
- Measure with `porttags progress --merges` (docs/net/replay/REGRESS.md § Port progress).
- All agents stay on Opus, one per system or line.

## Method: port by system, verify by function, then by world

For each system: inventory → port with function-level oracle tests → deterministic long-run world
comparison → one botfarm pass to catch interaction bugs. Hunts are the final check, not the driver:
random bots rarely exercise an unported system, and replay pins hide it. Wiring a breadth port:
docs/server/EXACT-PASS.md.

## Tooling (built)

- T1 system packets: `rsre packet <Type.Method|system>` (tools/rsre/README.md § packet).
- T2 vanilla call census: ranks unported methods by vanilla call counts (`tools/census-run.sh`).
- T3 probe vectors: a method's read and write sets recorded in vanilla, replayed against our port
  (docs/net/PROBES.md § Vectors).
- T4 deterministic vanilla: seeded RNG, fixed frame step (research/determinism-spike.md).
- T5 directed scenario packs: `data/scenarios/`, `data/repro/` (docs/net/REPRO.md).
- T6 native RE where C# hands off to Unity native code (UnityPlayer.so; docs/net/FIX-AGENT-BRIEF.md § Loop).

## Filed

- Static collider creation ranks as truth. The bake rule
  (`library/creation_order.rs`: post-order, EnvironmentVolume triggers last) matches vanilla's rids in 30 of 40 census
  placements fully and 12,996 of the 13,054 it could pair by sibling path (3,289 vanilla colliders didn't pair, mostly
  nested prefabs and biome variants). The rest are scripted:
  70 late solids (snow/arid road, cliff and rock variants: per prefab *and* biome) and `Trigger`-script colliders.
  Truth: per map prefab, each static collider's rid rank keyed by sibling path + component index (PxOrderTap's
  `order` lines, out/car-sim/census/order) into the `.ordr` sidecar, which takes the ranks unchanged.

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
