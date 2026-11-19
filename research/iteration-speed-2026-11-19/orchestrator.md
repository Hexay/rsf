# Orchestrator and merge loop: why the fleet waits (2026-11-11 .. 11-19)

Data since 11-11: main transcript 6c225397 and its 372 subagents, `out/merge-wave/*`, `out/.locks.log`, `git log
origin/master`; 7 active days. "Alive" = turn open or parked ≤4 h for the coordinator (longer = dormant).

**Headline.** Agents spend **27% of their alive time working** (generating or running a foreground tool) and 73% waiting.
Measured waits on the orchestrator are small: notifications reach it in seconds and its own compute is about 1 h
per day. The serial merge pipeline costs the fleet more, mostly through `tools/locked.sh`. While any merge script
is alive (the whole wave, including its ~8 min regress phase), every agent's build and gate request yields. **68% of
all agent lock-queue time (138 of 202 agent-h) fell inside a running merge wave.** On 11-19 it was 85% (21.8 of
25.8 agent-h).

## 1. Fleet state (orch-agents.py → orch-fleet-report.py)

| day | % working | % gate (fg poll + bg) | % build/test | % regress | % parked for coordinator | % other wait | hours <20% working |
|---|---|---|---|---|---|---|---|
| 11-11 | 33 | 38 | 3 | 1 | 12 | 13 | 6 of 24 |
| 11-12 | 26 | 49 | 10 | 2 | 5 | 7 | 6 of 24 |
| 11-13 | 20 | 51 | 13 | 3 | 3 | 11 | 16 of 24 |
| 11-17 | 26 | 13 | 21 | 6 | 15 | 19 | 4 of 17 |
| 11-18 | 33 | 0 | 25 | 16 | 9 | 17 | 6 of 24 |
| 11-19 (to 13:40) | 25 | 0 | 42 | 12 | 13 | 6 | 4 of 14 |
| all (698 agent-h) | 27 | 29 | 16 | 6 | 8 | 13 | 45 of 136 |

Agents were alive 4–6 at once on average, 8 at peak. The wait moved over time. On 11-11..14 it was the gate:
agents ran FULL fixgate, and the gate lock queue was 42.7 agent-h on 11-13 alone. From 11-17 it was build/test.
Agents built unlocked on 11-18. The 11-19 brief rule sent all rsf-server cargo through `locked.sh build`, and the
build-lock queue rose to 25.8 agent-h in 14 h. 230 agent-h (33%) were foreground `timeout … tail --pid` polls.
These are the same wait as a background job, but they block the agent's turn.

| lock queue, agents | 11-11 | 11-12 | 11-13 | 11-14 | 11-17 | 11-18 | 11-19 |
|---|---|---|---|---|---|---|---|
| build+gate queue, agent-h | 16.7 | 19.3 | 90.6 | 16.6 | 27.1 | 5.9 | 25.8 |
| of it inside a merge wave | 0% | 26% | 76% | 71% | 90% | 98% | 85% |

## 2. Ready → landed (orch-waves.py, orch-batch.py)

| | value |
|---|---|
| branches landed since 11-11 | 166 (18 by hand, without merge-wave) |
| branch tip commit → merged | median 31 min, p75 69, p90 131; sum 134 branch-h |
| tip → first wave / first wave → merged | median 16 / 0 min; p90 72 / 148 min |
| waves per landed branch | 1: 100, 2: 21, 3: 18, 4+: 9 |
| agents parked until a "merged/landed" message | 90 times, median 7 min, p90 55, **32.4 agent-h** |

| day | waves | pass | fail regress | fail build/test | wave-h | failed-wave h |
|---|---|---|---|---|---|---|
| 11-13 | 72 | 57 | 5 | 5 | 16.2 | 3.1 |
| 11-17 | 23 | 12 | 1 | 7 | 14.8 | 3.9 |
| 11-18 | 20 | 7 | 10 | 2 | **20.0** | **13.9** |
| 11-19 | 29 | 18 | 9 | 1 | 9.7 | 4.4 |

