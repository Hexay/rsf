# Review 2026-12-09: speed and the road to exactness

Read-only review. Nothing was built or run except log readers. Numbers come from `out/.locks.log`
(2026-12-01 16:01 .. 12-09 17:21 UTC, 6,296 completed holds), `out/merge-wave/*/`, `git log origin/master`
and the handovers named inline. "Last 24 h" = 12-08 17:21 .. 12-09 17:21 UTC. Follows
research/audit-2026-12-08.md; where that audit already made a point it is only referenced.

## Verdict

1. The pipeline is saturated, not slow. Machine work for one behaviour fix is about 1.5 h; the fix takes about
   3.7 h because it queues four times (B-side build, gate, build slot for prepush, wave). Adding lines since
   12-04 lowered landings per day.
2. One step causes most of the queueing: the agent-side full 263-entry A/B and the thin-LTO B binary built for
   it. It cost about 105 agent-hours in the last 24 h. The wave repeats the same measurement 16 minutes after
   the push. The 12-02 decision already says targeted A/B is the norm; in practice 27 of 29 A/B branches ran
   a full one.
3. The exactness loop (det scenario, calldiff, stepdiff, oracle, emit) exists as five tools on four branches
   and is not yet a loop. Nothing runs it unattended, each stepdiff on an rsf-server fn costs two rsf_server
   rebuilds through the build queue, and Oracle-Proof has been used 0 times since it was approved.
4. About half of today's active lines still work the old yardstick (wall-clock entries, full A/Bs).

## 1. Why is it slow?

### Where a fix's wall-clock goes (medians, last 24 h)

| step | queue | work | source |
|---|---:|---:|---|
| iteration build (`cargo build`, 79 holds) | 10.4 min | 5.0 min | locks.log `build`, p90 wait 33 min, max 64.5 min |
| B binary for the A/B (`replay-at`, rf-bisect*, 71 builds) | 8.6 min | 10.6 min | locks.log, p90 wait 31 min |
| full A/B, local gate (30 holds) | 50.1 min | 23.0 min | locks.log `gate [full …]`, p90 wait 3.0 h |
| full A/B, remote gate (12 holds) | 34.1 min | 54.8 min | buildbox replays 2.4x slower |
| prepush (54 holds) | 14.9 min | 18.5 min | 18 of 54 failed (33%) |
| push to wave start | ~35 min | | tip commit to wave merge is 68 min median, less prepush |
| wave (18 landed since 12-08 10:48) | | 36 min | build stage 16 min, regress 17 min |
| **last commit to landed** (48 branches) | | **134 min median** | p75 221 min, p90 533 min |

A behaviour fix therefore spends about 92 min on its A/B before the last commit and 134 min after it. Of that
3.7 h, about 88 min is machine work.

### Top sinks, last 24 h

| # | sink | agent-hours | evidence |
|---|---|---:|---|
| 1 | Full A/B: gate wait + hold | 76 (50 wait, 26 hold) | 42 holds over 100 entries; 35 were `[full 263]` (42.7 h wait, 25.3 h hold) |
| 2 | B-side `replay-at` builds | 29 (14 wait, 15 hold) | 71 builds; they take 29% of all build-slot hold time (14.7 of 51 h) |
| 3 | prepush | 35 (16 wait, 19 hold) | 18 failed runs cost 12.5 h; the median failed run fails about 15 min into its hold |
| 4 | iteration builds, checks, tests | 51 (37 wait, 14 hold) | `cargo build` wait median 624 s; one rsf_server rustc peaks at 12-16 GB, so 2 heavy slots |
| 5 | wave latency and gaps | not agent-blocking | wave failed at 12-09 03:13, next wave 10:33: four branches waited 471-555 min |

Total lock wait in the 24 h, heavy/thin excluded: 142 h across 45 worktrees, about six agents waiting at any
moment. The 2026-12-04 measurement found the same shape with half the lines (research/speed/iteration-2026-12-04.md:3,
86% blocked, 35 full holds for 46 merged branches).

