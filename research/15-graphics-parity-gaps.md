# Graphics parity: extraction gaps (audit 2026-10-27)

Question: do we extract everything possible from vanilla to make divergences easy to spot and fix?
Short answer: what we extract per frame is broad. The waste is in **what gets ported before it's
traced**, **references that carry our own guesses**, and **localization done by hand**.

## What exists

| Channel | Vanilla | Ours | Diff |
|---|---|---|---|
| Screenshots | PrintWindow on director signal | `rsf-game --fidelity` | `fidelity compare` (ΔE/SSIM/edges, `likely:`) |
| RenderDoc frames | per-pass EXR, full dumps for a few draws, constants for ~400 | `--dump-passes` (passes, gbuffer, class, `inputs.json`, drawlist) | `fidelity passes`, `attrib`, `drawmatch` |
| Captured constants | `shader-oracle runtime` → named `runtime.json` | `--replay-capture` renders from it | by eye / pass metrics |
| Runtime setters | Frida tracer: 31 Unity setters, snapshots, `--series` | `inputs.json` | `tracer/compare.py` |
| Shader maths | DXBC per variant (`rsf-shader-dump`), run on D3D11 | WGSL on wgpu | `shader-oracle run/sweep/replay` (per term, **surface shaders only**) |
| Client code | Ghidra on-demand decompile | — | prose in `research/il2cpp/*.md` |

## Evidence of waste (git, 10-19 → 10-27)

About 25 named inputs were tuned or ported, and about 15 were corrected later. Categories, most
common first: colour space/upload encoding, C#-set constants (fog floor, step count, scale
factors), timing/easing/clocks, LOD/keyword selection, assumed globals. Two static decompile reads
were wrong (cloud bottom offset, NoiseOffsets.Random), and a trace overturned both. Terrain metallic
was dropped because the oracle reference used the same assumed globals as our client. The
`base_color_multiplier` calibration survived 3 commits.

## Gaps, ranked by expected payoff

1. **The vanilla input snapshot is incomplete.**
   - The tracer misses each setter slot's first call, which is often the one-time init value.
   - It only sees setters, not state: TOD/Climate/WaterSystem fields and QualitySettings are not read.
   - `allconsts` is lost with the `.rdc`.
   - Fix: attach at spawn so slots are hooked before first use. Add Frida object-field dumps for the
     ~10 graphics singletons (TOD_Sky/Components, Climate, WaterSystem, TerrainConfig, QualitySettings,
     RenderSettings, camera). Record quality, resolution and graphics convars in every trace header.
     Keep `.rdc` files, or always run `allconsts`.
2. **The reference renders from our inputs, so it agrees with our guesses.**
   - Fix: feed `shader-oracle reference` from vanilla `runtime.json` plus the trace by default; keep
     our inputs as an explicit flag.
3. **Value provenance is not tracked.**
   - Fix: tag every client constant in `inputs.json` as `traced:<run>`, `rdc:<capture>`,
     `decomp:<addr>`, `config`, `calibrated` or `assumed`.
   - `compare.py` / a `fidelity provenance` report then lists every non-traced value the scene uses.
     That list is the work queue, and calibrations can't hide in it.
   - Rule: a static decompile read that the tracer can observe isn't ported until the tracer confirms it.
4. **The oracle's per-term diff covers surface shaders only.**
   - Sky, clouds (a per-kernel compare exists), grass FoliagePlacement, ocean, terrain and RRP
     lighting are only checked at whole-pass level.
   - Fix: generalize the per-kernel harness. Run vanilla's compute/pixel DXBC with **traced** inputs
     against our WGSL, per output channel. A pass-level miss then names the kernel and the term.
5. **Timing is guessed from single samples.**
   - Fix: add a "transition" director scene (biome cross, TOD sweep, weather step) with `--series` on
     all TOD_*/fog/exposure/cloud properties.
   - Fit the curves automatically (lerp-per-frame, exp, linear) and pin them as tests. This is how
     the fog ease was found.
6. **Localization is manual.**
   - frame → pass → class → draw → input/maths are five commands, read by eye.
   - Fix: one `fidelity triage <run> <scene>` that chains them and prints the top-N ranked causes
     (largest shade-ΔE class → its drawmatch pairs → constant diffs → provenance of those inputs),
     with links into `index.html`.
7. **There is no scoreboard or regression gate.**
   - Fix: append per-scene, per-pass and per-class metrics to a tracked
     `data/fidelity/scoreboard.jsonl` from a pinned vanilla corpus via `--replay-capture` (no user
     needed). `loop.sh` then prints the delta against the last entry.
   - Bump a harness version field when metrics change meaning (FIDELITY.md already warns that
     numbers from different versions can't be compared).
8. **There is no client build differ.**
   - The rsre ledger only resolves server DLLs, so the 8 `/// port:` tags in `sky/` read "no such method".
   - Fix:
     - Per client build, hash each ported function's decompile, matched by string refs and call graph.
     - Hash DXBC per (shader, pass, keywords).
     - Diff both across builds.
     - Give client ports a distinct tag (`/// port(client):`) so `rsre ledger` skips them.
9. **There is no per-pixel debugging.**
   - Fix: `shader-oracle replay --pixel x,y`. Use the RenderDoc shader debugger to trace vanilla at
     that pixel, evaluate our WGSL with the same inputs, and print the first differing intermediate.
10. **Docs are stale.**
    - `FIDELITY.md:960` says variant param blobs are undecoded, which is out of date.
    - `research/13-client-visual-data.md:111-131` (variant matching, "IL2CPP low ROI") is out of date.

## Do first

1 + 3 together: a complete vanilla input snapshot and provenance tags on our side. Together they
turn "is this value right?" into a mechanical diff, and they address most of the history's rework
categories. 2 is a small change with high payoff. 7 makes progress measurable without the user.
