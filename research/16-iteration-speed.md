# 16 — Graphics-parity iteration speed (state-dump loop)

Measured 2026-10-28 on run3 (build 26140533, 5 scenes of data/fidelity/state.toml). Loop:
docs/client/STATE-DUMP.md § Session.

## Where the time went (before)

| Stage | Wall | Notes |
|---|---|---|
| rsf-game rebuild, one-line edit | ~10 s | touch-only 7 s; -j6 vs -j16 no difference. Not a bottleneck. |
| Vanilla pass (director) | 47 s at settle 5 s / hold 4 s; ~112 s at the current settle 10 s / hold 12 s | hold was raised only to fit the slow object dump. |
| Object dump (tracer), per scene | ~10.5 s wall for 3.3–4.3 s of work | 4 ms budget per 16 ms window; dumps queued into the next scene. |
| Tracer host write | MemoryError once | `json.dumps(indent=1)` of a 60 MB dump. |
| gputap decode | 23 s offline cold, 6.3 s warm file cache; OOM-prone with the client up | scans every install shader per decode (1.4 GB commit); ran synchronously in gputap.py's poll loop. |
| `state-run.sh` (ours) | 67.7 s | state_match 3 s + render 53 s (5 x 10 s settle) + 10 serial statediffs ~11 s. |

## Changes

1. **gputap decode** (`bfd67b3`): identification cached per install build in
   `out/state/<build>/gputap-ident.json`. Cold 6.3 s / 1.4 GB -> warm 4.6 s / 0.28 GB; outputs
   byte-identical. Primed for 26140533. Decodes run in the background, below-normal priority.
2. **Object dump** (`6d17f3d`): one-go dump by default (`--dump-budget-ms 4` restores the old
   behaviour), exclusive-scheduled getters, per-dump texture-info cache, `--runtime v8`, streamed
   host write. Scratch benchmark of getter + object work per material: QuickJS cooperative
   300 us, QuickJS exclusive 185 us, V8 ~110 us. **Not yet measured against the live client.**
3. **Our side**: `rsf-game --settle-ms` / `SETTLE_MS` (default 2000) in state-run.sh, parallel
   statediffs, state_match skipped when up to date, material list sorted with a content
   tie-break (duplicate `(name, shader)` LOD materials made file order vary).

## Our side: settle vs results

Compared with `t_ms` and per-frame temporal cloud state (`_BlueNoiseOffset`, `_CurrBlockOffset*`)
dropped. beach_inland, beach_sea and beach_evening are identical at every settle tried (0–10 s).
hill_slope and spawn_square **differ run to run at any settle, including two 10 s runs**: a few
materials appear or not (signs_backlit_*, tires, small_junk, office_trims, wallLight_on_warm) and
some streamed texture sizes differ (industrial_doors_*). The settle length doesn't affect this.
It is pre-existing variation in visibility/streaming and is still open. Settle is cut to 2 s since
10 s buys nothing.

## After

| Stage | Before | After |
|---|---|---|
| `state-run.sh` render + diff | 67.7 s | 16 s (2 s settle) |
| `NO_RENDER=1` re-diff | ~14 s | 2.5 s |
| gputap decode (warm) | 6.3 s, 1.4 GB | 4.6 s, 0.28 GB |
| Object dump per scene | ~10.5 s wall | expected ~2–2.5 s, one hitch (unverified) |

## Still needs the user

- A live session to confirm the one-go dump: `*.meta.json` should show `windows` = 1 and a
  sensible `work_ms`; the client must survive the hitch. Then lower `hold_ms` in
  data/fidelity/state.toml from 12 s to ~4–5 s (pass ~112 s -> ~75 s). Try `--runtime v8`.

## Recommended loop

Edit -> `tools/fidelity/state-build.sh rsf-game` (~10 s) -> `tools/fidelity/state-run.sh
26140533 <label> data/fidelity/state.toml` (~16 s). Treat hill_slope/spawn_square material-set
findings as noise until the run-to-run variation is fixed.
