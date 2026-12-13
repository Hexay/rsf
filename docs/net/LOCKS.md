# Shared locks (`tools/locked.sh`)

Rules for agents: docs/net/FIX-AGENT-BRIEF.md § Locks and waiting. This page is the design and its history.

```
tools/locked.sh build|gate|vanilla|detab|synth|light <command…>
```

## Re-entry and lock order
- Re-entrant: when an ancestor process already holds the lock (this script or a raw `flock`), the command runs
  directly; a nested flock on the same file would block forever.
- `heavy` (HEAVY_SLOTS, default 2; rsf_server checks/clippy take one too; a thin rustc first takes one of 2 `thin`
  slots; budget: research/speed/build-memory.md § Budget) is taken only by tools/rustc-wrap.sh, per local rsf_server
  rustc, after its build slot; no remote slots, no same-tree grant, no merge yield (LOCK_PRIO still queues first).
  Buildbox has its own one heavy lock, taken there by rustc-wrap.sh (RSF_REMOTE_HEAVY).
- rsf-server's bin target (src/main.rs, the same crate name as the library) takes no heavy slot unless RSF_LTO=thin
  (not measured alone): 0.3 GiB of anon + shmem with its link, ~1 s. In the 24 h to 2026-12-13 12:30, 471 heavy holds of 5 s or less waited 7.5 h;
  one took 13m42s to start 2 s of work (out/gate/compiles.py).
