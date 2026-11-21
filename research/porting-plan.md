# Porting the unported systems: plan and tooling (2026-11-11)

Goal: port every remaining vanilla server system exactly, with a test that proves it, at a fraction of
the current cost. Unported inventory: the "Not ported" sections of `docs/server/*.md`.

## Decision 2026-11-21 (current; overrides § Process 4–5 and § First week)

- Agents work from `task port:queue` (callees first, `--ready`): ai, vehicles, electricity first.
- Divergence hunting only for merge-blocking regressions.
- Bigger branches, each from origin/master (never stacked on another fix branch); land in batched merge waves.
- Measure with `porttags progress --merges` (lands with fix-portprogress).
- Handovers: one per area, Start here / Tools / Live queue, ≤150 lines (research/INDEX.md).

Stale below: § What the record says (2026-11-11 snapshot), § First week (done), § Process 4–5 (marked).
T1–T4 are built (rsre packet/queue, census, vectors, determinism-spike.md).

## What the record says (this session, 2026-11-03 → 11-11)

Measured with `mine-transcripts.py` and `out/.locks.log`:

- **Fix agents:** 1.5–3.7 h and 200–340k tokens each. Most of that is waiting.
  - **Gate lock:** 171 holds, 13.9 h of waiting summed over agents, longest single wait 43 min.
  - **Build lock:** 5.1 h of waiting.
- **Coordinator:** 91% of background wall time was idle, waiting on jobs. About 40 coordinator turns went
  to relaying "agent is waiting" notifications.
- **Merges:** 3 of 6 merges in the last round failed on regress-ceiling churn. Each branch ratcheted ~93
  ceilings from its own base. Each failure cost a ~10 min re-gate plus a hand re-accept.
- **Disk:** filled 3× (`out/botfarm` 48 GB, `out/regress` 39 GB).
- **The method is the bigger problem.** The loop is divergence-driven: random bots, then a diff, then a fix
  per cause. That suits polishing ported areas, but it can't see an unported system: bots rarely
  exercise it, and replay pins hide it (AI, gunfire, PhysX poses are fed from vanilla). Each fix also
  pays for a 40-window hunt plus a 152-entry gate, where a function-level check would take seconds.
- **Already built** from `divergence-tooling.md`: segments, canaries, randdiff, `--vs-bin`.
- **Not built:** probe vectors, binary bisect.

## Shift: port by system, verify by function, then by world

For each system: inventory → port with function-level oracle tests → deterministic long-run world
comparison → one botfarm pass to catch interaction bugs. Hunts become the final check, not the driver.

## Tooling to build (in order)

### T1. System packets (`rsre packet <Type.Method|system>`), 1 d

- The call-graph closure of a system's entry points: RPCs, `InvokeRepeating`s, `ServerInit`, `Save`/`Load`.
- Each method is marked ported (`/// port:`), pinned or unported.
- Included with it: the fields it reads and writes, the RNG draw sites, and the convars.
- One file per system: an agent reads that instead of re-grepping the decompile (`out/decomp`, read-only;
  the packet points into it and never copies code into tracked files).

### T2. Vanilla call census, 0.5 d

- A tap-mod Harmony counter over every server method during a long vanilla run, with bots plus admin
  scenarios.
- Ranks unported methods by how often vanilla runs them, so the port order follows real behaviour, not
  what bots happen to hit.

### T3. Trace oracle (probe vectors, extended), 2 d

- Probes record args and returns today. Extend them to record the method's read set on entry:
  - watched `this` fields and the static/convar values it reads;
  - the RNG state;
  - `Time.time` / `realtimeSinceStartup`.
- On exit, record the write set.
- `replay vectors <run>` writes `data/vectors/<Type.Method>.jsonl`. A generated Rust test calls our port
  with the same state and compares the writes bit for bit.
- Milliseconds per check, no gate, no vanilla. Most porting work happens against these.

### T4. Deterministic vanilla, 1 d spike then 2 d

- **Harmony at boot:**
  - seed `UnityEngine.Random` and every `System.Random` construction from a fixed seed;
  - fix the frame step with `Time.captureDeltaTime`, so `Time.time` advances per frame, not per wall clock;
  - route `Realtime`/`Stopwatch` reads to frame time.