On 11-18 the pipeline was busy 20 of 24 h and 70% of that time went to waves that failed. The gap between waves
had a median of 2 min, so the queue rarely sat empty. Throughput was capped by wave length times redo rate, not by
the orchestrator starting waves late. Landed branches waited 47 branch-h in total inside failed regress waves.

## 3. Orchestrator overhead (orch-main.py)

| main session since 11-11 | value |
|---|---|
| own generation + foreground tool wall | **7 h in 8 days**: replies/plans 2.3, merge 1.2, briefs 1.0, watching 0.8, messages 0.6, infra 0.2 |
| notification delivery delay (agent turn end → main) | median 0 s, p90 4 s (2447). Background jobs: p90 97 s |
| messages to agents | 539 (170 nudges/status = 32%); TaskStop 25; spawns 297 (median brief 2.8 k chars) |
| compactions | 18 (every ~9 h at ~367 k tokens); re-discovery share in the next 20 min 22% vs 19% overall |
| human prompts | 40; 9 about waiting/merging ("how are they all waiting always..", "what takes merging so long…") |

Turns run for hours (10 over 30 min, 95 h) but absorb notifications mid-turn, and compactions cost little
re-discovery. The orchestrator's cost is its place in the loop (agents park for "merged": 32 h) and the policies it
set (the full-wave lock yield, FULL gates on 11-11..14, the 11-19 build-lock rule).

## 4. Coupling through shared ceilings (orch-coupling.py)

- 29 failed-regress waves since 11-11. Their failing lines: 109 were worse by 1–3 (**90 by exactly 1**),
  54 were "cause back", 154 were worse by >3, 22 were timeouts (thrash).
- **672 of 749 (failing entry × merged branch) attribution pairs are "untouched"**: failures come from cross-branch
  interaction or order shifts, not from a branch breaking entries it pinned.
- 49 ratchets tightened 895 tomls (median 9 each); 135 Regress-Accept trailer lines landed.
- 219 master→branch sync merges went into 166 landed branches (127 branches had ≥1). Each one rebuilds rsf-server
  (~148 s, 11-18 report) and normally re-gates: ≥9 agent-h of rebuilds alone.
- `porttags select` picked **ALL entries in 153 of 153** agent gates since 11-17. Fallback triggers: clocks/pins.rs
  "reaches no port fn" (34), bot/script.rs (34), navbuild/check.rs (17), rsf-physics main.rs (17). Selective
  regress does not happen in practice.

## 5. Infra incidents (memories + data)

- The scope cap reset to 6G/8G after the 11-11 restart: all agents lost ~1 h (≈4–5 agent-h).
- 11-12, one tool at 23 GB RSS: every agent stalled ~1.5 h (≈7 agent-h).
- 11-17 thrash, 17 timeouts: the wave took 7780 s against a 2899 s median, then had to be redone.
- 11-17, a TaskStop/ppid kill took the session down and stopped every agent.
- 11-18, six rustc at 4–5 GB plus an orphaned truth boot: 55-min compiles and a 3524 s wave.
- Disk filled 5 times (11-05..11-19); the 11-12 fix needed root.

Together ≈30–40 agent-h (~5% of alive time), less than the lock-yield cost in §1.

## 6. Merges: shorter or bigger? (waves since 5d765a46, 11-18 19:32; 32 waves)

(a) Fixed cost now: build 168 s, test-build 302 s, test 23 s, clippy 14+14 s, porttags 1 s, **full regress 489 s**
(median; 170–181 entries). Wave wall: median 1045 s, mean 1521 s; a clean wave takes 17 min. Branches per wave:
1 ×22, 2 ×4, 3 ×4, 4 ×1, 5 ×1.

(b) 18 of 32 waves had FAIL/ERROR lines. 7 landed because every FAIL was covered by a Regress-Accept trailer;
11 did not land (attribution + redo, 8 of them even after accepts); 2 aborted before regress; 12 were clean. Of
the 48 FAIL deltas on 11-19, 29 were +1 and 20 lines were "cause back". Failed waves on 11-17..19 by their worst
line: cause back or a large delta 11, >3 3, only +1 4, timeout 2.

(c) Single-branch waves: 6 of 21 did not land, so **p(redo) ≈ 0.29 per branch**. Model (orch-batch.py): F = 17 min
clean wave, wave-attrib bisect A = 15 min (median of 5 runs), one culprit per failure, culprit retried alone:

