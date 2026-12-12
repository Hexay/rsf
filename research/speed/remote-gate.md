# Remote gate lane (buildbox)

A full `tools/ab-bytes.sh` A/B waiting for the main gate slot can run on buildbox instead. It runs from
`out/regress/.gate-remote.lock` in tools/locked.sh, through tools/remote-gate.sh (local side) and
tools/remote-gate-host.sh (host side).

## Cross-host bytes (2026-12-02)

Precondition: the same binary and inputs must give the same bytes on both hosts.
- Hosts: devbox2 is a Ryzen 7 5800X (8C/16T). buildbox is a Xeon E-2136 (6C/12T). Both run Ubuntu 26.04 with glibc 2.43.
- Inputs: binary out/bin/9a46840b3. data/, the 8 bake dirs, 12 diverse entries' pins and vanilla's libRustNative.so were synced to buildbox.
- Determinism: local det-twice gave 0 of 12 entries differing.
- Result: all 12 entries byte-equal across hosts. That covers ours, randlog, probe, coverage, idmap, pins, det-spawns, aitrace and server.log, plus the statediff verdicts in report.json.
- The only differences are path strings in report.{txt,json} repro lines: cwd, binary path and the +rsf.rustnative path.
- Speed at -j 3: 139 s remote vs 109 s local; per entry 0.9-2.9x local.
- Buildbox load during the run: load1 averaged 16.6 from other users. MemAvailable never went below 12.5 GB.

## Design (approved by main)

- **Who uses the slot.** Only full ab-bytes waiters use it, and only as overflow: a waiter tries the local main slot first. `GATE_REMOTE=0` opts out.
- **Probe.** The probe's verdict is cached in out/.rgate.state (30 s when up, 60 s when down). Every refusal is logged to out/.locks.log as `rgate-down <epoch> <tree> <reason>`.
- **Refusal reasons:**
  - a bench lock (`~/bench*.lock`, including bench-rsf-overload) is held;
  - no replay -j fits under the 20 GB cap (§ Sharing);
  - load1, less a running remote build's `RBUILD_JOBS` (4), is 10 or more (`RGATE_LOAD_MAX`);
  - MemAvailable, less a running remote build's unspent reserve, is under 10 GB (`RGATE_MEM_MIN_GB`).
  The start re-checks the room and the memory floor.
- **Per-job sync, with --delete, into ~/rsf-gate/tree:** the requester's data/, ab-bytes.sh and rm-out.sh, the 8 bake dirs, and the entries' pins (excluding run dirs) and ab-cache dirs.
  - Binaries go to bin/<sha256 prefix>/ and are uploaded only once.
  - Vanilla's .so lives only in ~/rsf-gate/native.
  - Truth installs reach buildbox at the next job; there is no install hook.
- **Cache keys.**
  - The keys are the requester's, passed as `AB_KEYS`, so a remote run reads and stores out/ab-cache under the local inputs.
  - Keys are computed before and after the sync. If a bake moved in between, it syncs again, up to 3 times. Without that check, a wave's truth install landing mid-sync would cache outputs under the wrong key.
- **Running the job.**
  - The whole A/B runs on buildbox at nice 10, both sides of every entry, so no verdict mixes hosts. Its -j is
    4 alone, 2 beside a remote build (§ Sharing).
  - The job is detached, with the same orphan and bench-SIGSTOP handling as remote builds (tools/remote-host-lib.sh).
- **What comes back.**
  - The --out dir: report, summary, regress logs and DIFF/ERROR run dirs, with paths rewritten to the local dir.
  - New out/ab-cache files.
  - A `rgate` line in out/.locks.log: sync/run/fetch seconds, MB up/down, rc.
- **Failure.** Exit 74 before the job starts sends the waiter back to the queue for a local slot.

## Sharing (2026-12-08)

The user raised our buildbox cap from 16 to 20 GB (2026-12-08). The budget lives in tools/remote-host-lib.sh
`gate_room`:

