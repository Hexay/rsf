# Throughput audit, 2026-12-11

Question: what most slows the port on its way to exact, and what to change. Read-only: git, `out/.locks.log`,
`out/wave-daemon/events.log`, `out/ship/*/`, `out/merge-wave/*/`, run reports. Nothing built or run. Windows:
"24 h" = 12-10 15:29 .. 12-11 15:29 UTC; "daemon era" = 12-09 21:42 on. Follows audit-2026-12-08.md and
review-2026-12-09-speed-exactness.md; points they made are only referenced.

## Verdict

The move to det was right. The det method as practised is serial, and the pipeline around it is sized for
parallel work. 37 of the 41 det scenarios share one boot and sit at prefix 0; the other 4 sit at 4. The metric
(exact prefix) reports only the first divergence, so six lines and the coordinator are all working, proving and
re-pinning the same one or two upstream causes at a time, and each proof replays 81,000 frames that cannot
change the verdict. Faster gates will not fix that. Three changes will: judge boot once instead of 37 times,
turn one run into a full list of divergences (not the first), and give the gating system (spawn fill)
function-level vectors, which it has none of.

## 1. Where the time goes

### Per branch (daemon era; `events.log` joined to `git log origin/master --merges`, 97 landed branches)

| span | median | p75 | p90 |
|---|---:|---:|---:|
| first commit to LANDED | 212 min | 417 | 738 |
| first commit to last commit (the work) | 37 min | | |
| last commit to LANDED (the shipping) | 129 min | | 291 |
| first QUEUED to LANDED | 83 min | | 266 |

- Last 24 h (64 branches): work 7 min median, shipping 153 min, QUEUED to LANDED 112 min. The median branch is
  2 commits. Shipping is 4 to 20 times the work.
- `tools/ship.sh` (86 runs, file mtimes in `out/ship/<branch>/`): merge to push 20 min median without an A/B
  (61 runs), 57 min with `--det` (25 runs).
- 17 of 97 branches were queued more than once; 13 got NEEDS-MAIN or HELD. 10 queued branches never landed.

### Locks, last 24 h (`out/.locks.log`, completed holds)

| class | n | wait med / p90 | hold med / p90 | wait h | hold h | rc≠0 |
|---|---:|---:|---:|---:|---:|---:|
| build, iteration | 331 | 1.4 / 18.7 min | 6.1 / 13.1 min | 32.5 | 36.4 | 8 |
| build, prepush/fixgate | 133 | 1.1 / 13.9 | 13.4 / 24.9 | 9.4 | 34.4 | 12 |
| gate, wave regress | 57 | 0 / 3.7 | 14.0 / 23.6 | 0.9 | 10.1 | 20 |
| det A/B serialiser (`detab`) | 21 | 6.4 / 40.4 | 17.7 / 38.5 | 6.3 | 7.6 | 4 |
| gate, A/B med (35-38 det entries) | 42 | 5.6 / 28.4 | 12.0 / 23.3 | 9.0 | 10.1 | 0 |
| gate, store install | 6 | 9.1 / 37.2 | 0 | 1.4 | 0 | 0 |

- Builds are now the largest machine sink: 70.8 h held and 42 h waited in 24 h, against 24.6 h of gate hold.
  The 12-09 review's sink (full 263-entry A/B) is gone; the det A/B replaced part of it.
- The main gate lane was held 21.5 of 24 h: waves 10.1 h, det A/Bs about 10 h. This afternoon a det A/B waited
  28-68 min and held 16-40 min (`detab` rows 12:46-14:08), which is the "40-65 min" seen.
- Coordinator store installs hold the gate for seconds but waited 9 min median, 37 min p90, behind A/Bs.

### Waves (`events.log`, `out/merge-wave/20261211-142041/`)

- 24 h: 17 wave starts, 65 branches landed, 70 min median between landings, 226 min max. The daemon was paused
  11.4 of the 24 h for solo install and re-baseline waves run by hand.
