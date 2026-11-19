# Where line agents lose time and context, 2026-11-18..19

Data: 103 line-agent transcripts started 11-18 00:00..11-19 13:40 (172 agent-h, ~110/day), `out/.locks.log`,
`out/merge-wave/`. Scripts: `agents-*.py` here. Not repeated: `../iteration-speed-2026-11-18.md`.

## Headline

**Agents spend 72% of their wall time waiting and 11% porting.** The biggest single cost is new on
11-19. The mandatory build queue (`tools/locked.sh build`, 2 slots, rule added 11-18 evening) yields
to the whole merge wave, not just its build phase. On 11-19 agent builds queued for **25.8 agent-h
in 13.5 h**. Agents waited with a slot free for 8.8 h of that, and 7.4 h of it fell inside merge
waves. Mean background build job: 4.2 min on 11-18, **12.2 min** on 11-19.

## 1. Timeline per agent

`agents-mine.py` charges each gap between transcript records to one class: a foreground call, model
generation (charged to the next call's class), or idle after the turn ended (charged to the job
whose notification woke the agent). Foreground `tail --pid`/`tail -f` polls are charged to the
newest background job still running. The class columns include waiting; "wait" = idle + polls.

| agent | id | wall min | port | build | regress/replay | vanilla | diag | poll* | handover | wait | 1st edit min | ctx@1st edit k | max ctx k |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| IO30: conveyor amounts | a7e5185 | 122 | 11% | 36% | 8% | 34% | 7% | 2% | 1% | 69% | 1.5 | 60 | 320 |
| Events41: LateSpawn navmesh | a46faad | 85 | 23% | 8% | 17% | 1% | 38% | 8% | 1% | 49% | 1.7 | 85 | 358 |
| NPC45: tool findings, critters | a821e18 | 257 | 3% | 15% | 45% | 2% | 2% | 1% | 21% | 90% | 7.1 | 157 | 251 |
| Gatherfarm24: merge, oracle | a8de3fe | 480 | 3% | 15% | 25% | 8% | 3% | 44% | 1% | 88% | 0.4 | 53 | 365 |
| Plugins42: drops, enters | a5d0326 | 79 | 9% | 1% | 21% | 8% | 11% | 17% | 1% | 79% | 0.5 | 60 | 251 |
| Vehicles42: hurt-trigger | af26732 | 87 | 7% | 62% | 1% | 2% | 12% | 12% | 1% | 76% | 5.2 | 124 | 262 |
| Tool10: next tool gaps | a9afb2f | 51 | 18% | 55% | 1% | 1% | 15% | 2% | 3% | 55% | 1.2 | 62 | 315 |
| Gatherfarm27: dead rejoin | a9db6bc | 74 | 8% | 44% | 34% | 2% | 10% | 1% | 1% | 79% | 5.0 | 119 | 231 |
| NPC53: shopkeeper kit | a5840f6 | 169 | 6% | 88% | 1% | 0% | 3% | 0% | 0% | 88% | 4.0 | 120 | 295 |
| Gatherfarm29: join frame order | a33cdf4 | 179 | 4% | 39% | 9% | 15% | 6% | 25% | 0% | 64% | 3.8 | 97 | 329 |
| IO11: missing IO nodes | ab21715 | 94 | 44% | 50% | 1% | 0% | 2% | 0% | 1% | 50% | 7.3 | 207 | 364 |
| Vehicles46: pose stamps | af141ca | 92 | 14% | 42% | 20% | 0% | 10% | 13% | 1% | 72% | 6.8 | 130 | 319 |
| **all 103** | | 10340 | **11%** | **27%** | **24%** | 6% | 13% | 13% | 2% | **72%** | med 3.3 | med 99 | med 316 |

