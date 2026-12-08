# Gate throughput (21 h to 2026-12-02 13:30Z, devbox2)

Question: agents wait hours for A/Bs while the box looks half idle. Is the gate CPU-bound or latency-bound?
Sources: out/.locks.log (gate asked/got/done), every A/B's `{a,b}.regress.txt` (per-entry `[s]`), a 5 s box
sampler (out/speedgate/box.tsv), a -j sandwich (out/speedgate/jscale/), strace of regress children.

## Where gate time goes

| class | n | wait h | hold h | hold p50 s |
|---|---:|---:|---:|---:|
| ab-bytes (full and small) | 56 | 43.8 | 15.7 | 1244 |
| wave regress (`--update`) | 19 | 2.9 | 3.0 | 530 |
| other `regress run` | 5 | 3.1 | 0.8 | 542 |
| det-twice | 3 | 3.2 | 0.0 | 54 |

- The main slot was busy 19.6 h. It sat idle with a waiter queued for 0.26 h: there is no dead time to cut.
- `rc=1` on 47 of 56 ab-bytes holds is the DIFF verdict (`exit 1 if any output differs`), not a wasted hold.
- 42 full A/Bs (all entries) for about 22 landed branches. gen2fsm, clocks and snapqueue ran 7 each. Only 7 of
  the 42 repeated an already A/B'd HEAD (reflog at hold time). The rest came after a fresh (WIP) commit.

## CPU-bound, not latency-bound

- devbox2 is a Ryzen 7 5800X: 8 cores, SMT, 16 threads. A load of 8–10 means the physical cores are full.
- Box busy (16 threads) with one gate at -j 7: 52% with no rsf_server rustc, 80% with one, 89% with two.
- Entry-seconds / wall per A/B side is 6.9 at -j 7 and 4.0 at -j 4. Each entry is one single-threaded child, so the
  scheduler keeps every slot busy; there is no latency gap inside a hold.
- Same A binary (a46e449), close in time: -j 4 0.30 entries/s, -j 7 0.41–0.45 entries/s (1.4–1.5× for 1.75× the slots).
- Box sampler, 40 min at 5 s, busy % of 16 threads: idle 19%; gate at -j 7 with no rustc 53%, with 1–2 rsf_server
  rustcs 70–72%; 1–4 replays with 2 rustcs 71%.
- The -j sandwich (12 entries at -j 4/8/12/16 under one small hold) is still queued: out/speedgate/jscale/summary.txt.

## lto=off and the gate

fix-ltooff's own full A/B (out/ltooff/ab-full, same -j, back to back): B (rsf_server `-C lto=off`) ran its entries
p50 1.31× A's (p10 1.04, p90 1.62); side wall 565 s vs 431 s. Applied to wave/archive binaries, every A side, B side
and wave regress costs that much more on a gate that is already ~94% busy. Main routed the fix to fix-ltooff:
thin-local LTO for waves, replay-at, archives and full-A/B B binaries; lto=off for iteration builds only.

## A-side cache (out/ab-cache)

- Hits: 0 in about 34 full A/Bs. Until 09:08 the archives were rf-bisect rebuilds that never matched a wave's seed (fix-steamlib).
- Of 22 A/Bs against a master archive, 11 had a truth install between the base's wave and the A/B. The key hashes
  every bake file's path, size and mtime, so any install invalidates every seed.
- Content-hashing bakes would rescue none of those 11: 13 of 14 installs in the window added new files (merge-batch
  installs new files only); the 14th (monumenttags) changed content. Only a per-binary read set would help, and nothing
  records one.
- data/: 3 of 42 full A/Bs ran on branches whose only non-regress data/ change was in a path no replay opens
  (data/repro). Their A sides couldn't hit, and porttags select said ALL. Fixed: `data/replay-unread.txt`.

- Eviction: ab-bytes keeps the newest 12 sums per entry. With waves, A sides and B sides all storing, 12 cover
  only ~2.2 h (mortar-r12 at 15:17), so the seed for any base older than that is already gone.
- Small lane: dead from its landing until fix-gatelane (lane2 queue: tools/locked.sh header).

## Unread data

strace (`-f`, openat/stat/clone/execve) of 8 regress children opened only data/probes.toml,
data/replay-allow.toml, data/statediff-allow.toml, data/schema/26139947/schema.json and
data/ai/prefabs-26139947.jsonl. No source file in the replay's crate closure names a listed path in code. The
guard is porttags `tests::replay_unread_data_unnamed`; scripts are in out/speedgate/.

Full regress (all 248 children, d72db1e1b, `strace -f` openat/stat family): the children open only those five
plus data/ai/livestock-26139947.jsonl; the parent adds data/regress/ and data/replay-sendcount-known.toml, and
its cache-key thread hashes the rest of data/ (not an output input). Everything else under data/ went on the
list. Files that name a listed path but only other subcommands reach are `select::UNREAD_NAMERS`.

## Judge modules

porttags `judged.rs` makes tools/replay judge code and data/replay-sendcount-known.toml select nothing. Judge code
here means the regress parent's cache, kicks, lease, outcome, prune, rmguard, sendcount and slot files, statediff/
except mod.rs, randdiff/ and report.rs. statediff/mod.rs is left out because its consts name hashed outputs
(`IDMAP`, `OURS_END`, `VANILLA_END`).

