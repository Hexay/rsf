# Iteration speed, 2026-11-24

Window: 11-23 12:17 → 11-24 12:17, compared with the 24 h before. Regenerate with the miners listed at the end.

## Summary

- **Fewer landings per agent-hour:** 48 branches landed (72 before) over 141.8 agent-hours (114.9). That is 0.34 landings per agent-hour (0.63).
- **Agents mostly waited:** they were blocked on a job for 85% of their wall time, and thinking time fell from 22.4 h to 12.9 h.
- **The merge lane is not the bottleneck:** it sat idle 12.8 h, and push→land median is 13 min (11).

## Ranked sinks

| # | Cause | Agent-h lost (prev) | Evidence |
|---|---|---:|---|
| 1 | Gate lock saturated, ~92% unavailable (78%) | ~25 (~15) | Agents queued 29.7 h (21.0) for the gate. A/Bs now run all 221 entries: 116 runs held 13.4 h (7.1), median hold 460 s (40). 54% of A/B waiting was behind merge waves, 45% behind other A/Bs. Named-entry runs queued 10.4 h for 0.2 h of work. |
| 2 | Foreground calls that never returned | 15.2 (5.6) | One python loop ran 13.2 h unnoticed. |
| 3 | Two rustcs at once, 11-23 15:08–17:58 | ~11 | Wave 126's build took 10237 s. Fixed by the `heavy` lock at 22:16. |
| 4 | Per-push pipeline | 15.1 (10.5) | Remote cargo-test holds were 26.4 h (15.4) after sim tests became required before push (9657ad8c3). 3.4 job-hours per landing (2.1). |
| 5 | `heavy` lock queueing | 3.6 | Merge-wave build median 387 s (321). |
| 6 | False NOT LANDED | ~1.2 wave-h | 6 waves, 7 branches: all merged, but each branch got a new push during its wave. |

Not causes:
- **Compactions:** 18 (26), about 5 h of re-orientation; flat.
- **Regress growth:** 193 → 221 entries moved wave regress median only from 199 s to 206 s, but every A/B side is 14% longer.
- **Disk:** 12.1 GiB of caches for removed worktrees (since deleted), and 44 GiB in private A/B base worktrees.

## Gate capacity

- **Memory:** a `-j 6` regress peaks at 6.2 GB, 1.1 GB per child, against the 32 GB scope.
- **CPU is the limit:** two `-j 6` A/Bs plus a merge build oversubscribe the 16 threads and slow the merge build, which is the critical path. No second slot yet.
- **Buildbox slot:** needs about 15 GB of captures and bakes, plus the vanilla install, synced there. Deferred.
- **`porttags select`:** maps core-file changes to all 221 entries, so selecting entries saves nothing for them.

## Decisions (coordinator, 2026-11-24)

- **A side cached by digest (approved):** `replay regress key` plus `out/ab-cache/<entry>/<key>.sums`. A hash hit only shortcuts a `same` verdict; any mismatch replays A and compares exactly.
  - A `<K> <K>` control already passed against cached K is reused (approved).
  - Skipping statediff on DIFF-heavy A/Bs is rejected: it's how behaviour changes get traced. Superseded
    2026-12-09: docs/net/replay/REGRESS.md § Output-digest cache (statediff on demand, `--explain`).
- **merge-pending at regress start, not wave start (approved):** gives back 4.6 h/day (7.4 h with wave 126's stall) the gate sat idle and blocked during merge builds.
- **Named-entry runs skip the gate, with leased run dirs (approved):** the livestock scripts are done; `task regress -- <names>` should follow.
- **Targeted tests before push:** touched crates and modules only; the merge wave's full test run is the gate.
- **merge-batch.sh:** a branch that moved after its wave's fetch prints "LANDED <sha>, moved since" with rc 0, and the branch is kept.
- **`tools/agent-stalls.py`:** the coordinator runs it between waves.
- **`tools/cargo-cache-orphans.py`:** a dry run lists the caches; the coordinator deletes them.
- **A/B bases from `tools/replay-at.sh`:** instead of private -base/-gate worktrees.

## Regenerate

From the worktree root, after `git checkout 1f875a443 -- research/iteration-speed-2026-11-21 research/iteration-speed-2026-11-24`
(scripts deleted 2026-12-10):
- `mine-transcripts.py --rules research/iteration-speed-2026-11-21/mine-rules.json --json out/speedup/mine-{last,prev}.json`, run once per window;
- `sinks.py`, `waves.py --until '2026-11-24 12:17'`, `latency.py`, `gatewait.py` and `longcalls.py` (sink 2) in this directory;
- `research/iteration-speed-2026-11-21/locks.py --since … --until …`.
