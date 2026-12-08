# fix-cleantests handover

Test-code cleanup: fewer test binaries, no empty doctest passes, dead ignored tests out. Measurements in
`out/cleantests/{before,after}/` (`summary.txt`, `run-*.json` per binary with `--report-time`,
`cargo-timing.html`); scripts were scratch (`measure.sh`: `cargo test --no-run --timings`, then each test
executable run from its package dir with `RUSTC_BOOTSTRAP=1 … -Z unstable-options --report-time --format json`).

## Before → after (gate packages, `fixgate.sh --cargo` set, quiet box)

- Test binaries 80 → 53; tests run 1438 → 1439 (statediff split), ignored 59 → 57.
- Run wall, binaries back to back: 43.9 s → 38.3 s (replay 5.0 → 2.7 s; vectors noise ±2 s).
- Doctest phase (9 libs, 0 doctests between them): ≤10.8 s → 0 (the gate's test log had 9 empty `Doc-tests`).
- Cold test-compile CPU 144.3 s: 28 units removed (20.4 s); their code now compiles inside `ai` and `server`.

## Changes

- `[lib] doctest = false`: rsf-ai, -deploy, -farm, -io, -nav, -npc, -physics, -plugins, -vehicle (none had one).
- `[[test]] emit_vectors required-features = ["emit"]` (rsf-server, rsf-io): no empty binary in the gate.
- rsf-server `tests/{car_attach,car_body,car_detach,car_fall,loopback,rcon}.rs` → `tests/server/tests/`
  (filter `--test server car_body_oracle -- --ignored`).
- rsf-ai `tests/*.rs` (20 binaries) → `tests/ai/` (one target: `--test ai <name>`).
- replay `statediff::tests::a_loaded_window_saved_at_once_is_identical` → `_s1` / `_s4` (parallel; same filter matches both).
- Deleted: `tests/server/tests/spawn_vanilla.rs`, `tests/server/tests/vanilla.rs` (ignored, build 25675327 inputs
  gone since the devbox2 move: out/truth/25675327, out/m2, out/tap/25675327). `craft_data`'s ignored test
  retargeted to out/truth/26139947 (passes).

## Not done / for main

- `server_vectors` (≈21 s, half the run stage) is two serial passes; running the shuffled pass on its own
  bench in parallel would halve it, but a fresh bench exposes a latent leak: `BasePlayer.EndActiveConversation
  vec-vendor2#14` changes outcome (sequential fresh bench too, so not concurrency). Fix the leak first.
- Silent skips in the gate on this box: rsf-physics `golden_raycast` (bit-exact; trace in a sibling
  checkout that didn't move), `tests::plugins::oxide_plugins_load…` (out/modscan source absent).
- Stale refs (docs): AI.md `--test lives|vision` → `--test ai`; research/vehicles/car-sim.md and SERVER.md § Tests
  name the moved files.