- One wave: cargo gate 464 s, regress 1,032 s for 306 entries at -j 7. Entry-seconds: wall-clock entries 4,555
  (64%), big-map det 2,514 (35%), quiet det 74 (1%).
- Daemon era, 40 waves: 3 failed with "no single branch named", holding 2 + 6 + 7 = 15 branch landings. Each
  failure was one wall-clock entry over its ceiling that no branch's binary failed alone: events28-keycard
  state≠ 32 > 24, clans-roles-s18 differ 50 > 48 (`attribution.md` of 20261210-185136 and 20261211-013134).
  Those branches took 300-400 min from QUEUED to LANDED against the 83 min median.
- 5 full det re-pin commits and 6 store installs in 48 h (`git log --grep re-pin`, locks `regress-install`).

### Det A/Bs carry about one bit (`out/ship/*/ab.txt` trailers, 24 A/Bs with a result)

| outcome | count |
|---|---:|
| 0 entries changed | 8 |
| every big-map entry changed (35/35, 38/38, 35/45, 37/38) | 14 |
| partial (18/38, 25/38) | 2 |

All big-map scenarios share one boot (DET.md § Gotchas) and part at frame 0, so a change either moves the boot
or moves nothing. Each of those A/Bs replayed 35-38 entries for 2 to 26 minutes to learn that.

### Hunts

- Spawn-fill hunt today: 22 rebuild-and-boot runs between 10:06 and 15:31 (`fill` .. `fill23` in the
  coordinator's scratchpad, logs up to 2.9 MB of hand-added `DBGHIT` / `spawn_try` prints), for 2 committed
  causes (1d4071341 VineSwingingTree stumps, ccdfd7faf SubFill MaxDistanceFromWater): about 11 runs and 2.7 h
  per cause closed.
- The unattended loop that is meant to feed agents is idle: `out/det/queue.tsv` was last written 12-10 08:36,
  about 115 merges ago, and holds 6 rows, all boot or after-boot. `stepdiff` lock holds: 61 on 12-09, 36 on
  12-10, 0 on 12-11. `Oracle-Proof` trailers on master since 12-08: 7.

### What landed

- 115 branches merged since 12-09 21:00: 49 changed nothing under `crates/`; 33 are `fix-speed-*`. Master,
  12-08 to 12-11: `/// port:` tags 10,633 to 10,757, vector files 1,494 to 1,495, `TODO(exact)` 528 to 590.
- Det floors on master: 34 entries at prefix 1 on 12-10; 37 at 0 and 4 at 4 today (the census judge got
  stricter in 8302cd2c1). Wall-clock totals: state≠ 35,832, differ 5,568, 1 of 265 clean (12-08: 36,628, 5,504).

## 2. Method problems

### M1. The signal is serial; the organisation is parallel

Exact prefix is the first divergent frame. Every big-map entry reports the same row (wave regress.txt: prefix 0,
775-975 state≠ on all 37; the quiet 4: prefix 4, 216-234 state≠). So the corpus yields one or two findings per
pass, and closing one exposes the next. Six lines cannot share a queue of six rows. The symptoms measured above
all follow: all-or-nothing A/Bs, a re-pin of every toml per upstream fix, solo waves, installs queued behind
A/Bs. The 12-09 review named this ("33 scenarios currently show the same boot cause") and proposed unmasked
breadth; research/det-handover.md:70 still lists it under "Later".

### M2. One divergence per iteration, where whole categories could be diffed

- Start list: ours registered 233 invokes against vanilla's 342, found today as a first-frame divergence.
  Vanilla's full invoke list is already recorded for every frame (`det-invokes.txt`, 105,667 lines for
  det-ai-short). A multiset diff by (type, method, repeat) gives all 109 missing registrations at once.
- Inputs dropped for weeks: the id drift was a property of the harness, visible as "bot sent ItemCmd, ours never
  handled it" in research/det-unwired.md. A per-run count of fed inputs applied vs dropped would have shown it
  on day one. The run still prints "sendcounts skipped: no idmap.json" on every det entry.
