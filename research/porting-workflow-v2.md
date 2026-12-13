# Porting workflow (user-approved 2026-12-12)

## Decisions
| | |
|---|---|
| Merge bar | **wire-exact**: client msgs, saves, plugin hooks byte-exact, never away from vanilla. Internal-only divergence → tracked item, never blocks. Exact prefix never shrinks (docs/net/replay/WIRE-JUDGE.md). |
| Code source | **translator-first**: every fn from `rsre emit`; fix the translator/binds, not fns. Short hand-port list. |
| Proof | **oracle differential**: same inputs through vanilla (Mono oracle) and ours; inputs = recorded pre-states + generated variations. |
| Merge | fast gate per push + nightly full replay with auto-bisect (docs/net/replay/FASTGATE.md, NIGHTLY.md). |

## Lines (one agent each)
1. **gate**: the fast gate, the judge, the nightly, build admission.
2. **translator** (`tools/rsre` emit): emit every called fn; burn down `todo!` by oracle/vector count; each unsupported
   C# construct fixed once in the emitter; replace a hand port when emit proves ≥ it on the same inputs.
3. **binds** (emit/bind + field registry): generic object handles; field-registry entries generated from IL + our
   component map instead of hand-written.
4. **oracle** (mono-oracle + inputs): batch runner, every emitted fn × input set through vanilla under Mono and ours
   (docs/oracle/BATCH.md); inputs mutated within observed ranges; publishes the ranked fail list the translator and
   binds lines work from. Local test tooling only; Facepunch code is never committed.
5. **exactness**: works `data/tracked/` by wire impact first.

## Hand-port list (emit not used)
PhysX/physics (linked rsf-physx), RakNet/net IO and threading, Unity-native math (rsf-unity), hot paths flagged by
bench. Everything else is emitted.

## Metrics
- verified fns (docs/net/replay/REGRESS.md § Port progress).
- wire-exact replay entries / total; tracked items open/closed.
- push → master latency (target median < 20 min).
