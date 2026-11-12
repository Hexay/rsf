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
| Blackboard, NPCEncounterTimer | `blackboard.rs`, `encounter.rs` | unit |
| `UnityEngine.Random` (xorshift128) | `rng.rs` | life oracle (state after every call) |
| Navmesh queries: SamplePosition, Raycast, FindPath, FindDonutPointsInCircle | `rsf-nav` | nav oracle |

## Oracles

- **Life oracle** (`cargo test -p rsf-ai --test lives`): each animal's whole recorded life is
  re-run through the port; calls into still-unported code (world-reading guards, state bodies)
  are answered from the records, everything else must match bit for bit: guard results, state
  changes, `nextRefreshTime`, `_lastTickTime`, Random state. Data: probes
  `data/vector-probes/ai.toml` + scenario `data/scenarios/ai.txt` on deterministic vanilla
  (`SYSTEM=ai … tools/vectors-run.sh`), trimmed by `cargo run -p rsf-ai --bin ai-lives` into
  `data/ai-lives/basic.jsonl`. Gen2 probe records name the owning entity (`ProbeTargets.OwnerOf`).
- **Nav oracle** (`cargo test -p rsf-nav --test oracle`): vanilla's `RustNavmesh` calls, recorded
  by tools/tap `NavTap.cs` (`RSF_TAP_NAV=1`), re-run on the run's end save navmesh
  (`KEEP_NAVMESH=1 tools/tap-run.sh`, copied to `out/nav/`) → `data/ai-lives/nav.jsonl`.

## Locomotion boundary

Vanilla does not use Unity's navmesh (`AI.useUnityNavmesh` false): every query goes to Facepunch's
native Recast/Detour fork `RustDedicated_Data/Plugins/libRustNative.so` through `RecastWrapper`.
rsf-nav loads that same library from the player's install (never shipped) with the saved
`<save>.navmesh`, so queries are the same code, not a reimplementation.

- Exact: positions, path corners, hits, partial flags, tile + poly of every ref.
- Not exact: a ref's salt (top 16 bits) counts the tile's runtime rebuilds, so it differs from a
  freshly loaded file; compare refs without it. Tiles vanilla rebuilt between a query and the save
  give other polys/heights (`DRIFT` in the oracle, ratchet down only).
- Not ported: runtime tile rebuilds (obstacles carving), the agent's path following/steering and
  root motion — replays keep pinning movement.

## Next

1. Query-time navmesh (tap tile rebuilds or save at boot) → `DRIFT` 0.
2. State bodies' engine-free parts: Roam (`TrySetRoamDestination`: distance draw, donut samples,
   per-candidate `Random.value` score, favored terrain, water, stable sort), MontageLoop / Bite /
   Dead timing → the life oracle answers fewer calls from records.
3. Senses (CanTarget, VisibilityStatus, TickTargeting) and Wolf2/critter FSMs.
4. Server integration behind the pins; drop `animals` pins per regress entry as decisions match.
