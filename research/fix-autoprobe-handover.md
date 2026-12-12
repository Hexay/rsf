# fix-autoprobe handover

Line: generated vector probes for unprobed fns (emit-ready, emit-near, vector-queue bucket c), then their capture.

- tools/autoprobe.sh → data/vector-probes/server/auto-<group>-<n>.toml; `ONLY=` picks groups; reads queue.tsv
  columns by header (vecfirst added `class` 2026-12-12 01:10).
- tools/replay/src/probes_vectors_wide.rs: `--wide` superset rule; `Method.stop` (rsre `Stop`) in probes_vectors.rs.
- tools/packets-ensure.sh: missing rsre packets, a failing batch halved (the old one-at-a-time fallback took
  ~17 min per 200-fn batch). Needs tools/rsre/bin (task rsre:build) in the slot.
- rsre can't packet explicit interface impls (`X.Facepunch.Pool.IPooled.LeavePool`) or fields/properties named
  as methods: out/autoprobe/packet-failed.txt.
- rsre folds a coroutine's `<Name>d__#` into the fn's packet: detect state machines from
  out/decomp/26139947/index.json types, not from the packet.
- tools/autoprobe-check.py: generated vs hand probes; out/autoprobe/sample*.toml = the 31-fn sample.
- Capture: tools/census-run.sh `PROBES=` (first window arms). Status of runs: out/autoprobe/capture-*.log.