- The report already holds category data nobody queues from: `draws per key (vanilla / ours)` (det-q-mount:
  NetworkPositionTick 34,952 vs 76,421) and per-stream totals ("98 in all", "490 in all").
- `+rsf.detfill` (each draw starts from vanilla's state) and `+rsf.detids` exist and stop cascades. Det runs
  leave them off by design. That is right for the gate and wrong for finding work: with them on, one run lists
  every independent divergence, not the first.

### M3. The gating system has no function-level proof

`git ls-tree origin/master data/vectors` has 0 files for SpawnHandler, SpawnPopulation, DensitySpawnPopulation,
SpawnGroup, SpawnDistribution or SpawnFilter. Spawn fill is what holds every scenario at boot, and it is being
debugged through whole-boot replays and print statements. porting-plan.md § Method says "verify by function,
then by world"; for this system only the world step exists. Each fill try is independent once the draw state is
pinned (boot draws already are, `det/boot.rs`), so vanilla's tries can be replayed through ours' filters
offline, all at once.

### M4. "Tagged" and "verified" overstate; the real gap is wiring

research/det-unwired.md: of 1,946 instrumented ported methods vanilla calls in det-q-items, ours never reaches
1,180 (61%); about 1,090 are boot and shared code (terrain and placement maps, SpawnHandler.FindAll), because
ours loads pinned boot state where vanilla runs the code. The breadth pass wrote ports "uncalled" by rule
(brief § Breadth pass). So 6,444 tagged is not 6,444 running, and "verified" (2,317) rose by 336 since 12-01
while vector files rose by 1: the gain is coverage reach from new entries, which means executed, not equal.
The missing 109 start-list registrations are this same gap.

### M5. Wall-clock entries still gate, and still cost two thirds of each wave

They hold whole waves (15 branch-holds above) on ceilings the 12-08 audit showed are non-monotone and mostly
harness error. Their totals have not moved in three days. Det is the yardstick by decision; the gate has not
followed.

### M6. Branches are small and the fixed cost is large

Median work 7-37 min, median shipping 129-153 min. Each ship pays a prepush (13.4 min of build hold, 234 s of
it `clippy-features`), a wave slot and, for det, an A/B. The speed line shipped 33 branches in 42 h and used
7.0 of the 34.4 h of prepush hold. porting-plan.md says "bigger branches"; practice is the opposite. The user's
"a lot of the checks are redundant" is borne out for three: the det A/B (M1), the wave's declared-entry rerun
(15 min gate hold, 12-11 11:26, for a review note; MOVED reports of 303 entries per branch are unreadable), and
clippy-features run in both prepush and wave.

### M7. The recorder and judge are still moving under the corpus

Prefix floors fell from 1 to 0 because the census count changed, not the port. Each recorder or judge change
re-pins every entry and needs a solo wave. Det tomls also carry derived text (`causes`, `absent`,
`max_state_diffs`) though only `min_det_prefix` gates, so code branches conflict on them (3 CONFLICT events).
Det is also host-bound (DET.md § Gotchas): the buildbox cannot judge it (3 remote A/Bs, all rc≠0, 86 min each).

## 3. Ranked changes

Payoffs are estimates from the numbers above. "Decision" marks what needs the user.

| # | change | payoff | cost | evidence |
|---|---|---|---|---|
| 1 | Boot-contract entries: one per world, 0-1 frames, judged on takes, parents, start invoke list (multiset) and a frame-0 statediff. Agents prove boot-affecting changes on these plus their own scenario; no 35-entry A/B while prefixes are 0 | det proof 12-40 min to about 1 min; frees about 10 h/day of the main gate lane; installs stop queueing | 1-2 agent-days | A/B outcome table; 2,514 entry-s of shared boot |
| 2 | Forced mode as the work-list source: `det run` with detfill + detids, ungated, writing divergences per key (draw site, take prefab + caller, invoke, send type) deduped across scenarios; it replaces `queue.tsv` | queue goes from 6 rows to a list every line can split; hunts stop being serial | 2-3 agent-days | M1, M2; today's id map was this idea, applied once |
| 3 | Spawn-fill vectors: one wide boot recording per world with vector probes on the fill chain; replay every vanilla try through ours offline. Rule: a hunt past 3 rebuild-and-run iterations stops and builds the capture | all mismatching tries per filter in one run; today 11 runs per cause | 1 line, 2-3 days | M3; 0 vector files; fill hunt |
| 4 | Wiring queue from `tools/det-unwired.py`, rerun now that inputs map: boot code first, ranked by vanilla calls. Headline metric "reached by ours / called by vanilla in det" | makes the long tail finite; each wired port is then run by 41 scenarios | rerun 1 h, then 2 lines | M4. **Decision**: replaces "verified" as the headline |
| 5 | Wall-clock entries stop holding waves: an unattributed ceiling breach lands with a MOVED note, or the 265 move to a nightly run | removes 15 branch-holds per 2 days (4-6 h each); nightly cuts wave regress from 17 to about 6 min | 0.5 day | M5. **Decision**: relaxes a gate |
| 6 | Freeze recorder and judge between scheduled re-pins: changes collect on one branch, one scripted re-record + re-pin a day; drop derived text from det tomls | daemon paused 11.4 of 24 h today; no more per-branch re-pins or toml conflicts | 1 day | M7 |
| 7 | Fewer, larger ships: tooling lands once or twice a day as one branch; `clippy-features` and the declared rerun run in the wave only; the speed line builds 1-3 before any new gate or check | about 9 h/day of build hold; fewer wave slots | policy + 0.5 day | M6. **Decision**: pauses new checks |
| 8 | Det on the buildbox: record an Intel twin of the stores there (41 recordings, 2-4 min each) or add an AMD host | doubles det capacity; also settles whether "exact" is per CPU vendor | 1 day + install | M7. **Decision**: hardware / install |

First steps:
1. Re-record the quiet world with `FRAMES=1`, `pin-det` it as `det-boot-q`; diff `det-invokes.txt` frame 0
   against ours' start list as a multiset and file the rows.
2. By hand, run det-q-mount with `+rsf.detfill` and `+rsf.detids`; count distinct divergent keys against the
   strict run's one row. If it is under about 20, the list is the week's plan.
3. Arm vector probes on the fill chain with `PROBE_BOOT=1` on the quiet world (smaller than the 18.6 GB big-map
   boot); check that the vector bench can load the world's colliders before recording the big map.
4. Rerun `tools/det-unwired.py` on today's master for det-q-items and det-q-combat.
5. Pick "land with a MOVED note" or "nightly" for wall-clock entries. 6. Put today's pending recorder and
   judge changes on one branch; pick the daily re-pin slot.
7. Fold the open `fix-speed-*` work into one branch; move `clippy-features` out of `tools/prepush.sh`.
8. Check whether the vanilla install and tap run on the buildbox (docs/truth/LINUX-INSTALL.md).

Order: 1 and 2 first (they change what every line does next); 3 and 4 are the two lines that feed on them;
5-7 are policy and can land the same day; 8 once 1 shows how much det capacity is still short.

Keep: det as the yardstick, the prefix as the gate, the wave's byte ratchet, prepush build and tests (9% fail
now, 26-33% before), and the quiet tier (3.4 ms per frame against 31 ms on the big map, and the only entries
past frame 0: move the per-system scripts there, as det-handover.md § Next says).

## Not verified

- No runs. Forced mode's yield (change 2) and the fill chain's vector reach (change 3) are untested; each
  first step is the test.
- Branch spans use commit times (work before a first commit is not counted), and merged branches are
  classified by paths touched (`crates/` vs the rest), not by intent.
- The hunt count covers one hunt, read from scratchpad file times and the two commits it produced. The prefix
  moves to 2, 6 and 11 reported today are on branches; master's floors are as stated above.
- Whether vanilla's own det output differs between CPU vendors, or only ours', was not checked.
