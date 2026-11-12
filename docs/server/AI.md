# Gen2 AI decision layer (`crates/rsf-ai`, `crates/rsf-nav`)

Port of vanilla's `Rust.Ai.Gen2` brains (build 26139947), engine-free, checked against vanilla's own
runs. The server runs it for live animals behind `+rsf.ai` (§ Server); replays still pin animals
(docs/server/ANIMALS.md § Pins). Recon: `research/ai/brain-map.md` (FSMs per species, states,
senses, prefab params, RNG sites), `research/ai/locomotion.md` (navmesh), `research/ai/tooling.md`.

## Ported

| Family | Where | Check |
|---|---|---|
| FSMComponent: hierarchy, tick/end/failure transitions, inherited self, >3 changes deferred, refresh 0.5 s / fast, slow-transition 1 s cache | `fsm/` | life oracle |
| Transitions: And/Or/Not (in-place invert), RandomChance, ElapsedTime(Randomized), Cooldown, Triggerable, TriggeredWithin, Dead, AlwaysValid | `fsm/trans.rs` | life oracle |
| BasicAnimalFsm graph (bear, polar bear, boar, stag, chicken), in add order | `animal/basic.rs` | life oracle |
| State bodies: MontageLoop (Idle/Sleep), Roam (`TrySetRoamDestination`), Bite (`ScheduleDamage`), MoveToTarget + Chase override (no-path turn), Flee (`MoveAway` scoring, attempts, water), Dead (`PlayDeathAnim` clip choice, `StartRagdoll` delay) | `animal/{states,chase,dead,eqs}.rs`, run by `animal/bodies.rs` | life oracle (args of every engine call, `DoDamage`/`StartRagdoll` frame) |
| Agent: SetDestination, path following, speed/acceleration, pause, `isOnNavMesh`, `hasPath`, rotation | `agent/` | life oracle: position, next position, rotation, speed, `followingPath` at every tick |
| Montage clock (`RootMotionPlayer.PlayServerState.Step`) | `montage.rs` | life oracle (`isPlaying`, remaining) |
| Guards: IsHealthBelow, HasTarget, IsAfraidOfTarget, TargetIsInSafeZone, IsTargetInWater (non-players), TargetInRange (no player prediction), IsNavmeshReady | `life/script.rs` (oracle host), `rsf-server animal/brain/host.rs` | life oracle |
| Senses: NPCTeam stances, CanTarget, FindTarget, ShouldRefreshFast, NoteAttacker, TrySetTarget, TickTargeting (score + `BaseEntity.Distance` = OBB closest point) | `senses.rs` | life oracle |
| Blackboard, NPCEncounterTimer | `blackboard.rs`, `encounter.rs` | unit |
| `UnityEngine.Random` (xorshift128) | `rng.rs` | life oracle (state after every call) |
| Navmesh queries, corridors (`RecastWrapper.Corridor*`), runtime tile/door edits | `rsf-nav` | nav oracle |

Not ported: vision (`SenseComponent` sight: the server's senses see no target), Wolf2/critter
FSMs, steering agents' `RotateTowardsFlat`, scientists' eye-transform rotation.

## Oracles

- **Life oracle** (`cargo test -p rsf-ai --test lives -- --nocapture`; needs libRustNative + the
  start navmesh, else `RSF_AI_NO_LOCO` mode answers the agent): each animal's recorded life
  re-runs through the port; calls into unported code are answered from the records and tallied
  (`recorded answers`, ratchets `MAX_ANSWERS` / `_NO_LOCO`), everything else must match bit for
  bit. Still answered: favored terrain and water depth (the oracle has no map layers; the server
  computes both), `CanReachTarget`/`HasStraightPathToTarget`, `StartRagdoll`'s loot draws.
  Data: `data/ai-lives/` — `basic.jsonl` (lives), `nav.jsonl` (navmesh calls), `clock.jsonl`
  (frame clock), `ticks.jsonl` (vanilla's agent at each tick entry), plus
  `data/ai/prefabs-26139947.jsonl` (per-class FSM/agent/state params, the server's `rsf.ai`).
  Capture and trim: research/ai-handover.md.
- **Nav oracle** (`cargo test -p rsf-nav --test oracle`): vanilla's `RustNavmesh` calls, recorded
  by tools/tap `NavTap.cs` (`RSF_TAP_NAV=1`). At the det start frame `NavTileTap.cs` saves the
  default navmesh (→ `out/nav/ai3c-start-26139947.navmesh`; data and navmesh must come from the
  same capture) and logs every `AddTile`, `FailTile` and door-flag write; the oracle replays them in
  seq order. All calls exact.

## Locomotion boundary

Vanilla does not use Unity's navmesh: every query goes to Facepunch's native Recast/Detour fork
`libRustNative.so` through `RecastWrapper`; rsf-nav loads that library from the player's install
(never shipped). Ours' agent port drives it as vanilla does.

- Captured animals run the unbatched `RustNavMeshAgent.MoveInternal` (`TryQueuePathFollowing`
  refuses them; cause not found), so the exact path is managed + UnityPlayer math:
  native `Quaternion.LookRotation`, Mono `RotateTowards` (double `Angle`) over UnityPlayer's slerp
  (nlerp from dot ≥ 0.95), the transform write's normalize (inferred from data), Mono double
  magnitudes (`agent/rotation.rs`, sequences' addresses in its header). Bit-exact on every tick.
- The Burst `MovementTransformJob` path (Sleef acos/sin, pairwise dots) is implemented from
  `lib_burst_generated.so` but no capture exercises it: unverified.
- A ref's salt counts the tile's runtime rebuilds; map refs by tile + poly (`ours_ref`).
- Not ported: building tile bytes (obstacle carving), root motion of death/attack clips.

## Server

`+rsf.ai data/ai/prefabs-26139947.jsonl +rsf.navmesh <file> +rsf.rustnative <libRustNative.so>`:
`animal::brain` gives every non-puppet, live animal of a covered class a `Brain` (graph + bodies +
agent + senses + montage player) and ticks it per frame after the puppets: FSM, agent, montage
clock; the agent's pose → transform, colliders, grid group, position update; montages →
`CL_PlayMontageDelayed` (arg `Animator.StringToHash` = CRC-32 of the clip name, checked against
pinned RPCs) / `CL_StopMontage`. Favored terrain = topology/biome layers, water = water layer.
Without a navmesh the graph waits in `WaitForNavmesh`, as vanilla. Gaps: no vision (no targets,
so no Chase/Bite/Flee), death still runs `animal::on_died` (corpse at once), one Random stream
(not `rand` sites), no navmesh for the 2000/2026 bigmap.

Pin drop (`rsf.pins animals`): none yet. Needs, in order: vision, the death flow on the brain, a
bigmap navmesh, Random through `rand` sites, then a Gen2 state tap on the pinned windows.

## Next

1. Vision (`SenseComponent` sight + `TickTargeting` on live entities) on the server.
2. Death through the brain (`State_Dead` → `StartRagdoll` invoke) instead of `animal::on_died`.
3. Wolf2/critter FSMs; `MoveInternal` steering (`RotateTowardsFlat`).