The argument has three parts. Each regress entry replays in a child process the parent spawns. The ratchet hashes
only the run dir's `.jsonl`, `.sav` and `.json` files, except report.json and coverage.json (tools/wave-hashes.sh
`sums`). Judge code writes none of those files and runs only in the parent, in a child after its last hashed write,
or in another subcommand.

Evidence (tools/judge-trace.sh, binary at 53b65283b):

- **Full regress, no stacks** (`STACKS=0`, 247 children):
  - the parent wrote no hashed file;
  - every child wrote its own set: 209 children wrote det-spawns, idmap, ours.end.sav, ours.jsonl, pins, probe.fns,
    probe.jsonl and randlog; 19 also wrote aitrace; 18 had no end save; one had no probe files;
  - only the parent opened the sendcount-known toml.
- **10 entries with stacks** (one per family: gather, combat, clocks, inv, mutate, mortar, vehicles, deaths, siege,
  world), plus ai12-hunt for aitrace:
  - 699 frames, all resolved by addr2line -i to source files;
  - no write to a hashed file had a judge frame;
  - in no child did judge code make a syscall before its last hashed write;
  - the parent's sendcount.rs is the only opener of the toml.
- **Stack-trace cost:** stacks make a replay about 4× slower alone and 14× at -j 7, because one strace serves every
  child. A full run with stacks would hold the gate for about 2 h, so stacks are only taken on a sample.

**Guards** (judged_tests.rs):

- each judge file's write, rename and delete calls are counted against `WRITES`, which says what each one touches;
- every reference from the rest of the replay into judge code is listed in `REFS` with when it runs;
- no non-judge file names the judged data.

**Limits:**

- The ordering check only sees judge code that makes syscalls. Pure computation inlined before the last hashed write
  is ruled out only by `REFS`, which lists call sites, not their order in multi.rs.
- prune, rmguard, lease and cache can't move bytes, but a bug in one could hide an entry from the ratchet. A cached
  verdict or a deleted run dir leaves no sums, and wave-hashes skips missing entries. The cache key's
  binary/data/env test (regress/cache.rs) covers the cache.

### Driver files (regress/run.rs, regress/mod.rs)

Only one thing in them reached the child: the command `replay_in` spawned. That code moved verbatim to
regress/spawn.rs, which is not a judge: image, argv, env, stdio, run-dir path. ENTRIES/STORE went to entry.rs,
DEFAULT_JOBS to slot.rs, the flag parser to flags.rs. run.rs and mod.rs are judges now; multi.rs is not (every
change since 11-20 was in `multi::run`, the child's sim loop).

- **Evidence:** the full A/B of the split (A = 2d0b0c8dc, B = 316e740e7) was 0 DIFF of 247, every entry
  `cached`. The full write-trace above already covers run.rs: it runs in the parent, which wrote no hashed file.
- **Guard** (judged_tests.rs `driver_hands_child_only_its_entry`):
  - no regress judge builds a command or changes inherited state (cwd, env, umask);
  - run.rs hands the child `one`'s entry exactly as loaded, under its own name, with no tag or server args, and
    rebinds none of them; `--update` saves only `expect`;
  - spawn.rs, entry.rs, rundir.rs, child.rs and flags.rs name no judge item except a file-name const;
  - mod.rs defines only `main` and `keep_flag` beside its mods and the flags re-export.
- **Self-check:** a change to porttags `judged*.rs` selects ALL, so a branch can't widen the rule and use it at once.
- **Payoff since 11-20:** 4 of the 8 branches that touched these files would have selected nothing
  (fix-out-guard, fix-speed-replayslot, fix-speedup, fix-benchinfra). fix-physorder-harness and fix-gen2fsm
  changed the child's command, so they stay ALL.

## Wave timing

Medians over the 10 waves on 2026-12-03 that ran a full build (out/merge-wave/*/build.txt, out/.locks.log). A
wave's 28–37 min break down as:

- build: 565 s;
- tests and clippy: ~220 s;
- gate wait: 488 s, range 0–1213 over all 13 waves;
- regress hold: 540 s;
- bytes, ab-seed and push: ~90 s.

Every wait was the tail of one agent hold, and in 6 waves that hold had started during the build or the tests.
Agents lose only the regress hold, about 9 min of gate per wave. During the build and the wait, the gate serves
their A/Bs.

Each rule below was replayed against the day's holds:

- **Pending from build start, refusing holds that would outlast it.** Saves 3453 s of wave time but idles the main
  slot about 2400 s. Rejected.
- **Pending once built (tools/wave-cargo.sh).** Tests and clippy run while the hold in progress drains, and no new
  hold starts. Saves 1926 s over 13 waves (about 148 s each), and the gate idles only 645 s. Regress still waits for
  tests and clippy, so they never overlap. A test or clippy failure drops the pending mark at once.

## Buildbox lane: not pursued

Buildbox is a Xeon E-2136 (6 cores / 12 threads, slower per core) shared with other users. It was at load 24
from their jobs while one of ours ran. Cross-CPU byte equality (libm, ifunc paths) is unproven, it needs 14 GB of
regress inputs plus a resync on every truth install, and its free CPU can't be planned on.

## Rejected or not worth changing

- Second full gate slot or higher fixed -j: see the sandwich. It takes CPU from rsf_server builds, which also queue.
- Longest-first entry order: the longest entry is ≤ 34 s of a ≥ 430 s side (< 3%).
- Content-hashed bake keys: above.
