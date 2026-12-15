# rsf_server build memory (2026-12-01/02, devbox2)

Goal: fit more heavy (`rsf_server` codegen) rustcs in the 50 GB session scope.

## Method

- `cargo build -q -j 4 --profile sim -p replay` in rf-speed-mem, local (`REMOTE_SLOTS=0 tools/locked.sh build`),
  `nice -n 10`. A measuring RUSTC_WRAPPER takes `heavy` itself and times the rsf_server rustc with
  `/usr/bin/time` (peak RSS = `%M`). Variants are passed as `--config profile.sim.package.rsf-server.*`.
- cold = rsf_server incremental dir deleted; edit = add or remove `std::hint::black_box(0u8);` in
  `lifecycle.rs::spawned`, two runs.
- The box was busy throughout: 2 heavy rustcs plus a `-j 6` regress at once. Wall times vary ±40%, so compare
  CPU (user s) between variants. Peak RSS is stable to about ±1 GB.
- Passive sampler over 4 h (every rsf_server codegen rustc on the box, any agent): n=31, peak p50 12.9,
  p90 14.1, max 17.1 GiB (main checkout); wall p50 592 s, p90 828 s.

## rsf_server rustc (`--emit=metadata,link`)

| variant (rsf-server in sim) | cold peak GiB | cold wall / CPU s | edit peak GiB | edit wall / CPU s |
|---|---:|---:|---:|---:|
| base: cgu 32, line-tables-only, incremental | 13.2–14.1 | 594–676 / 1508–1801 | 10.0–12.7 | 401–800 / 1055–2269 |
| codegen-units 256 | 13.8 | 831 / 2553 | 8.6–10.5 | 496–583 / ~1440 |
| codegen-units 64 | 13.9 | 603 / 1709 | 10.0 | 395–557 / 1057–1216 |
| cargo `-j 2` | 12.0 | 851 / 1518 | 11.3–12.1 | 564–840 / 1023–1456 |
| **debug = false** | **11.4** | 1255* / 1624 | **9.8** | **289–329 / 812–949** |
| debug = false, incremental off | 10.6 | 507 / 1415 | 10.7 | 426–473 / ~1240 |
| debug = false, `-C lto=off` (rsf_server only) | 11.8 | 381 / 1021 | 7.6 | 92–112 / 235–249 |

\*381 s of system time: the box was under memory pressure during that run.

Where an edit's time goes (`-Ztime-passes`, base, 557 s): LLVM_thinlto 376, LLVM_passes 118, codegen_crate 71,
metadata 22. Thin-local LTO across the 32 CGUs redoes nearly every module, so an edit costs 70–100% of a cold
build. More CGUs don't help, and incremental saves only about 25% of CPU.

## Replay (`regress run --fresh -j 1`, peak RSS, user s, 2 runs each)

| entry | RSS GiB | debug=false (thin LTO) | `-C lto=off` | master ba76dec29 |
|---|---:|---:|---:|---:|
| vehicles-gunpairing | 1.15–1.17 | 34.2 / 36.2 | 42.2 / 42.7 | 37.5 / 37.0 |
| gather8-animals-r1 | 0.92 | 15.0 / 15.2 | 17.1 / 16.5 | 14.7 / 14.9 |
| siege-explosive-r2 | 0.88–0.90 | 7.7 / 7.5 | 8.9 / 9.0 | 7.5 / 7.4 |

No vanilla RustDedicated was running during the session, so none was sampled.

## Decision

- Landed: `debug = false` for rsf-server in `profile.sim`. Peaks drop about 2 GB cold and 0.5–1 GB on edits,
  and edit CPU drops 25–40%. Replay speed is unchanged. Backtraces keep rsf-server fn names but lose file:line.
- Landed (fix-ltooff): `-C lto=off` for rsf_server only, in agent iteration builds. See § lto.
- Rejected: codegen-units 64 or 256 (no memory gain, more CPU), incremental off (+30% edit CPU, same peak),
  `-j 2` (−1.5 GB cold but slower). Not measured: split-debuginfo (moot with debug = false), opt-level 1.
