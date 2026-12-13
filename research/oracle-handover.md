# oracle line handover

Slot /srv/agents/work/rf-slot-oracle. Doc: docs/oracle/BATCH.md (usage, proof rule, outputs, incremental).

## Shipped
- oracle-batch-1: tools/oracle/batch.py (driver), table.py (table.tsv, fails.md, proven.tsv), test_table.py;
  mono-oracle synth.rs (vanilla side, per-fn keyed, crash-resumable), ranges.rs (observed-range mutation),
  pose.rs, legacy unhandled-exception policy (mono.rs); rsf_vectors::paired, Vector::oracle,
  `RSF_VECTORS_OUTCOMES`; porttags `changed`; progress counts data/oracle/proven.tsv.
- oracle-verified-1: porttags progress verified = all-pass proving vectors or oracle-proven (passing.rs,
  REGRESS.md § Port progress).
- oracle-batch-2: widen.rs (no-op fns: single-field edits past the ranges); pose.rs rotation; typenames.rs
  (short names: Cow → Rust.Ai.Gen2.Cow) and '.'-nested types (reflect.rs find_class); icalls
  Shader.PropertyToID, Burst GetOrCreateSharedMemory (TerrainMeta), engine.rs GameObject.GetComponent,
  ScriptableObject/GameObject/AnimationCurve creation, Transform.set_hasChanged; batch.py keys on the built
  binary and builds locally.

## Run
`python3 -I tools/oracle/batch.py` (background; ~5 min once built). Fixing one harness bug: `--only <fns>`
reruns just those (doesn't advance state.json). `--install` before a ship copies proven.tsv.
Gotcha: batch.py's mono-oracle build passes its own `--message-format`: through locked.sh's remote route,
remote-build.sh builds the main workspace and fetches no mono-oracle binary (2026-12-12).

Memory: ordinary fns peak at 1.84 GB, 1.5 GB of it loading the seeds (50 fns, 2026-12-13). widen.rs once cloned the
whole vector per possible edit before its cap: BasePlayer.EnsureDismounted grew 1.3-1.9 GB/s. Now lazy, and limits.py
kills and records a fn over 300 s or 4 GB.

## Known SKIP classes (fails.md § Skip reasons has counts)
- vanilla every input a no-op even after widening: state one field can't reach (a mounted entity, a parent).
- ours not ported / no invoker: no hand port (emit side: no emitted body).
- MissingMethodException: a long tail of icalls, each a few fns (synth.log `internal call to "…"`, once per
  process). Physics queries and Rigidbody writes stay unrouted on purpose (BATCH.md § Limits).
- `no class IdleState|PatrolState|State_Deactivate|…`: a node typed by a short nested name several outer classes
  define; resolving needs the fn's outer class as context.
- self-check `ret` / field: oracle replay ≠ recorded post (harness gap per fn).
- arg SaveInfo/HitInfo can't decode; no Item args (BATCH.md § Limits: ours has no Item invoker either).
- pre incomplete: the probe didn't capture fields vanilla reads.

## Known artifact classes still in fails.md (check before acting)
- `~wN` inputs (widen pass) may be states play never reaches.
- fail-unmodelled rows are ours' unset pre fields (binds), not port bugs.

## Next
- Nested short-name node types (above); Item args once binds has an Item invoker (oracle side: non-entity
  node ids as args, an ItemDefinition builder).
- Recapture with `fxt` (Time.fixedTime) for the vehicle save vectors (coordinator, 2026-12-13).
- ranges.rs unit test doesn't run (mono-oracle bin has `test = false`).