- Lock order is build → thin → heavy: a holder exports RSF_HELD_LOCKS (its names, space-separated), and a build or
  gate request under a held heavy exits 78 unless an ancestor already holds it (re-entry). Heavy-then-build
  deadlocked the box ~1.5 h (2026-11-28: `locked.sh heavy tools/prepush.sh` waited for build while the build
  holders' rustcs waited for heavy). detab comes before gate.

## Slots and lanes
- build has BUILD_SLOTS (default 4) slots, vanilla VANILLA_SLOTS (default 2; each user runs its own install clone +
  port). Waiters queue in class order (below) in two lanes: the oldest waiter that may use a local slot takes the
  next free local one, the oldest remote-capable waiter the next free remote one, so a remote-only head (prepush,
  replay-at) no longer idles the local slots behind it.
- build also has REMOTE_SLOTS (default 1, the host's cap: tools/remote-build-host.sh start) on buildbox, through
  tools/remote-build.sh, while its probe (cached in out/.rbuild.state, 30 s up / 60 s down) passes. Remote slots are
  overflow, tried after the local ones (RBUILD_PREFER=remote reverses that; RBUILD_PREFER=remote-only waits for a
  remote slot and goes local only while buildbox is down; RBUILD_REMOTE_AHEAD=N offers the remote slots only with N+
  local-lane waiters ahead, or during a merge): a remote build is slower (cold replay 505 s vs 300 s, rsf-server body
  edit ~200 s vs 45 s; the Xeon E-2136's cores are much slower than the devbox's Ryzen 9700X and an edit rebuild is
  mostly one serial rustc).
- Remote-capable: `[nice -n N] cargo build|test|check|clippy|doc …` (executables are copied back to the local
  target/build dirs), or a caller with LOCK_REMOTE_OK=1 that routes its own cargo stages when it gets RBUILD_SLOT=1
  (fixgate.sh); anything else stays local. Exit 74 from a remote slot = buildbox unusable: the waiter marks it down
  and queues again at its old place. Merge yield rules hold for local slots only: remote builds cost the devbox no
  CPU or memory, so during a merge any remote-capable waiter (not just the queue head) may take one.
- While waiting it prints who holds the lock, every LOCK_REPORT_S (default 300) seconds. Every call refreshes the
  5-min top-level census of out/ (tools/out-census.sh). build/heavy/gate first run tools/disk-guard.sh 15 (prune
  under 15 GB free; exit 73 under 10 GB, RSF_DISK_OK=1 overrides).
- Lock themselves (don't wrap): task regress, task rebank, tools/botfarm-replay.sh, tools/merge-wave.sh.

## Queue order
- Every lock: merge waves and the fast gate (LOCK_PRIO=1), then gate's small and med classes and build's prepush
  holds (LOCK_PUSH=1, tools/prepush.sh and the fn-check artifact build; of its nested calls only heavy ranks as a
  push, through LOCK_PUSH_HEAVY; logged `[push]`), then everything else; FIFO within a class. Prepush: 2026-12-10's 66 pushes waited median 510 s, mostly behind iterative agent builds.
- Idle class (LOCK_IDLE=1, inherited by nested calls; logged `[idle]`): behind everything, never aged, not counted by
  tools/build-admit.sh. tools/vecstatus-after.sh runs in it: 2026-12-13 its vector sweeps held build slots ~930 s
  each while agents queued. LOCK_IDLE_S=<s> is a deadline: a request still waiting then becomes a plain one (a nested
  heavy call counts from its own start). The nightly's clippy sets 3600.
- Small = a gate hold of 1-12 entries, med 13-100 (tools/lock-class.sh; med: 13-71-entry targeted A/Bs waited
  5769 s mean behind full ones, 2026-12-03): LOCK_ENTRIES=<n> declares it, or it is read off an ab-bytes.sh /
  `replay regress run|pin` / `task regress --` command line, so wrappers need nothing; LOCK_CLASS=small refuses a
  missing or larger count, LOCK_CLASS=full opts out.
- Aging: a full waiting over LOCK_AGE_S (default 3600) ranks with small/med by request time, so later ones can't
  pass it (60 min kept ~83% of the smalls' saving when the 2026-11-10..28 gate log was replayed; the worst full
  delay stayed +316 s). A request that leaves the queue unserved (timeout, signal) logs a `left` line.
- Build and heavy aging: a plain request waiting LOCK_PLAIN_AGE_S (default 1200) ranks with the pushes by request time. It renames
  its ticket from `2.` to `1.`: each waiter ranks the queue with its own checkout's copy, and two copies with different
  ages could each see the other at the head and both wait.
- Small lane: gate has a second slot, out/regress/.gate-small.lock, for small and med ab-bytes.sh/det-twice.sh/
  `replay regress run|pin`/`task regress --` holds and small-1 one-vanilla `botfarm --run` captures only (not waves
  or full holds, or other commands), at most 3 replays (LOCK_GATE_JMAX=3, a regress run's -j capped:
  tools/lock-class.sh lane2_cmd; logged `[lane2]`); a med uses it only while the main slot is busy. Small holds
  waited out a running full A/B: 5.7 h per 12 h for 0.2 h of work (research/speed/gate-queue.md); meds 9.3 h per
  24 h with the lane 94% idle (research/speed/iteration-2026-12-04.md).
- Remote lane: gate's out/regress/.gate-remote.lock runs a full ab-bytes.sh hold on buildbox (tools/remote-gate.sh)
  first, the main slot as fallback (RBUILD_PREFER overrides; probe cached in out/.rgate.state; refusals logged
  `rgate-down`; GATE_REMOTE=0 opts out).

## Gate priority (merge waves and the fast gate)
- A live out/regress/.merge-building.<pid> (the merge is building; tools/wave-cargo.sh drops it once built while
  memory allows) limits other build requests to the first WAVE_BUILD_SLOTS (default 1; 0 = wait) local slots.
- .merge-pending.<pid> (once built, tools/wave-cargo.sh, until the merge exits) makes gate requests wait and grants
  other build requests no local slot (WAVE_PENDING_SLOTS, default 0; remote slots stay open): the gate's regress
  gets the box. User decision 2026-12-12 (research/porting-workflow-v2.md § build admission); the audit's 100
  regress timeouts in 6 waves came while three 110-min agent builds ran (out/coord/workflow-audit.md § 7 #4).
- Trial, prepared 2026-12-13 (user-approved, one day): one agent build during the replays, builds kept from before them
  included. Switch: the main checkout's `out/.wave-pending`, `1 <epoch it expires>`, re-read every pass by every checkout
  with this locked.sh; missing, malformed, expired or over 24 h ahead means 0. `out/gate/pendingtrial.py run 24` renews it
  2 min at a time and stops for good at the first regress timeout in a gate, at anon + shmem over 44 GiB for 30 s, or
  after 24 h (`TRIAL START|STOP` in out/fastgate/events.log). Off by hand: kill that script. Why: 14.7 of the 25.3
  waiter-hours for local build slots in the 24 h to 15:30 were during replays (out/gate/buildslots.py).
- History as WAVE_BUILD_SLOTS/WAVE_PENDING_SLOTS: 0/1 before 4bcf8f67a (55 of 87 waiter-h/day behind them); 2/3
  there; 1/3 from 284e57d15 (2/3 raised memory.events `high`, weak evidence: § Memory admission) to 2026-12-12; 1/0 since. A waiter that wins a slot
  past the cap hands it back (exit 75).
- While the gate builds, everyone else together gets one heavy slot: a second one isn't granted while any other job
  holds one. binds-invokers-2's gate (2026-12-13) waited ~490 of its 1,083 s of cargo for heavy slots.
- An idle-class job (vecstatus) starts no build or heavy hold while a gate runs or one is queued with the daemon alive.
- A slot held before a wave starts building is kept; only new grants stop.

## Memory admission (`tools/mem-admit.py`)
On 2026-12-13 at 11:20 two heavy rustcs, smaller builds and a vanilla server took the user slice's anon + shmem from 26
to 52.7 GB in ~45 s; it sat at memory.high for 10 min with almost no progress and the box was reset. Likely cause, found
later: an unlocked `mono-oracle synth` growing 1.3-1.9 GB/s beside them (fixed, oracle-widen-1). Slots count jobs, not
memory, so a local heavy, vanilla, gate, synth or light slot is now granted only when
`used + reserves of running holders + this job's peak <= memory.high - 4 GiB`.
- used = the slice's anon + shmem. A holder reserves its peak minus what its process tree already has resident. Peaks:
  heavy 16 GiB, vanilla 4 per server, gate 1.9 per replay at once (`-j` or the entry count), synth 2.5, light
  1.5; source research/speed/build-memory.md § Admission.
- `light` has LIGHT_SLOTS (8) slots for tools/fn-check.sh: one hold around its compile and its vector run, ~5 s. It needs
  no build slot, doesn't yield to a merge, polls every 0.2 s, and passes a job that waits for memory unless that one has
  waited 15 min.
- Judge memory by anon + shmem and by memory.pressure (`full avg60`), never by memory.events `high`: page cache fills the
  slice to memory.high and is reclaimed there, which counts as `high` events on an idle box (3,308 at 18.7 GB of anon +
  shmem and 0.00 pressure, 2026-12-13).
- `synth` is one slot for `mono-oracle synth`. tools/oracle/limits.py takes it per run; the binary started directly runs
  itself again inside it (no per-fn limits there). The other mono-oracle commands take no slot.
- A refused waiter hands the slot back and asks again every second, at its place in the queue. `out/.locks.log` gets
  `mem wait <class> <epoch> locker=<pid> <tree> <s>: <reason>` at first and every LOCK_REPORT_S, then `mem got` or
  `mem fail`. `mem-admit.py status` shows the current state.
- Exit 79, command not run: the peak can never fit; or nothing that could free memory is left for MEM_STUCK_S (600);
  or it waited MEM_MAX_S (5400).
- No deadlock: the rest of the peak of a hold we run inside doesn't count, nor do the reserves of other holders when all
  of them queue for a lock themselves.
- A waiting gate, or anyone who waited 5 min, isn't passed by a job that would fit, unless that job runs inside a gated
  hold or has itself waited 15 min.
- Not gated: build and thin slots (the 4 GiB margin is for them), the filtered replay slot, remote slots, and cargo or
  servers started outside locked.sh.
- Checkouts with an older locked.sh don't ask. The second heavy and vanilla slots are named `b` for that reason:
  `out/.heavy2.lock` and `out/.vanilla2.lock` are links to the first slot's lock, so older copies get one heavy and
  one vanilla at most between them. Their holds count here with the whole peak. Their gate holds start unchecked.

## Virtual slots
An rsf_server rustc waiting for one of the 2 heavy slots keeps its build slot idle. Measured 2026-12-12 (24 h):
71% of all build-slot waiting (23.2 of 32.9 h) happened while one sat parked that way. A holder can't hand its flock
back (the fd belongs to its `flock -o` parent, not the rustc), so each live heavy waiter (a ticket in
`out/.locks.queue/heavy`) lends one extra build slot instead: `.build5.lock`, `.build6.lock`, at most `BUILD_VIRTUAL`
(2; 0 turns it off). This applies only when no wave caps the slots. Anything heavy-class in an extra slot
(rsf_server build, check, clippy) still goes through rustc-wrap → heavy, so peak memory stays at 2 heavy: 40.3 GiB
anon+shmem measured with 2 running, against a 52 GiB high. A third heavy (12–16.5 GiB each) doesn't fit, so
HEAVY_SLOTS stays 2. `same_tree` counts the extra slots, so a rustc re-enters its own tree's extra slot.

## Admission (`tools/build-admit.sh`)
New agent slots (`tools/worktree-add.sh --slot`) are refused while the build queue's waiters number at least the
slots (local + remote): another agent there only adds wait (255 h build-lock wait in 5 days with 45-73 worktrees on
4+1 slots, workflow-audit.md § 3). `ADMIT_FORCE=1` overrides; an existing slot switching branch is not a new agent
and is always admitted.

Bisect builds (tools/regress-bisect.sh through `REPLAY_AT_PREFER=remote-only tools/replay-at.sh`, tools/wave-attrib.sh)
wait for a buildbox slot and go local only while buildbox is down: rf-bisect/rf-bisect2 held local slots 55 h in 5
days (workflow-audit.md § 3).

## Log
out/.locks.log: a `got` line when the slot is taken (`got <name> <t0> locker=<this pid> <got> flock=<pid> pid=<cmd
pid> slot=<lock file, e.g. build5 = a virtual slot> <tree> <cmd>`: an unlogged holder, 2026-11-27's pid 1285734, stays nameable), then one line per finished hold
(`<name> <t0> <got> <end> rc=N <tree> <cmd>`): requested, acquired, released (epoch s); or, never acquired,
`left <name> <t0> <end> waited=<s> <tree> <cmd>`. A gate hold's <cmd> starts with its class: `[small|med|full <n>] `,
`[full] ` (count unknown or the whole set) or `[wave] `.
