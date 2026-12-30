# Shared locks (`tools/locked.sh`)

```
tools/locked.sh build|gate|vanilla|synth|light <command…>
```
`heavy` and `thin` are taken only by tools/rustc-wrap.sh, per rsf_server rustc.

## Re-entry and lock order
- Re-entrant: the command runs directly when an ancestor already holds the lock.
- Order is build → thin → heavy. A build or gate request under a held heavy exits 78: it would deadlock the box.
- rsf-server's bin target takes no heavy slot unless RSF_LTO=thin.
- These lock themselves, don't wrap them: `task regress`, `task rebank`, `tools/ab-bytes.sh`, `tools/baseline.sh`,
  `tools/prove.sh`.

## Slots and lanes
- build 4 (BUILD_SLOTS), heavy 2, vanilla 2, gate 1 plus a small lane, synth 1, light 8.
- build has one more slot on buildbox (REMOTE_SLOTS) for `cargo build|test|check|clippy|doc`, tried after the local ones.
  `RBUILD_PREFER=remote` reverses that, `remote-only` waits for it; RBUILD_REMOTE_AHEAD=N uses it only with N+ local
  waiters. Exit 74 = buildbox unusable: the job queues again locally.
- build, heavy and gate first run tools/disk-guard.sh: prune under 15 GB free, refuse under 10 (RSF_DISK_OK=1 overrides).

## Queue order
- The fast gate (LOCK_PRIO=1), then small and med gate holds and prepush builds, then the rest; FIFO within a class.
- Gate classes: small 1-12 entries, med 13-100, else full; read off the command line or LOCK_ENTRIES=<n>.
- Small lane: small and med `replay regress run|pin`, `task regress --`, det-twice.sh and one-vanilla `botfarm --run`
  holds, at most 3 replays at once; a med only while the main slot is busy.
- Aging: a full gate hold after 60 min, a plain build or heavy request after 20 min, rank with the class above.
- Idle (LOCK_IDLE=1): behind everything; with LOCK_IDLE_S=<s> it becomes a plain request after that long.

## Gate priority
- While the fast gate builds (`out/regress/.merge-building.<pid>`), others share one local build slot and one heavy slot.
- While it replays (`.merge-pending.<pid>`), others share one local build slot (WAVE_PENDING_SLOTS) and get no gate slot
  but the small lane. Slots already held are kept, and buildbox stays open.

## Wide replays
- prove.sh's replays and each baseline.sh chunk run `-j 11` (WIDE_J) when, as they ask for the gate slot, the 1-min load
  is under 4 (WIDE_LOAD), no fast gate is building, replaying or queued, and no gate, small-lane or heavy slot is held;
  else `-j 7` (tools/lock-lib.sh replay_jobs). AB_J / BASELINE_J override. Memory admission reserves for the -j asked.

## Memory admission
- A heavy, vanilla, gate, synth or light slot is granted only when `used + running holders' reserves + this job's peak <=
  memory.high - 4 GiB` (tools/mem-admit.py; used = the slice's anon + shmem). Peaks in GiB: heavy 16, vanilla 4 per
  server, gate 1.9 per replay at once, synth 2.5, light 1.5.
- A refused waiter keeps its place and asks again. Exit 79, not run: the job can't ever fit, nothing is left that could
  free memory for 10 min, or it waited 90 min.
- Only each queue's head waiter, while it still asks (30 s), holds others back; `mem stuck` in out/.locks.log names who blocks whom.
- Judge memory by anon + shmem and memory.pressure, never memory.events `high`: page cache trips it on an idle box.
- `tools/mem-admit.py status --out <main out>` shows who holds and who waits.

## Virtual slots
Each rsf_server rustc parked waiting for heavy lends one extra build slot (BUILD_VIRTUAL, at most 2), unless a gate caps
the slots.

## Admission
`tools/worktree-add.sh --slot` refuses a new agent slot while the build queue's waiters number at least the slots
(tools/build-admit.sh; ADMIT_FORCE=1 overrides).

## Log
out/.locks.log: `got <name> <requested> locker=<pid> <got> flock=<pid> pid=<cmd pid> slot=<lock> <tree> <cmd>` when taken;
`<name> <requested> <got> <end> rc=N <tree> <cmd>` when done; `left …` when never served. Epoch seconds.