| Consumer | Reserve | Measured |
|---|---|---|
| One remote build (`BB_BUILD_GB`) | 16 GB | rsf_server rustc peaks 13.7-16.0 GB RSS (research/speed/agent-time.md) |
| One gate replay job (`BB_JOB_MB`) | 1.7 GB | 1.1-1.7 GB RSS per replay on buildbox; -j 4 peaked at 6.7 GB in all |

- **Alone**, the gate also takes ~/rsf-build/slot1.lock and runs at -j 4 (6.8 GB), so no remote build starts beside it.
  Old build hosts on unmerged branches see a busy slot, as before.
- **Beside a build**, it leaves the slot to the build and runs at (20 − 16) / 1.7 = -j 2, about 3.4 GB.
  MemAvailable, less whatever the build hasn't yet reached of its 16 GB, must still be 10 GB at the probe and again
  at the start.
- **A build starting beside a gate** (`remote-build-host.sh start`) needs MemAvailable ≥ 16 + `RBUILD_MEM_MIN_GB` (4).
- There is still one remote build slot, so at most one remote rsf_server rustc. The gate never compiles.

## Shards (2026-12-08)

Off by default since the rf-wallrt false pass (2026-12-08: both halves never replayed, the merge said "0 DIFF of
263"); `AB_SHARD=1` opts in until a real sharded run is proven. A failed half (rc > 1, or fewer results than entries)
now fails the whole A/B: rc 2, no trailer, no full A/B record, and it takes over nothing.

A full A/B (tools/ab-shard.sh, run by ab-bytes.sh with `AB_SHARD=1`) is split into two full-class holds:
- **Remote half.** `RGATE_SHARE` (30) % of the entries, picked by a stable hash of the name so their pins stay
  synced on buildbox. It queues remote-only, so it starts as soon as the remote gate frees.
- **Local half.** The rest, local-only (`GATE_REMOTE=0`).
- **Takeover.** When one half ends while the other hasn't begun its hold (no `<out>/<half>/.held`), it cancels that
  half and requeues it on the lane that just freed.
- **Merge.** Both halves merge into the one `--out` dir: summary, report, regress logs, DIFF run dirs and the trailer.
  `ab-shard` lines in out/.locks.log give each half's entries and seconds and the wall time.
- **No split.** When the probe says buildbox is unreachable or benched, the A/B runs as one local hold.

The 30 % share comes from buildbox's ~2.4× slower replays (§ Measurements): 0.3 × 2.4 ≈ 0.7, so both halves end
about together.

## Measurements

Measured 2026-12-02 on one full run: A cfa91cf64, B 9a46840b3, 233 entries, AB_CACHE=1, launched directly
(`AB_HELD=1 AB_REMOTE=1`) once the probe passed.

**Correctness.** All 233 entries came back DIFF, all on coverage.json, since the code changed. 112 also differ on
det-spawns.jsonl, but only in the `site` line numbers, which ab-bytes doesn't strip and wave-hashes does. Leaving
out those two files, the DIFF set is exactly the 34 entries the wave's byte ratchet flagged for the same pair: 0
missed, 0 extra.

**Time.**

| Step | Time | Note |
|---|---|---|
| Sync | 238 s | First pin sync, 4.5 GB up. A no-change sync of 2 entries takes 2 s. |
| B side | 1402 s | |
| A side | 1234 s | |
| Judge | about 3450 s | 233 `statediff --ab` runs, because every entry was DIFF. |
| Fetch | 1227 s | 3.3 GB of DIFF run dirs. |
| Total | 7552 s | |

The replays alone are 2636 s for 466 at -j 4. That's about 2.4x a local full A/B's replays at -j 7. A normal A/B
is mostly `same`, so its judge and fetch are small.

**Load.** Our RSS peaked at 6.7 GB. Buildbox MemAvailable never went below 7.6 GB, with other users on it.
Load1 averaged 21.9, our -j 4 included.

**Probe.** 15 refusals in 53 min: 11 for a remote build and 4 for load1 ≥ 10. Buildbox is often unavailable.
