# AI port handover (branch fix-ai, worktree /srv/agents/work/rf-ai)

Task: port the Gen2 animal AI decision layer exactly (research/porting-plan.md system 7).
Recon: research/ai/brain-map.md (FSMs, states, senses, prefab params), research/ai/locomotion.md
(navmesh = Facepunch's libRustNative.so, callable from ours), research/ai/tooling.md (recipe).

## Done

- F1 `crates/rsf-ai`: FSM core (`fsm/`), generic guards, blackboard, encounter timer,
  `animal::basic` = BasicAnimalFsm graph. Oracle = life traces: `data/vector-probes/ai.toml` +
  `data/scenarios/ai.txt` on deterministic vanilla (`SYSTEM=ai TAP_BIN=out/tap-bin/ai FRAMES=3200
  PORT=29420 VEC_OUT=out/vectors/ai/vec tools/locked.sh vanilla sh tools/vectors-run.sh`), trimmed
  by `cargo run -p rsf-ai --bin ai-lives -- out/vectors/ai/probe.jsonl data/ai-lives/basic.jsonl`,
  checked by `cargo test -p rsf-ai --test lives` (14 lives pass: guards, state changes,
  nextRefreshTime, _lastTickTime, Random). Tap: Gen2 probes' `ent` = owner (ProbeTap.OwnerOf);
  abstract bases name their overrides.

- F2 `crates/rsf-nav`: libloading over the install's `libRustNative.so` (RecastWrapper
  signatures). Oracle `tests/oracle.rs` = vanilla's own calls (tools/tap NavTap, `RSF_TAP_NAV=1`;
  `KEEP_NAVMESH=1 tools/tap-run.sh` keeps the end-of-run `.navmesh`, copy to out/nav/) →
  data/ai-lives/nav.jsonl. Bit-exact positions/paths/hits on the main navmesh ("default") once
  the salt (top 16 ref bits = per-tile rebuild count) is ignored; 51/773 calls differ, all in tiles
  rebuilt between query and save (ratchet `DRIFT`). Boundary: exact given the query-time navmesh;
  runtime tile rebuilds are not ported. Gotcha: generic `object[] __args` finalizers lose callee
  out-param writes — NavTap uses typed `ref` postfixes.

## Next

1. Query-time navmesh: tap tile rebuilds (or save at boot) to take DRIFT to 0.
2. States' engine-free parts (Roam scoring/draws, MontageLoop durations, Bite schedule, Dead)
   → the life oracle answers fewer calls from records.
3. Senses (CanTarget, stance, VisibilityStatus, TickTargeting, Hurt draw).
4. Server integration; replays keep `animals` pins until movement is exact.