- Heavy slots in 50 GB, worst case: gate `-j 7` at p90 is ~8.5 GB, other anon ~3 GB, and page cache needs a few GB.
  - base, 2 slots: 2 × 14.1 + 11.5 = 39.7 GB. Safe; 3 slots would need 53.8.
  - debug=false, 3 slots: about 3 × 12.5 + 11.5 = 49 GB. No room for page cache, so keep 2.
  - lto=off, 3 slots: 3 × 8 (edits) + 11.5 = 35.5 GB, or 47 if all three are cold builds.

## lto

tools/rustc-wrap.sh adds `-C lto=off` to the rsf_server rustc unless `RSF_LTO=thin`. A profile can't set lto per
package. Thin builds:
- tools/fastgate.sh exports it;
- tools/replay-at.sh archive builds; remote-build.sh forwards the variable.

`replay --build-info` prints the mode as `lto`.

rsf-server's build.rs declares `rerun-if-env-changed=RSF_LTO`, so cargo rebuilds the crate when the mode flips.
Each flip costs one cold rsf_server compile.

Why scoped: lto=off replays each entry about 1.31× slower (p50). A full A/B with an lto=off B took 565 s for B
against 431 s for A, and the gate is CPU-bound.

Proof:
- Full byte A/B lto=off vs thin (merge base 1867b5fd9): 0 DIFF of 233, so floats don't move.
- det-twice on vehicles-gunpairing, gather8-animals-r1, siege-explosive-r2.

Final config (debug = false; meas.tsv labels `final`, `final-thin`):

| rsf_server build | peak GiB | wall s | CPU s |
|---|---:|---:|---:|
| lto=off, edit (2 runs) | 7.73 / 7.58 | 98 / 94 | 244 / 213 |
| lto=off, cold | 11.8 | 421 | 1090 |
| thin, cold | 12.1 | 542 | 1473 |

HEAVY_SLOTS was 3 from here until 2026-12-04; see § Budget.

## Budget (2026-12-04)

Session scope: MemoryHigh 46 GiB, MemoryMax 50. Everything below is charged to it (GiB):

| consumer | GiB | source |
|---|---:|---|
| /tmp tmpfs (shmem: scratchpads) + agents, cargo | 6.5 | scope memory.stat, 12-04 09:05 |
| rsf_server rustc: lto=off edit / lto=off cold / thin cold | 7.7 / 11.8 / 12.1–13.1 | § lto; 12-04 09:03 ps |
| rsf_server clippy (prepush, metadata only) / check | 4.7–13.5 / 3.4 | 12-04 09:03 + 09:36 ps; 12-01 |
| gate main slot (-j 7) / small lane (-j 3) | 8.5 / 5.7 | § Decision; 12-04 replays ~1.9 each |

