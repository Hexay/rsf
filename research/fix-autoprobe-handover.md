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
  One arm per session, so `max` caps a fn's records for the whole session: r1 held 230 of the 238 fns recorded.
  Windows ran 260–1370 s (the replay of ours per window plus box load): 100 min = 10 of the 19 scripts.
- Emit-ready (2026-12-12): 238/417 fns recorded, 1287 vectors (out/autoprobe/vec-er, 31 MB). Bench:
  pass 128, fail 16, fail-unmodelled 9, skip 1134 (568 "not ported": emit candidates have no rsf-server port).
  Installed data/vectors/server/auto-emit-ready/ (39 fns with a pass or fail; known.txt for the 16 fails).
  The skip-only vectors stay in out/autoprobe/vec-er for fix-emit's emitted ports.
- Emit-near (2026-12-12, MINUTES=200, 61 windows, 33 of them < 60 s): 322/406 fns recorded, vectors in
  out/autoprobe/vec-near (54 MB). Bench: pass 11, fail 2, skip 1400 (716 not ported, 191 no invoker).
  Installed data/vectors/server/auto-emit-near/ (5 fns).
- Next capture arms every chunk still missing vectors in one pass (main, 2026-12-12):
  `tools/autoprobe-arm.py <arm.toml> data/vector-probes/server/auto-*.toml --have out/autoprobe/vec-er --have …`.
- Uncalled emit-ready fns by census system: out/autoprobe/er-uncalled-by-system.tsv.
- Clone /srv/agents/work/rust-builds/26139947-autoprobe (port 29380) kept for the next capture.
