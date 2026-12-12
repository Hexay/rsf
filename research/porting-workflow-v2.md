# Porting workflow v2 (user-approved 2026-12-12)

Evidence: out/coord/workflow-audit.md (5 working days, 12-05..12-12).

## Decisions
| | v1 | v2 |
|---|---|---|
| Merge bar | bit-exact replays | **wire-exact**: client msgs, saves, plugin hooks byte-exact, never away from vanilla. Internal-only divergence → tracked item, never blocks. Exact prefix never shrinks. |
| Code source | hand ports, emit as fallback | **translator-first**: every fn from `rsre emit`; fix the translator/binds, not fns. Short hand-port list. |
| Proof | recorded vectors (hours per capture) | **oracle differential**: same inputs through vanilla (Mono oracle) and ours; inputs = recorded pre-states + generated variations. |
| Merge | batched waves, agent A/B per push | **fast gate per push** (~10 min) + **nightly full replay** with auto-bisect. No agent A/Bs. |
| Team | ~10 per-system lines | **5 pipeline lines** (below). |

## Why (audit numbers)
- Agent time: 57% waiting (locks + LANDED), 28% compiling, 8% A/B, 4% replay.
- 255 h build-lock wait, 153 h gate wait in 5 days; 45–73 worktrees share 4+1 build slots.
- `--det` ships: 45% stop; stops cost 44 h. Prepush test failures surface only after the A/B.
- 7 of 10 failed waves were unattributed ("untouched"); median 2 branches per landed wave; ship→LANDED median 153 min.
- Vector-verified fns flat at 730 for 10 days; replay coverage +217.

## Lines (one agent each)
1. **gate** (first; unblocks the rest)
   - fast gate: build + clippy + unit/vector/oracle checks + wire-replay sample (diff-selected entries, ≤10 min); merges each push to master on pass.
   - wire-exact judge: classify every replay diff as wire-visible vs internal; internal → `data/tracked/*.toml` (entry, cause, owner) instead of a fail.
   - nightly: full regress on master tip; regression auto-bisects to the commit → tracked item or revert.
   - unattributed fail: rerun on base; base fails too → quarantine entry, keep going.
   - build admission: no new worktree build while the queue ≥ slots; bisects on buildbox only; the gate preempts agent builds.
   - ship.sh: prepush tests + lint before anything long; same branch may re-push (no rename churn).
   - retire wave-daemon batching and agent A/B modes once the fast gate is live.
2. **translator** (`tools/rsre` emit)
   - land `with_emitted` fix (emitted bodies run for fns with no hand port; ~1,284 hidden vectors).
   - emit every called fn; burn down `todo!` by oracle/vector count; each unsupported C# construct fixed once in the emitter.
   - replace a hand port when emit proves ≥ it on the same inputs.
3. **binds** (emit/bind + field registry)
   - generic object handles (non-entity objects, store-new-object-into-field, Net.sv/H::Server, ResourceDeposit, TimeCachedValue, engineController, rigidBody…).
   - generate field-registry entries from IL + our component map instead of hand-writing them (replaces the 4 field lines); fix emit-fields.py macro blind spots.
4. **oracle** (mono-oracle + inputs)
   - batch runner: every emitted fn × input set through vanilla under Mono and ours; per-fn pass/fail/skip table.
   - input generation: recorded pre-states as seeds; mutate args/fields within observed ranges.
   - publishes the ranked fail list the translator and binds lines work from. Local test tooling only; Facepunch code is never committed.
5. **exactness** (tracked items)
   - works `data/tracked/` by wire impact first. Seed list: sheep stream (+4 draws before ServerInit), ballista ClampPitch 1-ulp, DecayEntity.ServerInit decayVariance on restore, load-time draws (research/loadstream-handover.md), vecport3 TrainCar/Strip.

## Hand-port list (emit not used)
PhysX/physics (linked rsf-physx), RakNet/net IO and threading, Unity-native math (rsf-unity), hot paths flagged by bench. Everything else is emitted.

## Metrics (reported daily)
- verified fns (oracle-proven ∪ vector ∪ replay coverage) of 8,247 called; today 2,315.
- wire-exact replay entries / total; tracked items open/closed.
- push → master latency (target median < 20 min).

## Rollout
1. Land the in-flight wave + pending `--det` ships (fix-clocks ×3, vecbench2, bench-bone, vecport2) under v1, with tracked items instead of holds where only internal state moves.
2. Start **gate**; once the fast gate merges a push, start translator, binds, oracle, exactness.
3. Freeze v1 tools (wave-daemon batching, ship --det A/B) after a week of v2 with no unexplained nightly regressions.