What thrashed (scope swap full, pressure full avg300 ~45%, 04:37–08:35): three lto=off rsf_server rustcs
(rf-clocks, rf-car-sim, rf-livestock-tapA) took all 3 heavy slots at 04:38 and held them 14064–14203 s instead of
~400, beside a med-65 gate hold and a small-lane hold: 3 × 11.8 + 8.5 + 5.7 + 6.5 ≈ 56. No thin rustc ran then
(rf-bisect's waited in its thin slot for heavy). At 09:03, 2 thin + 2 clippy + a gate hold: 13.1 + 10.6 + 9.4 +
7.6 + 6.5 ≈ 47. At 09:36 (pressure full avg300 57%), four prepush clippy rsf_server rustcs, one per build slot and
none in heavy: 13.5 + 8.2 + 7.5 + 5.3 ≈ 35 beside a -j 7 gate A/B. In out/.locks.log 12-01 16:00 → 12-04 09:00,
3 heavy at once totalled 4.4 h, ~0.5 h of it outside the thrash, so the third slot bought almost nothing.

So HEAVY_SLOTS = 2, and an rsf_server check/clippy takes a heavy slot like a codegen rustc (never a thin one;
tools/rustc-wrap.sh): at most 2 rsf_server rustcs of any kind. Worst, every peak at once:
2 × 13.5 + 8.5 + 5.7 + 6.5 ≈ 48 (High 46, Max 50); typical (thin cold + lto=off edit) ≈ 41.
Not done: one `thin` slot (thin cold ≈ lto=off cold, so it doesn't change the sum, and the 12-04 event had no thin
rustc); remote-first thin builds (remote is ~1.7× slower, and the cap above already fits).

## Admission (2026-12-13)

tools/mem-admit.py's reserves (docs/net/LOCKS.md § Memory admission), GiB:
- heavy 16: rf-vecstatus's rsf_server lib rustc (lto=off, incremental) had VmHWM 15.9, ~0.3 of it file pages, so
  § Budget's 13.5 is out of date.
- gate 1.9 per replay at once: 25 entries with dets at -j 7 took 12.94 (§ Budget's 8.5 had fewer dets), 5 took 6.86.
- light 1.5: fn-check.sh's vector run over all 3,915 vectors took 1.35, one fn's 1.0-1.2; its compile 0.5 before that.
- vanilla 4.0 per server, above the one measured peak, 2.8 (out/capture/cap-trial.mem, size-2000 world, under pressure,
  so possibly low). Re-measure a larger world before running one beside two heavies.
- synth 2.5: 1.79 GB on BasePlayer.EnsureDismounted, 1.63 GB over 50 ordinary fns; limits.py kills it at 4 GB.
- margin 4 for build/thin slots: two vector test runs held 1.5 together (out/gate/testmem-20261213.tsv, 50 samples).

out/gate/peaks.py <hours> records each gated hold's real peak in out/gate/peaks.tsv.

## Probe

`probe::open`/`open_bridged` are `#[inline]` generic shims over a `dyn FnMut` `open_as`/`record::start`/`When::admits`
(and a `&dyn Fn` `frames::callers`). As generics, these were copied into each of the ~6,200 `#[hit]`/`#[port]` fns and
made up 70% of rsf_server's machine code. Measured 2026-12-15: rsf_server lib rustc, sim, lto=off, local, 2 samples each:

| | wall s | CPU s | peak GiB |
|---|---|---|---|
| cold, generic | 445 / 500 | 1106 / 1348 | 13.3 |
| cold, dyn | 296 / 247 | 587 / 503 | 7.5 |
| one-fn edit, generic | 120 / 154 | 315 / 380 | 9.0-9.1 |
| one-fn edit, dyn | 126 / 113 | 362 / 332 | 7.9-8.0 |

Byte-neutral (ab-bytes on 16 entries, and on 2 more with every fn traced); replay time within 2%.

## Edit builds

lto=off builds (every agent build) compile rsf_server at `-C opt-level=1 -C codegen-units=256` (tools/rustc-wrap.sh);
RSF_LTO=thin builds (fast gate, nightly, archive, replay-at.sh) keep the profile's O2 / 32 CGUs. Measured 2026-12-15,
rsf_server lib rustc, sim, local, 2 samples each, after § Probe:

| | wall s | CPU s | peak GiB |
|---|---|---|---|
| cold, O2 cgu 32 | 296 / 247 | 587 / 503 | 7.5 |
| cold, O1 cgu 256 | 204 / 223 | 432 / 499 | 7.4 |
| one-fn edit, O2 cgu 32 | 126 / 113 | 362 / 332 | 7.9-8.0 |
| one-fn edit, O1 cgu 256 | 63 / 62 | 138 / 135 | 7.1 |

Byte-neutral: ab-bytes on 32 entries (physics, item physics, vehicles, metabolism, climate), vector outcomes identical.
Cost: replays run ~15% slower (ai8-hunt 15.1 → 17.8 s, physics-corpse-settle 24.8 → 28.6 s, vehicles5-carshove
5.9 → 6.2 s). Anyone timing replays or chasing a perf regression must use a gate-profile build (`RSF_LTO=thin`, or
`tools/replay-at.sh`'s archive), never an agent build.
