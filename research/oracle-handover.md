# oracle line handover

Slot /srv/agents/work/rf-slot-oracle. Doc: docs/oracle/BATCH.md (usage, proof rule, outputs, incremental).

## Shipped in oracle-batch-1
- tools/oracle/batch.py (driver), tools/oracle/table.py (table.tsv, fails.md, proven.tsv), test_table.py.
- tools/mono-oracle/src/synth.rs (vanilla side, per-fn keyed, crash-resumable), ranges.rs (observed-range
  mutation), pose.rs (save → Transform localPosition), mono.rs (legacy unhandled-exception policy: a
  finalizer throw aborted Mono, CompleteTrain.Cleanup).
- rsf_vectors::paired (values proved per pass), Vector::oracle (saves not compared on synthetic vectors),
  Report::outcomes_to_env (`RSF_VECTORS_OUTCOMES`) in all 6 crates' vector tests; `RSF_VECTORS_EMIT` in rsf-server's.
- porttags `changed` (select's diff walk → tags or ALL); progress counts data/oracle/proven.tsv as verified.

## Run
`python3 -I tools/oracle/batch.py` (background; ~5 min once built). Fixing one harness bug: `--only <fns>`
reruns just those (doesn't advance state.json). `--install` before a ship copies proven.tsv.

## Known SKIP classes (fails.md § Skip reasons has counts)
- vanilla every input a no-op: the fn changed nothing readable (getters returning default, guards).
- ours not ported / no invoker: no hand port (emit side: no emitted body).
- vanilla seed threw MissingMethodException / TypeInitializationException (TerrainMeta, VehicleModuleSeating):
  engine stubs missing in mono-oracle (stubrank.py ranks them).
- `no class Cow|Sheep|Bear|Boar|…`: types outside Assembly-CSharp's default namespace lookup.
- self-check `ret` / field: oracle replay ≠ recorded post (harness gap per fn).
- arg SaveInfo/HitInfo can't decode: struct/class args the oracle can't build.
- pre incomplete: the probe didn't capture fields vanilla reads.

## Known artifact classes still in fails.md (check before acting)
- `*.transform.rotation` fails (PatrolHelicopterAI, BaseVehicle.IsMoving): a part's/host's rotation the oracle
  reads from fields while ours takes it from the save; rotation priming is TODO(exact) in pose.rs.
- fail-unmodelled rows are ours' unset pre fields (binds), not port bugs.

## Next
- Rotation from save (pose.rs), then rerun `--only` the rotation fns.
- vec-all capture (autoprobe handover § Next capture) multiplies seeds.
- Engine stubs by SKIP count; ranges.rs unit test doesn't run (mono-oracle bin has `test = false`).