### Saturation

- The main gate slot held 16.8 h of the 24 (full A/Bs 13.2 h, waves 3.4 h). The box was quiet 02:00-10:30, so
  in working hours it is near 100% busy with 23-minute jobs. That is why the median wait is 50 min.
- Landings per day: 12-02..12-05 = 51, 68, 37, 26 with 12 fix agents (iteration-2026-12-04.md:3). 12-08 = 28,
  12-09 = 20 by 17:00, with 23 worktrees committing today. More lines did not raise throughput. The work mix
  changed too, so treat this as strong evidence, not proof.
- Seven days: 317 prepush runs, 83 failed (26%), 31 h lost in failed runs.

## 2. What can we skip?

| step | verdict | saves per day | risk |
|---|---|---|---|
| Agent full A/B when `ab-needed` says ALL | **Skip.** Run the targeted A/B (expected movers + 10 tripwire, small lane) and let the wave measure the rest | ~70 agent-h gate, ~29 h builds | An unintended byte move is seen at the wave, not before the push. The ceilings ratchet still fails a worse entry. See below |
| `replay-at HEAD` thin-LTO B binary | Skip with the above; a 12-entry A/B may use the agent's own binary (brief:55) | counted above; frees 29% of build-slot time | none beyond the above |
| A-vs-A control per A/B | Skip unless a mover is unexplained. Main already says so (research/emit-handover.md:61); brief:56-57 still demands it | part of the 26 h hold | none: the wave's `--fresh` rerun already separates nondeterminism (MERGING.md:63-64) |
| A/B for tooling-only pushes | Already skipped (`AB-Skip`, 18 of 48 branches). Keep | | wave byte ratchet bounces a wrong skip |
| A/B for oracle-proven fn fixes | Rule exists (`Oracle-Proof`) and is unused: 0 trailers on master. Widen it (section 3) | grows with use | proof covers the fn, not its wiring; wave still measures |
| prepush build + tests | **Keep, reorder.** It fails 26-33% of the time; moving that to the wave would hold 3-5 branches per failure (7 `test` and 4 `porttags` wave holds since 12-01 with "no single branch named") | ~8 h of the 12.5 h lost in late failures | none |
| prepush clippy | Keep, but run it first, not last (section 4, T3) | part of the above | none |
| Wave's full regress | Keep. 263 entries are 5,562 entry-seconds, 17 min at -j 7. It is the only place bytes are compared for every landing | | |
| Wave `clippy-features` | Keep (76 s) | | |

Why the full A/B is redundant with the wave: the wave hashes every entry's outputs against the previous master
and knows each branch's `porttags select` picks (MERGING.md:43-68). Since 12-02, 110 full-A/B trailers landed;
34 (31%) reported 0 changed entries and 16 more moved 1-5. In nine days the wave held a branch for an
undeclared mover 10 times in 5 waves, and that was with every agent pre-declaring. The declaration is what
costs 70 agent-hours a day; the detection is free.

Proposed rule, consistent with the 12-02 gating decision: an agent declares the entries it expects to move
after a targeted A/B on them. A wave mover outside the declaration, inside the branch's select set, with
ceilings intact, lands and is reported to the branch as `WAVE MOVED <branch>: <entries>` for the agent to
explain or fix forward within one wave. A mover that breaks a ceiling holds the branch as today. Cost of being
wrong: one wave carries an unexplained byte change in a tripwire entry that already differs from vanilla.

### Do the 263 wall-clock entries still earn their cost?

In the wave, yes: 17 minutes per wave buys the only whole-server smoke test and 3,145 coverage hits. As an
agent-side gate, no. 196 of them have no frame record and cannot become exact (audit F2); 122 hunt entries have
never reached differ 0. Recommended:
- Wave keeps all 263 until det entries cover the same fns, then drops entries by greedy set cover on per-entry
  coverage (not measured here: the wave keeps only the merged `coverage.json`).
