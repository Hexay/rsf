# research/ index

Every file here, one line each. Facts live in docs/; these are recon, plans, measurements and handovers.
Handover rule: docs/net/FIX-AGENT-BRIEF.md § Handover. Deleted files: `git log --diff-filter=D --stat -- research/`;
finished handovers worth reading: docs/archive/handovers/.

## Direction and plans
- 00-SYNTHESIS.md — project direction
- porting-plan.md — plan for porting the unported systems
- port-harness-design.md — per-function vector check harness design
- physx-stage14-vehicles.md — vehicles as real PhysX bodies (plan)
- boat-building-scope.md — PlayerBoat building scope (not started)
- emit/DESIGN.md — rsre emit design
- emit/PILOT.md — rsre emit pilot on rsf-io
- emit/CORE.md — rsre emit over the ECS as a hand-port bug finder
- audit-2026-12-08.md — strategy audit
- review-2026-12-09-speed-exactness.md — review: speed and the road to exactness
- audit-2026-12-11-throughput.md — throughput audit: serial det signal, boot-contract entries, forced-mode work list

## Live line handovers
- calldiff-handover.md — calldiff + det-loop
- car-sim-handover.md — car rigidbody sim
- detclocks3-handover.md — det clocks (boot caches, portal timeAlive)
- determinism-handover.md — det wobble (round 7); docs cite it
- emit-handover.md — committed emit pipeline
- metabpin-handover.md — metabolism pins
- monooracle3-handover.md — mono oracle (write-up: mono-oracle.md)
- snapqueue-handover.md — SnapshotQueue / in-frame send order and boot order
- speed-handover.md — gate and build speed
- thrown-handover.md — thrown entities

## Area records (finished rounds; docs, data or code cite them)
- ai-handover.md — Gen2 animals
- gen2fsm-handover.md — Gen2 predator FSMs
- npc-handover.md — Gen1 NPCs and spawn parity
- subs-handover.md — subscriptions
- vehicles-handover.md — vehicles (index of vehicles/)
- io-handover.md — electricity / IO
- navwire-handover.md — navmesh wiring
- events-handover.md — scheduled events and patrol heli
- deploy-handover.md — deployables, doors, timers
- gatherfarm-handover.md — gather farm
- plugins-handover.md — Oxide plugin host
- harness-handover.md — vector harness
- tooling-handover.md — replay and probe tooling
- core-handover.md — core-type ports
- core-bench-handover.md — round 7 core bench gaps
- net-handover.md — snapshot order, update frames, mount pins
- clocks-handover.md — clock reads sweep (emit/CORE.md cites it)
- projectile-handover.md — projectiles
- capture-handover.md — capture round 7
- recapture-handover.md — recapture round 10

## Recon
- 08-protocol-handshake.md — wire format and join lifecycle
- 12-client-assets.md — client assets for a Bevy client
- 12-mod-compat.md — Oxide and HarmonyMod compatibility size
- 12-mod-compat-usage.md — mod usage ranking and proxy risk
- 14-client-benchmark-scenes.md — client benchmark scenes
- 17-auth-users-moderation.md — auth, ServerUsers, moderation
- plugins-oxide-recon.md — building and booting Oxide on CoreCLR
- bradley-recon.md — BradleyAPC
- determinism-spike.md — deterministic vanilla (T4 spike)
- mono-oracle.md — vanilla managed methods in-process
- physx-spike.md — vanilla-exact rigid bodies
- physx-pruner.md — PhysX scene-query order
- physics/query-order.md — physics query order
- census/top-unported.md — top unported census methods
- divergence-tooling.md — tooling to find divergences faster
- vector-drops.md — vector pass drops on master
- ai/brain-map.md — Gen2 animal brain map
- ai/gen2-senses.md — Gen2 senses, blackboard, prefab parameters
- ai/gen2fsm.md — Gen2 predator FSMs
- ai/human-brain-map.md — player-type NPC AI port map
- ai/human-nav-weapons.md — HumanNPC navigation and weapons
- ai/livestock.md — livestock FSM host
- ai/locomotion.md — Gen2 locomotion exactness
- ai/tooling.md — AI verification tooling
- core/snapshot-order.md — snapshot order to later connections
- projectile/car-gib-rocket.toml — pinned regress toml for the car gib rocket
- vehicles/car-sim.md — car rigidbody simulation
- vehicles/wheelcollider.md — WheelCollider through PhysX's vehicle SDK
- vehicles/vehicle-bodies.md — helis, bikes, horses on PhysX
- vehicles/exact-pass.md — vehicles exact pass
- vehicles/early-passes.md — vehicles rounds 5-6
- vehicles/horse.md — horse legs
- vehicles/queue.md — vehicles queue and parked hunts
- vehicles/tools.md — vehicles tools, vectors, repros

## Measurements
- iteration-speed-2026-11-21/README.md — agent loop and builds, 11-21
- iteration-speed-2026-11-24/REPORT.md — agent loop, 11-24
- speed/agent-time.md — where agent time went (48 h to 11-26)
- speed/build-memory.md — rsf_server build memory
- speed/gate-queue.md — gate queue
- speed/gate-sinks.md — gate sinks
- speed/gate-throughput.md — gate throughput
- speed/iteration-2026-12-04.md — where agent time went (24 h to 12-04)
- speed/remote-gate.md — remote gate lane
