# research/ index

Direction: 00-SYNTHESIS.md. Port plan: porting-plan.md. Facts live in docs/; files here are recon, plans,
measurements or handovers. Handover rules: docs/net/FIX-AGENT-BRIEF.md § Handover and report.
Deleted files: `git log --diff-filter=D --stat -- research/`. Finished handovers still worth reading:
docs/archive/handovers/.

## Active lines (handovers)

- car-sim-handover.md + vehicles/car-sim.md, vehicles/wheelcollider.md — car rigidbody sim
- clocks-handover.md · metabpin-handover.md · queue-handover.md · snapqueue-handover.md · thrown-handover.md
- gen2fsm-handover.md + ai/gen2fsm.md — Gen2 FSM · livestock-handover.md + ai/livestock.md — livestock
- truth-extract-handover.md · truthdata-handover.md — truth dumps (data only)

## Area records (finished rounds; open items cited by docs/, data/ or code)

- ai-handover.md — Gen2 animals · npc-handover.md — Gen1 NPCs + spawn parity · subs-handover.md — subscriptions
- vehicles-handover.md + vehicles/ — vehicles · io-handover.md — electricity/IO · navwire-handover.md — navmesh
- events-handover.md — events + patrol heli · deploy-handover.md — deployables · gatherfarm-handover.md
- plugins-handover.md — Oxide host · harness-handover.md — vector harness · tooling-handover.md — replay tooling
- core-handover.md (+ core/snapshot-order.md) · net-handover.md — snapshot order, update frames, mount pins
- projectile-handover.md (+ projectile/) · capture-handover.md, recapture-handover.md — rounds 7–9 captures
- core-bench-handover.md · determinism-handover.md — round 7 bench claims, wobble

## Plans and designs

- porting-plan.md · port-harness-design.md — vector harness · emit/ — C#→Rust emitter (DESIGN, PILOT, CORE)
- physx-stage14-vehicles.md — PhysX vehicle bodies · boat-building-scope.md — PlayerBoat building scope

## Recon (cited by docs/ or code)

- 08-protocol-handshake.md — wire format and join lifecycle (code cites its §s, so not split)
- 17-auth-users-moderation.md · plugins-oxide-recon.md · 12-mod-compat.md (+ -usage.md) · 12-client-assets.md
- 14-client-benchmark-scenes.md · bradley-recon.md · ai/{brain-map,gen2-senses,human-brain-map,human-nav-weapons,locomotion,tooling}.md
- determinism-spike.md · physx-spike.md, physx-pruner.md, physics/query-order.md — PhysX records
- census/top-unported.md · divergence-tooling.md · vector-drops.md

## Measurements (agent loop, builds, gate)

- iteration-speed-2026-11-21/, iteration-speed-2026-11-24/ (their .py/.json regenerate the numbers)
- speed/ — agent-time, build-memory, gate-queue, gate-throughput, iteration-2026-12-04, remote-gate