- No line owns one, no new wall-clock pins, no `Regress-Accept` negotiation for cascades (audit, already decided).
- The four entries over 100 s (`ai14-wolfpack` 127 s, `ai15-herdkick` 110 s, `ai15-roam-mt` 106 s,
  `ai15-wolfpack` 103 s) set the regress tail; move them to a nightly tier if the wave must get shorter.

## 3. Fastest road to exactness

### The loop today, and what each hop costs

| hop | tool | state | cost now |
|---|---|---|---|
| scenario runs on vanilla | `det-record` | 33 scenarios recorded, 118-262 s wall each (out/det/scen/corpus.out); bit-identical across runs (out/det/handover.md:15-19) | one-off, reusable until the tap changes |
| ours runs in lockstep | `+rsf.lockstep`, 2 det regress entries on fix-det | 0 of 33 exact; differ 0 but state diffs 2,361 and 2,406 on the two pinned (rf-det data/regress/det-*.toml) | seconds per scenario |
| first divergent call | calldiff, writes `calldiff.first.json` | on fix-calldiff3, hand-off to stepdiff committed 12-09 14:42 | ~1 s after capture, but needs `pre` on vanilla's record or a second vanilla run |
| first divergent statement | stepdiff | on fix-stepdiff, not on master | for an rsf-server fn: `RSF_TRACE_LOCALS` is read at macro expansion, so the crate rebuilds (tools/stepdiff.sh:55, crates/rsf-port/src/trace.rs:25-37), then rebuilds again when the variable is unset. Two heavy-slot rustcs and two build queues, 20-60 min today |
| proof | mono-oracle `vectors`/`vfuzz` | reaches rsf-io and rsf-deploy; "rsf-server port pulls in the whole server" (monooracle3-handover.md:26) | seconds where it reaches |
| landing | `Oracle-Proof` trailer | 0 uses. rsf-unity fixes cannot use it: `porttags select --strict` answers ALL for any `mathf.rs` change (monooracle3-handover.md:13-14). The lerp and inverse_lerp bugs found 12-08 are still unlanded, queued behind a combined full A/B | 2-4 h, the old path |

### What is missing

1. **A driver.** No script runs scenario, firstdiv, calldiff, stepdiff and files the result. Each hop is a
   command an agent types and waits on.
