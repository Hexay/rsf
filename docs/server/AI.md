# Gen2 AI decision layer (`crates/rsf-ai`, `crates/rsf-nav`)

Port of vanilla's `Rust.Ai.Gen2` brains (build 26139947), engine-free, checked against vanilla's own
runs. Not wired into rsf-server yet: animals still run on pins (docs/server/ANIMALS.md § Pins).
Recon: `research/ai/brain-map.md` (FSMs per species, states, senses, prefab params, RNG sites),
`research/ai/locomotion.md` (navmesh), `research/ai/tooling.md`.

## Ported

| Family | Where | Check |
|---|---|---|
| FSMComponent: hierarchy, tick/end/failure transitions, inherited self, >3 changes deferred, refresh 0.5 s / fast, slow-transition 1 s cache | `fsm/` | life oracle |
| Transitions: And/Or/Not (in-place invert), RandomChance, ElapsedTime(Randomized), Cooldown, Triggerable, TriggeredWithin, Dead, AlwaysValid | `fsm/trans.rs` | life oracle |
| BasicAnimalFsm graph (bear, polar bear, boar, stag, chicken), in add order | `animal/basic.rs` | life oracle |
| State bodies: MontageLoop (Idle/Sleep: duration + clip draws, replay on clip end), Roam (`TrySetRoamDestination`: distance draw, donut/fallback samples, scoring draws, favored terrain, water, `List.Sort` small-case, speed ratio), Bite (`ScheduleDamage` delay, fallback) | `animal/states.rs`, `animal/eqs.rs` | life oracle (args of every engine call, `DoDamage` frame) |
| Montage clock (`RootMotionPlayer.PlayServerState.Step`) | `montage.rs` | life oracle (`isPlaying`, remaining) |
| Guards: IsHealthBelow, HasTarget, IsAfraidOfTarget, TargetIsInSafeZone, IsTargetInWater (non-players), TargetInRange (no player prediction) | `life/script.rs` (oracle host; move to the server host when wired) | life oracle |
| Senses: NPCTeam stances, CanTarget, FindTarget, ShouldRefreshFast, NoteAttacker, TrySetTarget | `senses.rs` | life oracle |
| Blackboard, NPCEncounterTimer | `blackboard.rs`, `encounter.rs` | unit |
| `UnityEngine.Random` (xorshift128) | `rng.rs` | life oracle (state after every call) |
| Navmesh queries: SamplePosition, Raycast, FindPath, FindDonutPointsInCircle; runtime changes: AddTile, FailTile, door poly flags | `rsf-nav` (`edit.rs`) | nav oracle |

Not ported: Chase/Flee/MoveToTarget/Dead bodies (agent steering, death clip choice),
`TickTargeting` (needs `BaseEntity.Distance` = OBB closest point), Wolf2/critter FSMs.

## Oracles

- **Life oracle** (`cargo test -p rsf-ai --test lives -- --nocapture`): each animal's whole
  recorded life is re-run through the port; calls into unported code are answered from the records
  and tallied (`recorded answers`, ratchet `MAX_ANSWERS`), everything else must match bit for bit:
  guard results, state changes, `nextRefreshTime`, `_lastTickTime`, Random state, the arguments of
  every engine call ours makes. What remains answered is locomotion/world state:
  `IsNavmeshReady` (`Agent.isOnNavMesh`), `hasPath`, favored terrain (topology), water, nav leaves.
  Data: probes `data/vector-probes/ai.toml` (capture line in its header; add
  `RSF_PROBE_MAX_MB=3072`, the 1 GiB default drops records) + `data/scenarios/ai.txt`, trimmed by
  `cargo run -p rsf-ai --bin ai-lives` (input: probe.jsonl minus depth-0 `CanTarget`/`ClearTarget`)
  into `data/ai-lives/basic.jsonl`. Gen2 probe records name the owning entity
  (`ProbeTargets.OwnerOf`); NavTap records inherit the enclosing call's.
- **Nav oracle** (`cargo test -p rsf-nav --test oracle`): vanilla's `RustNavmesh` calls, recorded
  by tools/tap `NavTap.cs` (`RSF_TAP_NAV=1`). At the det start frame `NavTileTap.cs` saves the
  default navmesh (`start.navmesh` → `out/nav/ai-start-26139947.navmesh`) and from then logs every
  `AddTile` (tile bytes), `FailTile` and door-flag write; the oracle replays them in seq order, so
  every query runs on the query-time navmesh. `data/ai-lives/nav.jsonl` = the default navmesh's
  records from the `Save` record on. All calls exact (no drift).

## Locomotion boundary

Vanilla does not use Unity's navmesh (`AI.useUnityNavmesh` false): every query goes to Facepunch's
native Recast/Detour fork `RustDedicated_Data/Plugins/libRustNative.so` through `RecastWrapper`.
rsf-nav loads that same library from the player's install (never shipped), so queries and tile
changes are the same code, not a reimplementation.

- Exact: positions, path corners, hits, partial flags, tile + poly of every ref.
- A ref's salt (top 16 bits) counts the tile's runtime rebuilds since load; map vanilla's refs to
  ours by tile + poly (`ours_ref` in the oracle).
- Not ported: building the tile bytes (obstacle carving: ours would replay vanilla's or call
  native's builder), the agent's path following/steering and root motion — replays keep pinning
  movement.

## Server integration (pins)

Every regress entry (`data/regress/*.toml`) pins `animals`, and none can drop it yet: the pins carry
movement, montages and bites, and ours still lacks steering/root motion, Chase/Flee bodies, the
FSM state at save (vanilla doesn't save it; restored animals start mid-life) and a navmesh for the
2000/2026 bigmap. A `rsf.pins animals` drop needs, in order: a Gen2 state tap on the pinned
windows, the server `AnimalEnv` (montage RPCs and bites from our decisions), then movement.

## Next

1. Chase/Flee/MoveToTarget bodies over rsf-nav paths; Dead (`PlayDeathAnim` clip choice, ragdoll
   delay) checked against `StartRagdoll`'s time.
2. `TickTargeting` (record aware entities' bounds + rotation), Wolf2/critter FSMs.
3. Server `AnimalEnv` behind the pins, then the pin drop above.
