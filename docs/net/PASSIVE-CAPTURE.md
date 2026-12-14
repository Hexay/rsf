# Passive vector capture

Vectors for wired, tagged methods with no vector, captured during an existing vanilla session
(botfarm repro, a botfarm run, a corpus or repro capture) rather than a directed scenario.

## Loop

1. `OUT=out/passive tools/passive-probes.sh` writes `$OUT/probes.toml`. It takes `porttags unvectored`
   (covered ∩ coverage hit ∩ no vector file), drops methods above `HOT` census calls/h into `hot.tsv`,
   writes any missing rsre packets, and generates one `save = true` vector probe per fn with
   `cap = 2` (per second) and `max = 24` (per arm). Packets rsre can't build go to `packet-failed.txt`.
2. Arm it on a running vanilla: `botfarm repro run <script> --probes $OUT/probes.toml` (PROBES.md
   § Re-arming a running vanilla). Don't use `repro up --probes`: see § Gotchas. Take `probe.jsonl`
   from the window (`r<n>/`).
3. Extract into a private dir: `cargo run --release -p rsf-vectors --bin vectors -- r<n>/probe.jsonl
   --out <dir> --cap 24 --per-shape 2`.
4. Bench: `RSF_VECTORS_DIR=<abs dir> RSF_VECTORS_STATUS=<file> cargo test --profile sim -p rsf-server
   --test vectors -- --nocapture`. Only the rsf-server bench reads `RSF_VECTORS_DIR`.
5. Install by hand: copy the fns that pass or fail (not skip-only) into
   `data/vectors/server/<dir>/`, with a `known.txt` for the fails you keep. Never write
   `data/vectors` in place from a capture.

`max` is off unless a probe sets it; without it the tap's bytes are unchanged (PROBES.md § Caps).

## Measured: repro gather (26139947, bigmap)

Each session ran the same window twice (`data/repro/gather.txt --reset --seed 1`), once without
probes and once with them. Probes: 1,416 unvectored fns, 114 of them hot (> 2M calls/h); 1,302
probes patched 1,533 methods.

| | 2026-11-24 | 2026-11-25 (installed) |
|---|---|---|
| Arming (`rsf.probes`, once per arm) | ~194 s | ~173 s (box load ~7) |
| Play phase, without → with probes | 86.4 → 89.5 s (+3.6 %) | 86.8 → 98.6 s (+14 %) |
| Vanilla CPU over the run (arming included) | 64 → 309 s | 85 → 244 s |
| Tap: lines, bytes, probe time | 13,836, 370 MB, 21.5 s | 95,852, 372 MB, 14.6 s |
| Fns with vectors (none overlaps an existing file) | 597 | 607 (2,603 vectors, 116 MB) |
| Bench: pass with no fail / any fail / skip-only | 14 / 67 / 516 | 82 / 49 / 476 |
| Same, a fail-unmodelled counted as a fail | — | 62 / 49 fail + 23 fail-unmodelled |

- The second session's tap writes the skip line of a callee past `max` under an open record. The
  first dropped those, which showed up as false `vanilla none ours X` callee fails. Its bench also had
  the Save chain msg and unmodelled-pre rules (PROBES.md § Vectors), and `loadingTimeout` excluded.
- Installed: `data/vectors/server/passive-gather/`, the 131 fns with a pass or a fail (2.6 MB). Its
  `known.txt` names each fail's class. The skip-only files are mostly large `pre` graphs
  (`BaseNetworkable.Spawn` alone is 34 MB).
- `data/vectors/server/fxt-vehicles/` (2026-12-13): the 129 fns whose vectors carry a vehicle or train save
  (passive-gather, autoprobe vec-er/vec-near), recaptured with `fxt` (`Time.fixedTime`: vanilla's fixed steps
  fall at k/16 + 1/32). One census-run, `autoprobe-arm.py --only`; 124 captured, 53 installed (pass or fail
  vectors only; CH47HelicopterAIController.AttemptMount left out: unsettable pre only).
- `BaseNetworkable.SendNetworkUpdateImmediate` was recaptured alone with its viewers
  (`net.group.subscribers.*.player`) and a corpse's `parentEnt` (include.txt): 6/19 → 15/20 pass.
- The second capture's skips: arg not recorded (427 vectors), no invoker (397), signature (327),
  not ported (319), pre field not settable (297).

## Gotchas

- Arm after load, never at boot. At boot, the probes' prefixes throw NullReferenceException in
  `BaseNetworkable.Spawn` during `SaveRestore.Load` ("Error loading save") and in
  `DecorComponentEx.ApplyDecorComponents`, and the boot never finishes (2026-11-25).

- Arm callees before their callers: Mono inlines a small method that isn't patched yet when its caller is compiled, and the
  caller's vector then lacks that callee, unmarked. 2026-12-13: 76 of 103 caller/accessor pairs lost it with the caller
  first, 0 of 32 with the accessor first. Smallest first isn't enough: a 23-instruction callee was inlined too
  (`BaseMonoBehaviour.LogEntry` into `BaseCombatEntity.Heal`). List the callees a capture may have lost in the vector's
  `unrecorded`, with `partial`.

- Export a private `TAP_BIN` for any non-master tap build (`botfarm repro up` and tools/tap-run.sh
  default to the shared `out/tap-bin/<build>`). msbuild re-copies only a newer DLL, so a stray build
  there gets deployed by every worktree whose tap obj is older.

- `botfarm repro` stages libsteam from `target/sim/build`, which is empty when cargo's build dir
  is elsewhere (`CARGO_BUILD_BUILD_DIR`). Copy it from `<build dir>/sim/build/steamworks-sys-*/out/`
  into `target/sim/` first.
- Saved `RealTimeUntil`/`RealTimeSince` fields read `realtimeSinceStartup` at save time. A capture
  holds no exact value for them, so they miss by ulps (`basePlayer.loadingTimeout`). Exclude them,
  or list them in `known.txt`, before installing.

## Queue probes

Committed probes for fns no hand toml names: `tools/autoprobe.sh` (`ONLY=emit-ready` etc.) writes
`data/vector-probes/server/auto-<group>-<n>.toml` from fix-emit's near.tsv (emit-ready, emit-near) and the
vector queue's bucket c, each `probes-gen --vectors --wide` (cap 4, max 24; `-hot` files cap 1, max 8).
`--wide`: a closure rsre cut adds `@BaseEntity` (+ `@<this>` for a part), `rng`, `invokes`
(probes_vectors_wide.rs); iterator/async fns are left out (index.json `<Name>d__#`).
- Check against hand probes: `tools/autoprobe-check.py <toml>` (fields vanilla wrote in their vectors that
  the generated probe records). 2026-12-12, 16 hand fns: 29/51 by name, +12 in the save, +4 `@BaseEntity`;
  the rest were held classes, now include.txt lines.
- Capture: `tools/census-run.sh` with `PROBES=<auto file>` (armed in its first window), `CENSUS=0`,
  `RSF_PROBE_MAX_MB=8192` (the tap's default stops an arm's records at 1 GB), on an own clone; then § Loop steps 3–5
  on `out/botfarm/<run>/probe-all.jsonl`: the windows' slices miss what was recorded between arming and r1's mark.
