# Passive vector capture

Vectors for wired, tagged methods with no vector, captured during an existing vanilla session
(botfarm repro, a botfarm run, a corpus or repro capture) rather than a directed scenario.

## Loop

1. `OUT=out/passive tools/passive-probes.sh` writes `$OUT/probes.toml`. It takes `porttags unvectored`
   (covered ∩ coverage hit ∩ no vector file), drops methods above `HOT` census calls/h into `hot.tsv`,
   writes any missing rsre packets, and generates one `save = true` vector probe per fn with
   `cap = 2` (per second) and `max = 24` (per arm). Packets rsre can't build go to `packet-failed.txt`.
2. Arm it on a running vanilla: `botfarm repro run <script> --probes $OUT/probes.toml` (PROBES.md
   § Re-arming a running vanilla), or `repro up --probes`. Take `probe.jsonl` from the window (`r<n>/`).
3. Extract into a private dir: `cargo run --release -p rsf-vectors --bin vectors -- r<n>/probe.jsonl
   --out <dir> --cap 24 --per-shape 2`.
4. Bench: `RSF_VECTORS_DIR=<abs dir> RSF_VECTORS_STATUS=<file> cargo test --profile sim -p rsf-server
   --test vectors -- --nocapture`. Only the rsf-server bench reads `RSF_VECTORS_DIR`.
5. Install by hand: copy the fns that pass or fail (not skip-only) into
   `data/vectors/server/<dir>/`, with a `known.txt` for the fails you keep. Never write
   `data/vectors` in place from a capture.

`max` is off unless a probe sets it; without it the tap's bytes are unchanged (PROBES.md § Caps).

## Measured: repro gather, 2026-11-24 (26139947, bigmap)

The same window ran twice (`data/repro/gather.txt --reset --seed 1`), once without probes and once with them.

- Probes: 1,416 unvectored fns, 114 of them hot (> 2M calls/h). 1,302 probes patched 1,533 methods.
- Arming took about 194 s of wall time before the window (`rsf.probes`, one-off per arm).
- Play phase: 89.5 s with probes against 86.4 s without (+3.6 %). Vanilla CPU over the whole run,
  including arming: 309 s against 64 s.
- Tap: 13,836 records, 370 MB, 21.5 s of probe time. 1.15M calls were maxed and 165k capped.
- Extract: 597 fns gained vectors (2,811 vectors, 112 MB). None overlaps an existing vector file.
- Bench (rsf-server): 14 fns pass with no fail, 67 fail, and 516 are skip-only.
  - The failures are 252 vectors. 28 of the first fails are `basePlayer.loadingTimeout` off by
    2–68 ulps (a `RealTimeUntil`, saved by `BasePlayer.Save`; see § Gotchas).
  - Skips: `pre <field>: not settable` (980 vectors), `no invoker (signature)` (446),
    `not ported` (410; some of these are ported in other crates, whose benches don't read
    `RSF_VECTORS_DIR`), and arg/signature gaps.
- The fns with an outcome (81 fns, 0.9 MB) are the install candidate. The skip-only files are
  mostly large `pre` graphs: `BaseNetworkable.Spawn` alone is 34 MB.

## Gotchas

- `botfarm repro` stages libsteam from `target/sim/build`, which is empty when cargo's build dir
  is elsewhere (`CARGO_BUILD_BUILD_DIR`). Copy it from `<build dir>/sim/build/steamworks-sys-*/out/`
  into `target/sim/` first.
- Saved `RealTimeUntil`/`RealTimeSince` fields read `realtimeSinceStartup` at save time. A capture
  holds no exact value for them, so they miss by ulps (`basePlayer.loadingTimeout`). Exclude them,
  or list them in `known.txt`, before installing.