\* poll = waits whose target can't be attributed (background `until …; sleep` scripts, `echo
waiting` placeholders). Docs reading is 1% of wall everywhere, so it has no column. Over all 103:
idle 50%, foreground polls 22%, model generation 25%, other foreground tools 4%. The largest
classes: idle on build 18.5%, idle on regress 12.6%, model reading code 6.1%, model writing edits 3.1%.

- **Porting time** (model time on edits, code reading and decomp) is 11%. The first src Edit comes at
  a median of 3.3 min, and the first background build/regress/vanilla job at 3.1 min. Startup is
  short in wall time. Its cost is context (section 2).
- Background build jobs since 11-18: 132 builds (13.5 h), 141 tests (11.6 h), 94 clippy (14.0 h;
  median 2.2 min, mean 9 min, so the queue makes the tail). Quotes: af141ca 12:08 "The queue has
  four waiters ahead."; a7ffd29 06:05 "Still queued behind the merge wave"; a5840f6 10:44 "The build
  is still queued behind a merge".

| build queue (`agents-buildq.py`) | agent builds | queued agent-h | median queue | merge waves (h covered) | waiting, slot free | of which in a wave |
|---|---|---|---|---|---|---|
| 11-18 | 12 (most unlocked) | 5.9 | 0 s | 20 (20.0 of 24.3) | 5.1 h | 4.5 h |
| 11-19 | 227 | **25.8** | 151 s (p90 1168) | 29 (9.6 of 13.5) | **8.8 h** | **7.4 h** |

Cause: `merge-wave.sh:28` holds `out/regress/.merge-pending.$$` for the whole wave. Every non-PRIO
`locked.sh build` sets `yield=1` (`:33`) and spins while `pending` holds (`:114`). A wave now runs
11–54 min, mostly regress. Merge builds held slots for only 4.1 h on 11-19.

## 2. Handover chain: what each successor re-pays

- **Fixed start: 44.8k tokens** (median first context). It includes the Artifact tool definition
  (38.7k of the tools' 55k chars, ~10k tokens) and three always-loaded files: global CLAUDE.md
  8.4k chars, project CLAUDE.md 13.2k, MEMORY.md 9.0k (api-request-shape of a9db6bc).
- Context at the first src edit: median **99k** (p75 127k) after 3.3 min. Tool results in the first
  25 min average 205k chars, **73% of an agent's total** (280k). By class: code-read 47%, out/
  inspection 13%, docs 12%, decomp 10%.
- Docs are no longer the hog. Before the first edit, an agent reads a median 15k chars of docs: the
  handover ~6.7k and REPLAY.md ~6.4k (36 agents). Ranged reads from agent-rules work. The cost is
  code: **20% of source chars re-read a file the predecessor had already read** (2.5M of 12.5M, 96
  successors). Main to a9db6bc at 07:41: "you're at ~141k tokens after 6.5 minutes."
- Final context is roughly ⅓ tool results and ⅓ the agent's own output, with 27–95k tokens of
  thinking (`agents-ctx.py`, 14 agents). At a median wrap of 316k that gives **103 handovers in
  37.7 h**, each re-paying ~100k tokens (45k fixed plus ~55k to get back up to speed).

## 3. Tool adoption vs hand-rolled (line agents; calls/agents)

| | 11-17 (47 ag.) | 11-18 (69) | 11-19 (23) |
|---|---|---|---|
| firstdiv | 22/4 | 19/6 | **46/13** |
| `+rsf.trace` / `RSF_REGRESS_SERVER` | 0/0 | 11/2 | **53/15** |
| `replay probes` ; `replay watch` | 0 ; 0 | 15/9 ; 8/4 | **76/10 ; 35/10** |
| statediff (of which `--watch`, `--ab`) | 34/7 | 140/19 (12, 0) | 64/12 (29, 26) |
| spawndiff ; replay-at.sh ; wave-attrib | 0 ; 0 ; 0 | 1 ; 17 ; 1 | 37 ; 26 ; 6 |
| checkpoint ; retry.sh (landed 11-19 11:59) | — | — | 1/1 ; 1/1 |
| debug-print edits (`eprintln!`/`dbg!` added) | 42 in 15 | 39 in 17 | **2 in 1** |
| inline python ; jq ; grep on *.jsonl | 492 ; 33 ; 222 | 601 ; 270 ; 644 | 150 ; 232 ; 208 |

Temporary tracing plus rebuild almost stopped. Hand-rolled JSON digging did not: on 11-19, 14–19 of
23 agents still did it. By file read: pins.json 73, probe.jsonl 59, entities.json 37, mapspawn.json
28, rand.jsonl 20, trace.jsonl 19, det-spawns.jsonl 18. The patterns are group-by/count (`jq -r .fn
| sort | uniq -c`: a5d0326, a655c27), hex→float in python (ae9aa98, a3eaa4a), and per-uid tracks
paged out of pins.json (ae59145). No tool reads pins.json, and `replay probes` has no group-by.
Ad-hoc `RSF_*` switches are mostly documented. Undocumented: RSF_DEEPSEA_CYCLE, RSF_WORLD_TRUTH,
RSF_SOAK_SERVER_ARGS, RSF_NPC_RANDLOG.

## 4. Waiting mechanics

- **The user's bash-guard hook blocks Monitor.** Since 11-17, 113 of 136 Monitor calls failed with
  `PreToolUse:Monitor hook error: … Blocked by bash-guard [poll-loop]`. The rule is
  `foregroundOnly`, and Monitor input has no `run_in_background`, so every `until …; sleep` is
  refused. The block message itself says to use "the Monitor tool". The 27 that passed used
  `tail -f`/`inotifywait`.
- Fallbacks: 172 poll-loop blocks (Bash + Monitor; 47 s mean to the next call, 2.2 h); 1202
  `timeout N tail --pid` foreground polls (0.31B cache-read tokens); **766 `echo waiting`/`echo
  idle`/`true` placeholders in 56 agents** (median 2.3 s apart, 209M cache-read tokens). ab4abe3
  (NPC42) 15:07: `echo waiting` → `echo idle` → Monitor `until grep` (blocked) → Bash `until grep`
  (blocked) → "I'll continue once its completion notification arrives". Ending the turn was right.
- The pgrep/fifo disaster pattern is gone: 4 `pgrep` calls on 11-19 and no `.fifo` waits. Turns
  woken by a coordinator message almost always still had a background job running, so waiting on
  main itself costs about 0.

## 5. Other repeated losses

`cd X && …` blocked 204× in 101 of 103 agents (mostly `cd WT && git status`, 3 s each; not in
agent-rules). Heredoc 38× and `sed -i` 8× blocks, ~5 s each. Session restarts killed background jobs
in 5 agents on 11-17 and 5 on 11-19 (a5840f6 waited 29 min on a build that was gone). Main sent 9
memory-thrash holds.

## Ranked proposals (agent-h/day saved, against ~110 line-agent-h/day)

1. **The build queue should yield only while a merge needs a build slot** (`merge-wave.sh`,
   `locked.sh`). Hold `.merge-pending` around the build/test-build/clippy stages and drop it before
   regress. If memory forbids that, keep one agent slot during regress. **15–30**: the queue was
   46 agent-h/day on 11-19, and ⅔ of waiter time had a free slot inside a wave. Check:
   `agents-buildq.py 11-20` median ≤ 30 s, merge-wave timeouts unchanged.
2. **Split the rsf-server test harness out of the lib** (11-18 #5, still open: `src/tests/` is still
   in the lib). Since 11-18: 141 test, 94 clippy and 132 build jobs. A body edit spends 94 of 140 s on
   the cfg(test) rebuild while holding a shared slot. **~3**, plus a shorter queue.
3. **Let Monitor through bash-guard** (user config: skip `poll-loop` when `tool_name ===
   'Monitor'`, `bash-guard.mjs:168`). Add an agent-rules line: "To wait, end your turn or Monitor an
   until-condition; no `echo waiting`, no leading `cd`." **~1.5**, plus ~0.3B cache-read tokens/day.
4. **`replay pins` reader, plus `replay probes --count <field>` / `--fields a,b`** (group-by,
   projection, decoded floats). These replace the jq/python/grep calls (1515 on 11-18, 590 in 11-19's
   first 13.5 h). Model time on ad-hoc scripts plus out/ inspection: 10.2 h since 11-18. **~2–3**,
   plus context (ad-hoc + out/ results = 21% of result chars).
5. **Cut the fixed start context.** Add a `.claude/agents/line.md` type with a tools allowlist (Bash,
   Read, Edit, Write, Grep, Glob, SendMessage, Monitor, TaskStop; this drops Artifact, ~10k tokens),
   and keep MEMORY.md's coordinator notes out of subagents. Give handovers a "files read" map
   (path:range + fact) to cut the 20% re-read. That is +15–25k usable tokens per agent, ~8% fewer
   handovers. **~0.5** in wall time; the main gain is tokens.
6. **Measure checkpoint/retry.sh before pushing it in briefs.** Regress/replay waiting is 26 agent-h/day.
   tool12 landed at 11:59 on 11-19, and 1 agent has used it. On 11-20 agents, compare retry runs with
   full-entry runs. A 2× shorter entry would save ~10. Unmeasured.

## Re-measure

`D=research/iteration-speed-2026-11-19`: `python3 -I $D/agents-mine.py 2026-11-17 all.json` (~12 s), then
`agents-report.py all.json '11-18 00:00'` (tables, tallies); `agents-detail.py <since>
fgtop|coordidle|blocks|monitor|python|envs`; `agents-chain.py <since>`; `agents-ctx.py <id>…`;
`agents-buildq.py 11-19`; `agents-list.py <since>`.