| batch n | P(clean) | pipeline min per landed branch | extra wait to fill the batch (~1 ready/h) |
|---|---|---|---|
| 1 | 0.71 | 29 | 0 |
| 2 | 0.51 | 26 | 30 min |
| 4 | 0.26 | 27 | 90 min |
| 8 | 0.07 | 32 | 210 min |

At p = 0.29, bigger batches cost the same pipeline time and add fill latency. Batching starts paying (≈ −40% per
branch at n = 4) only once p ≲ 0.1.

(d) Options:
- **Stacked/speculative queue** (A, A+B, A+B+C in parallel; land the longest passing prefix): latency drops to one
  wave when the prefix passes, but it needs 2–3 concurrent `-j 6` regress runs. The 22 thrash timeouts came from
  exactly that load. Not before scope headroom; at most 2 lanes.
- **Selective regress at merge** (entries covering the diff, full every N + bisect): blocked today, because select
  returns ALL 153/153. Fix the fallback first. After that, regress is 47% of F, so the saving is up to ~8 min per wave.
- **Skip merge regress when the merged tree equals the gated branch tree**: 9 of 26 landings since 5d765a46 had
  master already in the branch (tree equal). It needs a full agent gate of that tree (the fixgate stamp already
  supports this). That moves ~8 min per merge off the serial path but not off the CPU. ≈0.4 pipeline-h/day.

(e) "More valuable merges" is not about batch size. Landed branches since 11-17 carry a median of **673 .rs lines**
(75 branches, 63.6 k lines; only 5 under 50 lines). The "-pin" names hide real port work. Value per wave is
already high. Cost per branch is F + p·(A + redo), so the levers are p and the lock yield, not n.
**Recommendation: keep n ≤ 2 and cut p.** A "cause back" or +1 delta on an entry the wave's branches left untouched
gets an automatic wave-attrib run. When each branch's own binary reproduces the number, it is accepted with a
generated trailer instead of failing the wave. Raise n to 4 only once the measured p is below 0.1.

## 7. Ranked proposals (agent-h per active day; 7 active days)

| # | change | evidence | est. saving |
|---|---|---|---|
| 1 | `locked.sh`: yield to a merge only during its build/test-build phase; during merge regress, leave 1 build slot to agents (nice) | 138 agent-h queued inside waves (68%); regress = 47% of wave wall | **8–10 agent-h/day** |
| 2 | Unattended merge queue: agents append their pin to a queue file; a loop runs merge-wave serially, pushes and writes `landed/<branch>`; agents continue without a coordinator round-trip | 32.4 agent-h parked for "merged"; tip→first wave sum 38 h; merge = 17% of the main's steps | **4–5 agent-h/day**, plus 5 branch-h/day of latency |
| 3 | Cut p: automatic attribution and generated accepts for untouched-entry +1 / cause-back failures (§6e) | 90% of failing pairs untouched; p = 0.29; 13.9 failed-wave h on 11-18 | ~1.5–2 pipeline-h/day, ~6 branch-h/day |
| 4 | Fix the `porttags select` fallback (pins.rs, bot/script.rs, navbuild, rsf-physics bin) | ALL in 153/153 gates | agents' regress 6%+ of time: ~3 agent-h/day; enables selective merge regress |
| 5 | Agents stop syncing master into the branch unless a conflict forces it; the wave merges anyway | 219 syncs, ≥148 s rebuild + re-gate each | ~1–2 agent-h/day |
| 6 | Background, never foreground `tail --pid` (brief rule) | 230 agent-h of foreground polls | 0 wall; frees turns for SendMessage handling |
| — | Bigger batches / speculative lanes | flat model at p = 0.29; thrash history | not now |

Re-run (each script's docstring has usage; P = main transcript path without `.jsonl`): `orch-agents.py $P/subagents $O`
(background, ~3 min) → `orch-fleet-report.py $O`; `orch-main.py $P.jsonl $O`; `orch-waves.py . 20261111`;
`orch-locks.py .`; `orch-coupling.py .`; `orch-batch.py . 5d765a46`.