2. **A build-free stepdiff.** The tracer is already runtime-armed ("one thread-local read per statement
   otherwise", trace.rs:2). Build the rsf-server vectors test once per master with `RSF_TRACE_LOCALS='*'` in its
   own target dir, archive it like `out/bin/<sha>/replay`, and stepdiff on master code needs no build. Compile
   time and binary size of a `*` build are unmeasured; if too big, trace by type shard.
3. **Unmasked breadth.** A det scenario shows one first divergence; 33 scenarios currently show the same boot
   cause. Determinism makes probe sharding free: run the same scenario K times with a different shard of fns
   armed as vector probes (`pre` + args + post) and the union is one consistent recording. Every recorded call
   is then an independent test of our port on vanilla's inputs, cascade or not. That turns 33 first divergences
   into a per-fn fail list large enough to feed every line. Size bound: 810 call probes without `pre` hit the
   1 GB cap at 1,697 frames (handover.md:19), so shard by the fns pass 1 saw called.
4. **Oracle-Proof scope.** Count rsf-unity `pub fn`s as port fns in `select --strict` (tag them), so a math fix
   with a vfuzz proof lands without a full A/B. This is the code the oracle proves best.
5. **A monotone gate for det.** Exact prefix (first divergent frame / frames) per scenario cannot get worse
   under a correct upstream fix, unlike differ/state diffs (audit F4: 313 "cause back" accepts). Gate det entries
   on "no scenario's exact prefix shrinks", not on ceilings.
6. **Det-mode gaps, a finite list** (out/det/handover.md:30-40): DateTimeOffset.UtcNow not rewritten (3b); no
   .NET `System.Random` port, so respawnId and Guid differ (6); spoil queue, TreeManager and nav tiles budgeted
   where det is unlimited (4, 10); Unity navmesh still async on vanilla (11); `Time.frameCount` not normalised
   (13). Each one caps the exact prefix of every scenario that touches it. Assign them now, in that order of
   reach.
7. **PhysX mode.** Det scenarios with bodies need the physx feature, which is off by default (audit F4). Decide
   the default flip before pinning vehicle and thrown det entries, or they will be pinned twice.

### Can more be machine-translated and oracle-proven?

Yes for bodies, and the limit is binding, not translation: 540 fns generated, 519 without `todo!`, 23 wired
(rf-emit `src/emit/live/`, was 2 on 12-08); 0 emitted fails on 1,952 rsf-io vectors; 1,647 vectors are
"hand-only" because the emitted body has no binding to run on (emit-handover.md:64-66). Three uses, best first:

- **Emit as reviewer of existing hand ports.** Emit every already-ported fn of a bound type and fuzz emitted vs
  hand on generated ECS states. It needs no vanilla, no Mono and no engine stub, and it catches the bug class
  calldiff found on day one (three hand-port omissions, calldiff-handover.md:7-17). The harness exists
  (`--test emit_vectors`).
- **Emit for every body carrying `TODO(exact)`** (556 and rising, `porttags progress`) once its type is bound.
- **Emit for the unported callees** (1,500+), as approved 12-08.

Pick bindings by weight: rank C# types by (unported + `TODO(exact)` + hand-only-vector fns) x call count, bind
from the top. Item/ItemContainer is the known first (emit-handover.md:69-72); "75 fns need only infra/entity
members" is the cheap second (emit-handover.md:56).

### Can divergence finding be automated end to end?

Yes. Design (`tools/det-loop`, one owner, runs after every landed wave, off the gate lock):

1. Vanilla recordings are cached per (tap sha, scenario, probe shard). Never re-recorded for a port change.
2. For the new master: run all scenarios in lockstep, `firstdiv` per stream (draws, invokes, spawns, wire,
   per-frame state hash). Write `out/det/board/<sha>.tsv`: scenario, frames, exact prefix, first stream.
3. Per scenario: calldiff, then `calldiff.first.json`. No `pre`: queue one vanilla re-run of that scenario with
   that fn armed as a vector probe (2-4 min, vanilla lock, 0.5 h waited on it all day), then stepdiff with the
   archived traced binary.
4. File one row per (fn, kind, C# line) into `out/det/queue.tsv`, deduped across scenarios, ranked by
   scenarios blocked then earliest frame. Rows carry the stepdiff command and report.
5. Lines take rows, not entries. A fix lands with stepdiff 0 on the row's vector plus vfuzz as `Oracle-Proof`;
   the loop's next pass confirms the prefix grew and files the next row.

Limits: one row per scenario per pass until item 3 above (sharded vector probes) widens it; fns without a
vector binding cannot be replayed, and only 726 called methods pass vectors today (`porttags progress`, 8.8%).
Whether the rsf-server vector harness can load an arbitrary fn's `pre` without per-type work was not verified
here; if it cannot, the per-type binding in the emit work is the shared prerequisite for emit, vectors,
stepdiff and vfuzz, and should be one table, not four.

## 4. Tooling to build next, by speedup per effort

| # | tool | effort | gain | risk |
|---|---|---|---|---|
| T1 | `ab-needed`: on ALL, print the targeted set and the `WAVE MOVED` rule instead of demanding a full A/B; wave reports movers per branch | 1 day | ~100 agent-h/day of wait and hold; gate main slot from ~70% to ~15% busy; build slots -29% | section 2 |
| T2 | Wave daemon: start a wave whenever a ready branch exists and none runs; on an unattributable test/porttags failure, bisect the pin set by halves | 1-2 days | removes the 7 h overnight gap and the 30-35 min wait for a wave; lets waves run back to back once T1 empties the gate | a bad pin costs two half-waves, not one hold of five |
| T3 | prepush order: trailers, lint, pins, `cargo clippy` (check-only, 84 s in the wave), then build and tests; append `<stage> <rc> <s>` to `out/.prepush.log` | 0.5 day | most of 12.5 h/day lost to late failures (clippy failed fix-monooracle3 at minute 41 on a `Range::contains` lint); stage log makes the next review exact | none |
| T4 | Archived `*`-traced vectors binary per master; stepdiff uses it | 1-2 days | stepdiff from 20-60 min to seconds; saves two rsf_server rustcs per use | build size unmeasured |
| T5 | `det-loop` driver and board (section 3) | 3-4 days after stepdiff lands | diagnosis becomes unattended; gives main the three north-star numbers per master | first passes will all name boot causes |
| T6 | Oracle-Proof for rsf-unity; `mono-oracle` reach into rsf-server through the vector mode | 1 day + 1 week | unparks lerp/inverse_lerp; proofs for the crate that holds most ports | stubs can lie; keep 0-mismatch on recorded rows as the bar |
| T7 | Sharded vector-probe det recordings | 2-3 days | per-fn fail list instead of one divergence per scenario | vanilla hours: bound by called fns |
| T8 | Emit-vs-hand differential fuzz on bound types | 2-3 days | finds omissions with no vanilla run | false alarms from binding gaps (1 today: ticksSinceStopped) |
| T9 | Shrink the rsf_server compile unit | weeks | the 12-16 GB rustc is why there are 2 heavy slots and 10 min build queues | decided against 12-05 unless measured as the bottleneck; after T1-T4 re-measure before reopening |

## 5. Flow and organisation

- **Lines: 10-12, not 23.** The gate and build slots are the capacity. Until T1 and T2 land, every line above
  about 12 adds waiting, not landings (section 1). After they land, re-measure and add lines back.
- **Assign by loop stage, not by game area:** det-mode gaps 2, boot/start order 2, det-loop + calldiff +
  stepdiff tooling 2, oracle reach 1-2, emit bindings 2, physx oracles 1-2, speed (T1-T3) 1. Pause lines whose
  proof is a wall-clock full A/B. Today rf-metabpin (listed as paused in the audit plan) waited 8.6 h on locks
  and ran 2 full A/Bs; rf-prewinents ran 4, rf-queue9 3, rf-car-sim 3.
- **Two tasks per agent.** Each line holds one build-bound task and one read-only task (packet reading, emit
  binding design, a queue row's C# study). The brief already says "chain, don't babysit" (WORKFLOWS.md:102); a
  second assigned task makes it possible.
- **Wave cadence:** continuous once T1 lands. The 45-minute spacing rule exists only because waves starve agent
  A/Bs on the gate (memory merge-wave.md:23-25).
- **Branch size:** median 3.5 commits per landing is fine. Split by proof class, not size: a tooling or
  oracle-proven change should never ride in a branch that needs an A/B. fix-monooracle3 bundles 12 float-cast
  commits, clamp fixes and lerp behind one full A/B, so everything waits for the slowest part.
- **Ownership:** main owns the queue order and the board; one line owns `det-loop`; nobody owns a regress
  entry.

## 6. Cleanup

- **Brief is stale against the 12-08 decisions.** § Loop (FIX-AGENT-BRIEF.md:13-17) still starts from a botfarm
  triage row; calldiff, stepdiff and det scenarios are absent; the A-vs-A control (56-57) contradicts main's
  practice. Rewrite § Loop around the det queue when stepdiff lands. That one edit is worth more than any other
  cleanup here: every agent reads it first.
- **WORKFLOWS.md § 2** presents the targeted A/B as the common case; 27 of 29 are full. Fix the tool (T1), then
  the table is true.
- **CLAUDE.md:** the `task replay` / out/corpus gate line names something absent on this box. Drop or move it.
- **Branches:** 665 heads on origin; about 25 are live. Delete merged `fix-*` heads after each wave.
- **Worktrees:** 62, of which 20 have no commit in 24 h and 11 none in 4 days (rf-noclip2 171 h, rf-queue
  143 h, rf-snapqueue 140 h, three rf-gen2fsm*, rf-clocks, rf-livestock*, rf-occlend, rf-chickdeath). Disk is at
  74% (651 of 893 GB); `out/` is 1.5 TB apparent. Remove them with the existing tooling.
- **out/:** 152 `out/prepush-rf-*` dirs, most for removed worktrees; 792 wave dirs.
- **Harness inference code:** the audit counted 24,257 lines in tools/replay/src and 283 rsf-server files that
  mention pins. Do not delete yet; stop extending, and delete per entry as det twins retire entries.
- **Docs:** 121 files under docs/, 94 under research/, 30,131 lines. Forty-odd `*-handover.md` files sit in
  research/; archive those whose worktree is gone.
- **Rules that cost more than they save:** one full A/B per push with control (section 2); "B full:
  `replay-at HEAD`" (brief:55); prepush clippy last (T3). Rules worth their cost: locked.sh classes, no new ECS
  components, wait-on-files, prepush itself.

## Ranked recommendations

| # | change | expected gain | risk |
|---|---|---|---|
| 1 | T1: targeted A/B + wave-measured movers; no agent full A/B, no B thin build, no routine control | ~100 agent-h/day; median fix about 1.5 h shorter | unexplained mover visible one wave late; ceilings still gate |
| 2 | Cut to 10-12 lines assigned by loop stage; pause wall-clock lines | less queueing at once; effort on the yardstick | slower on entry-specific bugs nobody should be chasing |
| 3 | T3 + T2: prepush clippy-first with stage log; wave daemon with pin bisect | ~8 h/day of late failures; no overnight gap; ~30 min less per landing | low |
| 4 | Land stepdiff and calldiff3, then T4 and the brief rewrite | fn-level diagnosis in seconds instead of two queued rebuilds | `*` build size |
| 5 | T5 det-loop and board; gate det on exact prefix | unattended divergence queue; a monotone number | boot causes dominate until fixed |
| 6 | Assign the det-mode gap list and boot order to 4 lines now | unblocks all 33 scenarios; nothing else can raise the prefix | none |
| 7 | T6 Oracle-Proof for rsf-unity; split fix-monooracle3 by proof class | lerp/inverse_lerp land today; proofs become habit | stub fidelity |
| 8 | T7 sharded vector probes, T8 emit-vs-hand fuzz, bindings by weight | breadth: many independent fn bugs per day, no cascade masking | vanilla hours; binding false alarms |
| 9 | Cleanup: branches, worktrees, prepush dirs, stale brief lines | disk and reading time | none |

## Not verified

- Stage-level prepush failure causes: not logged anywhere; inferred from hold lengths and four surviving logs.
- Per-step medians are summed as if independent; the end-to-end 134 min is measured directly from git.
- `tip > wave` in the landing table mixes prepush with waiting for a wave.
- Saturation claim compares days with different work mixes.
- Compile cost of a `RSF_TRACE_LOCALS='*'` build, lockstep run time for all 33 scenarios on ours, and whether
  the rsf-server vector harness needs per-type work: not measured.
- "0 of 33 exact, boot order first" is taken from the task brief; only two det entries are pinned to check it
  against.
- Scripts used: locks.py, waves.py, land.py in
  /tmp/claude-1001/-srv-agents-work-rustframework/f5085eb3-f776-4647-9293-0c2e1d3422ea/scratchpad/review/.
