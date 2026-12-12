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

## Rounds

Round log (moved from coordinator memory 2026-11-24); standing decisions stay in memory.

- 2026-11-21 round 3 = "mostly exact": once the breadth ready-queue is near empty, most agents run exact passes per
  system (docs/server/EXACT-PASS.md), one breadth agent takes the unowned core tail.
- 2026-11-21 round 4 = "fix tools first": determinism (decisive A/Bs) + stable/correct progress numbers land before
  the wiring (inline→port behaviour pushes) and capture agents start; plan for those is EXACT-PASS.md § Open, across systems.
- 2026-11-22 round 5 = "unblock + infra": vehicle BodyEnv split, ai livestock/swimming hosts, vector bench + probes,
  ledger tooling (UnityEngine/Rust.Clans), one core-breadth agent.
- 2026-11-22 round 6 = "mixed unblock": livestock host (shadow first), Hurt HitInfo vectors + car damage + turrets,
  console-spawned ServerProjectile sim, rsf-unity gaps + >300-line splits, core exact pass. Round-6 briefs: no
  sub-agents, don't edit EXACT-PASS.md (main folds it), panicking env leaves only when unreachable (list them per push).
- 2026-11-23 round 7 (picked by main, not asked): dismount-in-terrain divergence, tap server-send frames +
  recaptures, replay determinism (join wobble, ai master-vs-master), vehicles wiring, core bench gaps 2; livestock
  shadow continues; one docs-fold agent. Briefs require unit tests before push (prepush only compile-checks them;
  now in FIX-AGENT-BRIEF § Before pushing).
- 2026-11-23 round 8 (picked by main, not asked; launched as 4 of 6 round-7 agents finished): recaptures with the
  new tap (gather/sf, fixed save probe, trains, core-bench gaps), SnapshotQueue HashSet order + Transform quaternion,
  vector-bench infra (rsf.ai boot, traced callees, ab-bytes/prune fixes), docs fold; livestock + vehicles carry on.
- 2026-11-24 round 9 (picked by main, not asked): Wolf2 reachable inputs then opt-in/default live switch; physics
  query-order parity (Vis.Entities + NoClip, from native PhysX); captures 3 (Spawnable.Population, SetParent stack,
  mortar, NoClip trace, age-up); livestock carries on; car rigidbody sim once vehicles stops. Speed-up landed first.

## Filed

- Static collider creation ranks as truth (fix-truth-extract, after the L26 bush triggers). The bake rule
  (`library/creation_order.rs`: post-order, EnvironmentVolume triggers last) matches vanilla's rids in 30 of 40 census
  placements fully and 12,996 of the 13,054 it could pair by sibling path (99.6%; library order: 0 placements, 0.8%;
  3,289 vanilla colliders didn't pair, mostly nested prefabs and biome variants). The rest are scripted:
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