- **Ours** runs the same lockstep frames with vanilla's xorshift seeded the same.
- **Result:** for systems without multi-body physics we compare directly, without pins. That opens:
  - **long-run world diffs with time warp:** hours of growth, decay, spawns and electricity in minutes.
  - **state-hash streams:** both servers emit per frame a hash per system (entities and fields). The first
    differing frame and entity come out automatically, with no end-of-window bisecting.
- **Spike risks:**
  - netcode and AntiHack read wall time;
  - jobs and threads;
  - PhysX stays non-deterministic when bodies are batched (stage 10–13).
- The spike measures how many systems this covers.

### T5. Directed scenario packs, 0.5 d per system

- Per system, a botfarm repro script that builds its state with admin commands and bots and then runs it.
  Examples: wire a grid; plant and fast-forward; start an event.
- These replace random bots for coverage of that system.

### T6. Native RE for Unity-side behaviour, on demand

- Use the stage 11–13 method (native memory probes plus Ghidra on `UnityPlayer.so`) where C# hands off to
  native code: WheelCollider, NavMeshAgent steering, CharacterController.
- Note: the PhysX vehicle SDK is in NVIDIA's 4.1.2 source that we already build.

## Process and cost changes (do first, ~0.5 d)

1. **Agents never ratchet ceilings.** Only the merge wave on master runs `--update`. Agents `--accept`
   real trades only. That removes the ceiling-churn failure class.
2. **Selective gate.** Each regress entry has a `probe.fns.json` (the functions it exercised). The gate
   runs only the entries that exercise the branch's changed `port:` functions, plus the canaries. The full
   set runs once per merge wave.
3. **`regress bisect`** over archived binaries (`out/bin/<sha>`), with no rebuilds.
4. **Hunts are paused** while the tooling is built (decided 2026-11-11; now: only for merge-blocking
   regressions, see § Decision 2026-11-21). All agents stay on Opus.
5. **One agent per system** for its whole life, instead of a swarm per cause. Fewer lock fights and
   fewer re-reads. (Stale: "3 concurrent".)
6. **Coordinator** acts on finished reports only; no per-notification status turns.
7. **Disk:** keep segment and regress outputs only for failures; hunts keep pinned windows only.

## System order

Value = live-server behaviour gained. Test = how exactly we can prove it.

| # | system | test path | notes |
|---|---|---|---|
| 1 | Electricity (IOEntity graph, power flow, batteries, switches, door controllers, card readers) | T3 + T4 | managed, deterministic; unlocks powered deployables, ovens, turrets |
| 2 | SpawnHandler, collectibles, ore respawn, monument spawn groups, PuzzleReset | T4 (RNG) | removes `danglingSpawnedInstances` and spawn pins |
| 3 | Farming: growables, genes, growth, hatching | T3 + T4 time warp | |
| 4 | Small deployable families: vending/shopfront/market, bear trap, signs/media storage, door extras, ovens/composters, mailboxes, mannequin/racks | T3 + T5 per family | batch by `surface.json` family |
| 5 | Player-deployed AutoTurret (targeting, ammo, auth) | T3 + T5 | after electricity |
| 6 | Scheduled events: patrol heli, CH47, cargo ship, Bradley, airdrops, deep sea | T4 + T5 | decision layer exact; paths from data |
| 7 | AI decision layer (BaseAIBrain FSM, senses, targeting) for animals and NPCs | T3 | locomotion approximate on Unity's navmesh (exported via the truth mod); exact steering needs T6 |
| 8 | Vehicles: engines, fuel, driving input, collision damage | T3 + T6 | WheelCollider = PhysX vehicle SDK |
| 9 | PhysX for vehicles (stage 14 sizing) | oracle | prerequisite for exact piles near vehicles |
| 10 | Remainder: safe zones/PvE/game modes, clans table trigger, missions, water weapons | T3 | |

## First week (done; kept for the record)

0. Finish the in-flight branches: metab2, inv5, car2, misc16, PhysX stage 14.
1. Process changes 1–3 (0.5 d).
2. T4 spike (1 d). Its result decides how much of the plan runs on direct comparison and how much on pins.
3. T1 + T2, then the census run. This gives the exact unported list.
4. T3 on electricity as the pilot system. Measure tokens and wall time per ported method against the
   current loop.
