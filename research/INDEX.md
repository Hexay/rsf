# research/ index

Direction: 00-SYNTHESIS.md. Port plan: porting-plan.md. Facts live in docs/; files here are recon, plans or
handovers. Deleted files stay in git history: `git log --all -- research/<name>`.

## Handovers (live; one per area, read yours only)

Shape: Start here / Tools / Live queue (+ Gotchas), ≤150 lines; rewrite, don't append. Pass history is in git.

- ai-handover.md — Gen2 animals · npc-handover.md — Gen1 NPCs + spawn parity
- vehicles-handover.md — vehicles (index; parts under vehicles/) · io-handover.md — electricity/IO
- events-handover.md — events + patrol heli · deploy-handover.md — deployables, deployable timers
- gatherfarm-handover.md — gather/farm · plugins-handover.md — Oxide plugin host
- harness-handover.md — vector harness (turret/sentry codes) · tooling-handover.md — replay/probe tooling
- commerce-handover.md — signs/vending/farming breadth ports (rsf-deploy, rsf-farm)
- core-handover.md — core-type ports in rsf-server: passes, open items, gotchas (+ core/snapshot-order.md)
- net-handover.md — snapshot order, update frames, mount pins (continues core-handover.md)
- emit-handover.md + emit/ — C#→Rust emitter (DESIGN, PILOT, CORE) · navwire-handover.md — navmesh wiring
- projectile-handover.md (+ projectile/*.toml) — projectiles, car-gib rocket
- ai/livestock.md, ai/gen2fsm.md — live livestock and Gen2 FSM lines · vehicles/car-sim.md — car rigidbody sim
- physics/query-order.md — PhysX query order (pruners, casts) · census/ — unported census ranking

## Round records (finished rounds; open items kept, cited by docs/ or data/)

- capture-handover.md — round 7 tap send frames, hurt draws · recapture-handover.md — rounds 8–9 recaptures
- core-bench-handover.md — round 7 core bench claims, rename rule · determinism-handover.md — round 7 wobble, deadlines

## Plans and designs (live)

- porting-plan.md — system order, process rules, built tooling
- port-harness-design.md — vector harness design · physx-stage14-vehicles.md — PhysX vehicle bodies (S14; sleep
  wake half in rsf-vehicle body_sleep)
- boat-building-scope.md — PlayerBoat building scope (station breadth-ported, rest not started)

## Recon (reference; cited by docs/ or code)

- 08-protocol-handshake.md — wire format and join lifecycle (519 lines: code cites §2.2/§4/§5, so not split)
- 17-auth-users-moderation.md — auth, users, moderation · plugins-oxide-recon.md — Oxide internals
- 12-mod-compat.md (+ 12-mod-compat-usage.md) — Oxide/Harmony compat measurement (modscan)
- 12-client-assets.md — Unity bundle loading · 14-client-benchmark-scenes.md — client bench scenes
- ai/{brain-map,gen2-senses,human-brain-map,human-nav-weapons,locomotion,tooling}.md — Gen1/Gen2 AI recon · bradley-recon.md
- determinism-spike.md — T4 determinism record · physx-spike.md, physx-pruner.md — PhysX port records
- iteration-speed-2026-11-21/ (README § Builds cited by Cargo.toml), iteration-speed-2026-11-24/REPORT.md — agent-loop
  audits; their .py/.json regenerate the numbers

## Deleted or split 2026-11-26 (see git history)

- benchinfra-handover.md — round 8 bench tooling; landed (PROBES.md Gen2 brains, REGRESS.md leases, tools/locked.sh heavy)
- tapprobe-handover.md — round 8 capture tooling; landed in PROBES.md/TAP.md, open items in tooling-handover.md
- iteration-speed.md + iteration-speed-{mine,regress,phases}.py — 11-04/11-08/11-10 audits; superseded by the 11-21/11-24 ones
- Split: 12-mod-compat → + -usage.md (effort/plan cut); ai/brain-map → + ai/gen2-senses.md;
  vehicles/exact-pass → + vehicles/early-passes.md

## Deleted 2026-11-21 (see git history)

- 01-local-profiling.md — 10-17 profiling of local Rust installs (synthesis input)
- 02-local-worldgen-and-tooling.md — 10-17 worldgen/tool survey; worldgen now crates/rsf-map
- 03-local-other-projects.md — 10-17 survey of other local projects
- 04-web-pumpkin-and-peers.md — 10-17 Pumpkin and peer servers, architecture lessons
- 05-web-protocol-auth-legal.md — 10-17 protocol/auth/legal; superseded by 08/10/17
- 06-web-modding-and-interop.md — 10-17 modding survey; superseded by 12-mod-compat, PLUGINS.md
- 07-rust-client.md — 10-17 Rust-language client; boundary now in HEADLESS-CLIENT.md
- 13-client-visual-data.md — 10-19 client visual data survey
- 15-graphics-parity-gaps.md — 10-27 graphics parity audit
- 16-iteration-speed.md — 10-28 client dump speed snapshot; speedups shipped
- client/monument-materials.md — 10-29 monument material check; verdict = lighting
- divergence-tooling-2026-11-18.md (+ -calls/-index/-texts.py) — round-2 tooling audit; tools in REPLAY.md § Which tool
- gate-speed.md — 11-11: slow regress entries were scope MemoryHigh throttling; opt-level 2 rationale (Cargo.toml)
- heli-weapons-scope.md — heli weapon pieces; ported, HELI.md § Ported
- iteration-speed-2026-11-18.md (+ -ab/-build/-entry.sh, -merges/-mine/-samply.py) — replay cost at an 11-17 merge
- iteration-speed-2026-11-19/ — agents, orchestrator, throughput: build-slot queue was the top agent sink
- iteration-speed-{builds,gate-phases,hunt-phases,merges}.py — 11-08/11-10 report scripts
- kayak-draft/ — kayak port draft; ported (VEHICLES-ENGINES.md § Kayak)
- vehicle-vendor-recon.md — vendor recon; folded into VEHICLES-FAMILIES.md § Vehicle vendor
- harness-capture-handover.md, harness3…9-handover.md — vector-harness passes; open items in harness-handover.md
- npc-handover-1.md — npc1–67 checkpoints; facts in AI.md/NPCS.md, open items in npc-handover.md
- spawn-handover.md — spawn line, merged into npc-handover.md
- deploy-handover-1.md — signs … fix-deploy9 checkpoints
- heli-handover.md — heli line, merged into events-handover.md

## Deleted, moved or archived 2026-11-24 (see git history)

- core/{breadth-r5,core-vectors-r6,bench-gaps-r6,core-tail,entities,items,players,world,exact-pass}.md —
  per-agent core passes; open items folded into core-handover.md
- 09-protobuf-pipeline.md — 10-17 protobuf design; superseded by docs/proto/PROTO-PIPELINE.md
- 10-transport.md — 10-17 transport survey; verdicts in docs/net/RAKNET.md (§ Report 10 inferences, § Transport choice)
- 11-parity-tooling.md — 10-17 tooling plan; every step built (porting-plan.md § Tooling)
- 00-SYNTHESIS.md — rewritten to the live direction (the 10-17 synthesis is in git history)
- Moved to docs/archive/: il2cpp/*.md (client formulas from GameAssembly.dll, idle since 10-29) →
  docs/archive/il2cpp/; physx-stage9…14.md (summaries in docs/server/PHYSX.md) → docs/archive/physx/.
  docs/archive/ holds cold records still cited by code; each file says why in its header.
