# botfarm — running the farm, reading its report

`tools/botfarm` is the orchestrator of docs/design/BOTFARM.md: bot scenarios on a local staging
vanilla server, each scenario's window replayed against rsf-server, coverage of
`data/surface/<build>/surface.json` accumulated, divergences ranked. It runs scenarios until the
stop file appears.

```
task botfarm -- [--run NAME] [--bots 3] [--groups 1] [--vanillas 1] [--scenarios reach,auto,gaps,<template>,…] [--duration 90]
    [--world bigmap|default] [--colliders out/physics/26139947/colliders5.bin]
    [--max-scenarios N] [--stub] [--seed 1] [--server-dir C:\rust-builds\staging-26139947]
    [--port 28955] [--world-seed 12345] [--stop-file out/botfarm/STOP] [--surface F] [--rsre EXE]
    [--bin-dir DIR] [--replay-timeout 900] [--tap-mb 2048] [--console]   # background; stop: touch out/botfarm/STOP
    [--probes data/probes.auto.toml]                                # function probes, both sides (PROBES.md)
    [--segment 15]                                                  # vanilla saves every 15 s; segments replayed apart (§ Segments)
    [--vs-bin <commit|path>]                                        # also replay each kept window with that binary (§ Comparing runs)
botfarm report out/botfarm/<run>                                   # rebuild report.md + summary.json
botfarm triage <run> [--replay-dir rereplay] [--only 3,25] [--segments]  # out/botfarm/<run>/triage.md: causes + repros (PROBES.md § Triage)
botfarm triage <run> --vs <prev-run> [--vs-bin <commit|path>] [--jobs 2]  # ours vs vanilla split per cause (§ Comparing runs)
botfarm archive [--exe target/sim/replay] [--commit SHA]           # keep a replay binary in out/bin/<commit>/
[JOBS=2] [OUT=rereplay] [CONSOLE=1] [PROBES=none] sh tools/botfarm-replay.sh <run> [s1 s2 …]   # re-replay saved scenarios against this build
```
One scripted window on a warm vanilla instead (seconds, not minutes): `botfarm repro`,
docs/net/REPRO.md.
`--console` / `CONSOLE=1` replay with `replay --console` (ConsoleMessage replies compared,
docs/net/replay/HOW-IT-WORKS.md § How it works (Console replies)): reply causes (`console <command> …`) rank beside the others
and the script prints `console replied/differ` per scenario; action totals are unchanged.
`tools/botfarm-replay.sh` writes `<run>/<s>/$OUT/` with the farm's own flags (probes when the
scenario has probe.jsonl, `--save-end`, colliders, the report's members as moderators,
`+rsf.maxconnectionsperip 64`: without it a 9-bot window lost its 6th connection), building under
the build lock and replaying under the gate lock; read it with `botfarm triage <run> --replay-dir
$OUT`. Worktrees replaying the same run at once each set their own `OUT`.
Wounding/death per player, vanilla against ours: `capdiff health` (docs/net/CAPDIFF.md) on
`<s>/tap.jsonl` and `<s>/$OUT/ours.jsonl` with the report's origins.
The task builds `botfarm`, `replay` and `rsf-client` with `--profile sim`; botfarm runs the other two
from its own directory (`--bin-dir`). Run it from the repo root, in the background.

**Lanes and pipeline** (`lane.rs`, `farm.rs`, `install.rs`): `--vanillas N` runs N vanillas side by
side, each a lane playing its own scenarios (numbers handed out in turn, so `s<n>`'s scenario and
seed don't depend on the lane). Lane 0 runs from `--server-dir` on `--port` when no server runs
there and `out/botfarm/repro.lock` (the `botfarm repro` lock, same port) is free; otherwise, like
lane i, from `<server-dir>-farm<i>` on `--port + 20·(i+1)` (+1 rcon, +2 query), holding
`<clone>.lock`. A clone is `cp -a --reflink=always` of the install, made on first use (btrfs: 0.4 s,
0 B exclusive) and reused. tap-run.sh builds the mod under a `flock` (lanes share
`out/tap-bin/<build>`). ~5 GB per RustDedicated: check `free -g` before `--vanillas 3`.
A played scenario's vanilla-side coverage (`count`, `exercised`, rejects, new entries) is merged at
once, so the next bots steer by it; its replay (`land.rs`) runs in a background thread while the
lane plays on, at most 2 replays at a time (a lane waits for a slot); the verdicts, `scenario.json`
and the report row follow when it lands.

## What one run does

1. **Boot** (`vanilla.rs`): `pwsh -Command tools/tap-run.ps1 -LoopbackAuth -Owners <bot ids> -Relay $false
   -Seed <seed> -Size <size> [-Save <world .sav>] -Port 28955 -StopFile <run>/vanilla-<k>/stop.flag -Out <run>/vanilla-<k>`,
   which builds and deploys the tap mod and undeploys it on exit (seed/size/save from `--world`, § Worlds).
   Linux: `tools/tap-run.sh` with the same settings as env vars, plus web RCON for the console
   (docs/truth/LINUX-INSTALL.md § Console and capture).
   `-Command`, not `-File`: with `-File` the owner list arrives as one string.
   Before deploying, botfarm waits (up to 30 min) while any RustDedicated from that install runs:
   the install is shared with other sessions. Ready = `Server startup complete` in its server.log,
   then `rsf.postload` (tools/tap/src/PostLoad.cs) polled every 0.5 s until it reports nothing
   pending, at most 15 s (`POST_LOAD_SETTLE`): ElectricGenerator's `ForcePuzzleReset` (4 s after
   load: every unoccupied monument puzzle killed and respawned, oilrig RHIBs too), the
   `PuzzleReset.RespawnGroups` it queues 1 s later, the new RHIBs' `LootFill.DelayFill` (5 s
   later: drybox loot) and restored ground vehicles still awake (cars, bikes settling) must be
   done before the first window's `window.sav`. hunt-14's lane-first windows s1–s3 opened ~2 s
   early: 21 `puzzleReset.danglingSpawnedInstances` + 15 `smallboatpassenger` state rows each that
   no replay of a `.sav` can pin (the respawns are mostly off the wire and over the probe cap).
   Waiting on the puzzle invokes alone (6.4 s) left a first repro window with 232 state
   differences (drybox loot, rolling cars/bikes) against 22–32 later. Bigmap, 2026-11-20: resets
   done 5–7 s, fills ~9.5 s, the last vehicles asleep 14–19 s after startup (one boot ran past
   the cap on a slow RCON reply), so bigmap gains nothing: the wait is exact instead of a guess. After `end-<n>` the slices follow `rsf.flush` (the mod
   flushes its streams before replying) instead of a 1.5 s sleep.
   The world's `.map` is copied to `vanilla-<k>/` under its own name (rsf-server reads the seed
   from it) for the bots' `--map` and the replays. Its rally spots are computed once per map and
   collider bake (`rsf-client rallies --map … --colliders …` → `out/botfarm/rallies-<map>.json`,
   redone when `--colliders` is newer; log
   `<run>/rallies.log`; docs/client/HEADLESS-CLIENT.md § Bots) and passed as `--rallies`.
2. **Per scenario `s<n>`** (`scenario.rs`), round-robin over `--scenarios`, seed = `--seed + n`:
   - gaps = surface entries no run got accepted (`gaps.json`, first 500);
   - byte offsets of the mod's live `tap.jsonl`, `rand.jsonl`, `coverage.jsonl`;
   - `server.save` typed into the server console (`tools/vanilla-console.ps1`; no extra player in
     the capture), the new `.sav` copied to `window.sav` once its size holds still;
   - `rsf.mark start-<n>`, the bots, `rsf.mark end-<n>` (each marker waited for in tap.jsonl);
   - `rsf.mark save-end-<n>`, `server.save` → `window.end.sav` (a failure is logged, not fatal;
     docs/net/replay/STATEDIFF.md § World-state diff);
   - each live file's bytes past its offset sliced into `s<n>/`;
   - `replay s<n>/tap.jsonl --fast --session all --from-mark start-<n> --to-mark end-<n> --save
     s<n>/window.sav --save-end s<n>/window.end.sav --map <world> --colliders <--colliders> --server "+moderatorid <id> … (one per bot) +rsf.maxconnectionsperip 64"
     --out s<n>/replay` (64 = tap-run's loopback-auth vanilla; ours defaults to 5 and kicked the
     6th bot); a session the replay cannot plan is left out with a warning, not the window;
   - coverage lines of the window resolved to surface entries and merged into
     `out/botfarm/coverage.json`; `s<n>/scenario.json` written; `report.md` rewritten.
3. **Bots** (`bots.rs`): `rsf-client bot --server 127.0.0.1:28955 --bots N --groups G --scenario S
   --seed S --auth loopback --duration D --surface … --coverage out/botfarm/coverage.json --map <world>
   --rallies … --out s<n>/bots` (bots join 2.5 s apart on their own and steer by coverage.json's
   `count`). `--groups G` puts G isolated groups of N in one window: G·N bot ids go to the server's
   owners and the replay's moderators, and all G·N connections replay in the one lockstep sim
   (15 sessions in ~3 s).
   `--stub` instead starts N plain `rsf-client join … --auth dev --cmd …` clients 2 s apart, each
   typing three uncovered user console commands (placeholder arguments; kill/respawn/tutorial/app
   commands excluded): for testing the farm without the engine.
4. **Stop**: the stop file is checked between scenarios; vanilla is stopped through tap-run's stop
   file, the full capture copies in `vanilla-<k>/` are deleted (the scenarios hold their slices) and
   the stop file is removed.

## Mutate (differential fuzzing)

`--scenarios mutate` (or `repro run data/repro/mutate.txt [--seed S]`): half the steps run the
`mutate` template (`crates/rsf-client/src/bot/mutate/`; never a random pick elsewhere), six actions
each, against vanilla; the window's replay is the diff. Kinds: surface RPCs on targets the catalog
finds, made ready as a valid call (edge args by read type — `rsf_net::junk` FLOATS/INTS/WORDS,
shared with tools/fuzz —, wrong/zero/max/unknown/vanished/other-kind ids, byte mutations, trailing
or truncated bytes, a wrong target, a burst past `CallsPerSecond`); user console commands (catalog
deny list) and setup's admin `giveid`/`give`/`teleportpos` with edge, missing, extra, 70 KB or
invalid-UTF-8 args; `MoveItem`/`ItemCmd` with edge slots, amounts and ids; extra ticks with edge
fields (in the bot's tick stream); raw World/VoiceData/EAC/second Ready/unknown-id messages; and
the above from a dead (`kill`), wounded (`injure`) or seated player. Each bot.jsonl line has kind
`mutate`, `{"seed", "mut", …}`: `Rng::for_bot(seed, 0)` redraws it. A kick is that line's outcome;
the bot rejoins (3 per template run) and goes on.
Vanilla's exceptions during a window (its `server.log` slice `s<n>/vanilla.log`, web RCON's own
dropped) go to `scenario.json` `vanilla_exceptions` and report.md § Vanilla exceptions; repro
prints them, and reports a vanilla that died.
A tick the replay cannot decode (NaN) goes to ours as is (`tools/replay/src/rewrite.rs`).
Limits: the replay remaps ids only in MoveItem/ItemCmd/DoDeploy/PlayerAttack args, so an id
argument elsewhere reaches ours unmapped (melee PlayerAttack is never mutated: the replay decodes it).

Verified 2026-11-03 (staging 26139947, bigmap, `repro run data/repro/mutate.txt --reset`, seeds
11/22/33/44/55/44, 29–55 mutate actions per ~45 s window). Vanilla never died. Kicks, vanilla vs ours:
NaN tick `Invalid Packet: Player Tick` (equal once the replay forwarded it), second Ready
`Invalid connection state` (equal), `RPC Error in OnProjectileUpdate` (equal), InsideTerrain
(equal); `RPC Error in` `RPC_OpenFuelWithKeycode`/`RPC_StartClimb`/`UpdateAccessoryOnItem`: ours
does not kick; a junk World message: ours kicks `Invalid Packet: World`, vanilla ignores it.
Vanilla exceptions without a kick: `CopyPaste.PrepareEntityProtos` NRE (paste), `ClanManager.Server_GetClan`
read past end.

## Worlds

`--world` (`tools/botfarm/src/world.rs`; default `bigmap` since 2026-10-30: every scenario places
— `auto`/`reach`/`gaps` deploy, a template's scenario runs `auto` half the time — and 12345 has no
buildable spot):

| world | seed / size | vanilla boots | build-OK rally spots |
|---|---|---|---|
| `default` | 12345 / 1000 | a fresh world (no `-Save`) | 0 (Harbor's no-build volume covers what the road leaves) |
| `bigmap` | 2026 / 2000 | `out/m2-26139947-2000/proceduralmap.2000.2026.289.sav` + its `.map` | 259 of 1006 grid points; 233 rally spots |

Per-world data and where ours finds it — everything else (truth, placement.json, spawns.json) is per build:
- `.map` + `.sav` (Linux: `SEED=S SIZE=N OUT=out/m2-26139947-<size> tools/map-sav.sh`, which keeps vanilla's
  names and also copies the occlusion grid): `pwsh tools/map-sav.ps1 -Seed S -Size N -OutDir out\m2-26139947-<size>` (then rename the
  `.sav` to `proceduralmap.<size>.<seed>.289.sav`, the name tap-run's `-Save` wants). The replays get the
  `.map` vanilla ran (copied per run) and each scenario's `window.sav`; topology, splat and spawn areas
  come from the `.map`. Vanilla regenerates the identical `.map` (same hash) and loads the `.sav`.
- Colliders: none per world. `task physics:bake` bakes every prefab's colliders (PRVB included) and the
  `.map` places them at load: a bake against 2000/2026's `.map` is byte-identical to 12345's.
- Occlusion grid: `pwsh tools/occlusion-grid.ps1 -Map <.map> -OutDir <scratch>`, then copy the `.dat`
  into `out/occlusion/26139947/` (ours picks `<map stem>_occlusion_3.dat` by the map's name; a direct
  `-OutDir` there would overwrite the default world's server.log).
- Rally spots: `out/botfarm/rallies-<map stem>.json`, computed on the first run.

A new world: generate it as above, check its spots (`rsf-client rallies --map … --colliders …` logs
`buildable=`), add a `WORLDS` row.

## Robustness

- Bots past `duration + 2·bots + 120 s` are killed: `bots-hung`; a nonzero exit is `bots-crashed`.
  Either is recorded (its coverage still counts: vanilla handled those calls) and not replayed.
- A replay that exits 2, crashes or passes `--replay-timeout`: `replay-failed`, with the error.
- A setup step that fails (save, marker): `setup-failed`, or `vanilla-died` when the server is gone.
- Vanilla is restarted (next `vanilla-<k>`) when tap-run has exited or the live tap.jsonl passes
  3/4 of `--tap-mb` (the mod stops writing at the cap). Three failed boots in a row end the run.
- Disk: a scenario that is `ok`, fully equal and adds no new coverage loses `tap.jsonl`,
  `rand.jsonl`, `window.sav` and the replay's `ours.jsonl`, `server.log`, `pins.json`, `report.json`
  (`kept: false`). Divergent, failed and new-coverage scenarios keep everything (~10 MB per 60 s
  scenario of 3 bots). The end state (`window.end.sav`, `replay/ours.end.sav`, `replay/idmap.json`)
  is kept only where the replay diverged.

## Outputs

`out/botfarm/` (gitignored):

| Path | What |
|---|---|
| `coverage.json` | accumulated per-entry stats across runs (format: docs/design/BOTFARM.md § coverage.json) |
| `causes.json` | cause id (`kind \| target \| reason`) → runs that hit it, for novelty |
| `hierarchy-<build>.json` | class → base class, from `rsre xref <build> subclasses BaseNetworkable` and `EntityComponentBase` (cached; without rsre an RPC id declared by several classes stays `?`) |
| `<run>/report.md`, `summary.json` | the report (below); summary.json has the same numbers and every cause |
| `<run>/s<n>/scenario.json` | status, window, bots outcome, per-entry stats, new entries, replay summary (totals, connections, causes with an example action) |
| `<run>/s<n>/` | `tap.jsonl`, `rand.jsonl`, `coverage.jsonl` (the window's slices), `window.sav`, `window.end.sav`, `gaps.json`, `bots/` (bot.log, bot.jsonl), `replay/` (report.txt/json, ours.jsonl, server.log, pins.json, ours.end.sav, idmap.json), `replay.log` |
| `<run>/vanilla-<k>/` | tap-run's server.log and coverage copy, the world `.map`; `vanilla-<k>.log` = tap-run's output |

**Coverage mapping** (`surface.rs`): an RPC coverage line names the target's runtime class; its
entry is the first class up the base chain that declares that RPC id in surface.json, else the
only declarer of the id, else an off-surface `?Type.name` key. Console lines map by full name.
Message entries count client→server packet types in the window's tap. **Verified** (`replay.rs`):
each coverage line is matched to the replayed action of the same connection with the same label
(`rpc <name>`, or `ConsoleCommand`) whose vanilla time (`start + window[0] + vanilla_t` from
report.json) is nearest, within 0.5 s; equal responses = verified, different = diverged. Lines
before FinishLoading or on unmapped targets stay unmatched. Message entries are never verified.

**Throughput** (`throughput.rs`; report.md § Throughput, summary.json `throughput`, per scenario
`scenario.json` `phases`/`bots_total`/`bot_actions`): wall seconds by phase (boot — charged to the
scenario after it —, save, play, capture = markers + flush + slices, replay), bot actions (bot.jsonl
`rpc`/`console`/`invalid_*` lines) per bot-second of play, verified coverage lines and new entries
per wall minute. Wall = first scenario start (its boot included) to last replay landing
(`scenario.json` `started`/`ended`); phases overlap across lanes and the pipeline, so their sum is
shown beside it. Watch these for regressions.

**report.md**: scenario table; throughput; coverage (entries exercised / accepted / verified, this run and all
runs, per section and per declaring type); divergences by cause (report.json causes merged across
scenarios, score = count × 1 / (1 + earlier runs with the cause), top 40, each with a link to an
example scenario's `report.txt` and action `conn #n label @t`); regression candidates = sessions
replayed fully equal (no differing action, correction or kick) in scenarios that added coverage,
whose captures are kept; failed scenarios.

## Comparing runs (`archive.rs`, `triage_vs.rs`)

Rationale: research/divergence-tooling.md § 3.

- **Binary archive.** `replay --build-info` prints `{commit, dirty, profile}` stamped by
  tools/replay/build.rs. A run archives its clean replay binary to `out/bin/<commit>/` (`replay`,
  libsteam_api.so, `build.json`; newest 15 kept) and writes `<run>/run.json` (binary, commit, probes,
  colliders, console, moderator ids, segment); summary.json repeats the build as `replay_binary`.
  After pushing a merged master: `botfarm archive` (build first). A binary from before the stamp:
  `botfarm archive --exe <path> --commit <sha>`. A dirty build is recorded but not archived.
- **`botfarm triage <run> --vs <prev>`** (under the gate lock): each scenario with the same template
  and seed in both runs (`--only` to narrow) is replayed with prev's binary (`run.json`, else
  `--vs-bin`) into `s<n>/replay-<commit10>/` (kept as a cache; pins/ours.jsonl/server.log dropped),
  with the colliders the newest `run.json` of that binary used (`archive::colliders_for`: a
  binary from before colliders4.bin rejects its magic), else the new run's.
  Its end save is re-judged once by the current `replay statediff --report` (same differ + allow-list on every side).
  Per cause: prev = prev run, prev bin = new captures on the old binary, new = new run. vanilla Δ =
  prev bin − prev, ours Δ = new − prev bin, verdict `vanilla`/`ours`/`mixed`, largest change first →
  `<run>/triage-vs-<prev>.md` + `.json` (all causes). ~10 s per window when the machine is idle.
  `botfarm --vs-bin <commit|path>` on the run itself does those replays as each window lands,
  inside the lane's replay slot while the next window plays, so `--vs` only re-judges (hunt-13:
  147 s of --vs replays after the last window). `tools/hunt.sh N PREV` runs the whole hunt that way.
- Checked 2026-11-04, hunt-5 vs hunt-4 (`--vs-bin 0a4f08f --only 3,25,35`): `message ConsoleCommand
  missing position generic_world` 4 → 37 → 37: vanilla, the hand bisect's conclusion. Of 853
  changed causes 843 were vanilla-only; the 10 mixed were ours' fixes (genericStats, foundation
  flags: 28 → 8). Differing actions 377 → 347 (capture) → 344 (ours).

## Rebank (`botfarm rebank`, `rebank.rs`)

Rationale: research/iteration-speed.md § 3. Captures don't depend on our code, so after a merge
wave the last hunts' windows are re-measured with the new build instead of a fresh 37 m hunt:

```
task rebank -- [RUN…] [--last 3] [--jobs 2]     # builds, then runs under the gate lock
```
Each window with a tap and its own `replay/report.json` replays with this build (flags from
`run.json`, else the report's members + `--probes data/probes.auto.toml`) into
`s<n>/rebank-<commit10>/` (cached per commit; dirty build → `rebank-dirty/`, always redone). Per
run: `triage-rebank-<c>.md` (the usual triage) and `triage-rebank-<c>-vs-own.{md,json}` (`--vs`
against the run itself: prev = prev bin = the run's replays at hunt time, so every Δ is ours).
Over all runs: `out/botfarm/rebank-<c>.md` (differing actions own → new per run, causes summed).

Measured 2026-11-04 (hunt-4/5/6, 117 windows, `--jobs 2`, host load ~31 on 16 cores): replays
977 s, triage 3 s, plus 39 min queued on the gate lock. hunt-6 (replayed by 5f4009e, the
parenting merge) went 4160 → 4214 differing on a d697ccb build: the missing fix shows as ours.



Rationale and design: research/divergence-tooling.md § 1. Every K s of play a thread sends one RCON
batch `rsf.mark segend-<n>-<k>`, `server.save`, `rsf.mark seg-<n>-<k>` and copies the save to
`s<n>/seg-<k>.sav` (`s<n>/segments.json` lists the boundaries; vanilla's save hitch, 0.2–0.4 s, is
part of the capture). After the whole-window replay, `land.rs` replays each segment from its own
start save to the next boundary with its own end-state diff (docs/net/replay/SESSIONS.md § Several sessions) into
`s<n>/replay-seg/<k>/` (report.json/txt, ours.end.sav, idmap; pins/ours.jsonl/server.log dropped).
`scenario.json` `segments[]`: span, actions, differ, first divergence, first state group, the
whole replay's actions in the same span, `head_differ` (first 2 s). report.md § Segments sums them
per segment index; `botfarm report` re-reads them; `botfarm triage <run> --segments` →
`triage-seg.md` (causes per `s<n>.<k>`).

Measured 2026-11-04 (runs seg-1..3: 12 windows, `gaps,auto,mutate,siege,reach`, K = 15): the
re-sync is not clean yet, so this stays opt-in, not the hunt default.
- Segment 0 reproduces the whole replay's first 15 s (seg-1 s1: only the action at 15.03 s, whose
  replies fall past the cut, differs).
- Differ rate per window quarter, whole → segmented: 15.1 → 17.4%, 25.2 → 32.6%, 21.6 → 25.2%,
  20.7 → 23.7%. The whole replays here don't climb the way hunt-5's did (11.5 → 25.7%), and
  segments add their own: of seg-2's 331 segment-only differing actions, 92 fall in a segment's
  first 2 s, 41 in its last second (replies past the cut), the rest evenly between.
- Segment-only kinds (seg-2): `destroy(other)` extra 195 / missing 128, `forcepositiontoparentoffset(own)`
  extra 105, `destroy(held)` ±58, `update(target)` missing 51, `client_clearteam`/`client_receiveteaminfo(own)`
  extra 60. They come from the preconnected rejoin: ours' rejoined player gets a fresh network view
  and team/parent RPCs vanilla's never-disconnected client didn't, and the aligner has no roles or
  ids for entities its client learned before the segment.
- End-state diff per segment: ~250 differing entities each, mostly the standing ones
  (`lootContainer.countdownTimeRemaining`, `livestockAnimal.needs[].needTick`), present in every
  segment and in the whole window.
- RCON: segment saves exposed a web RCON fault (a new connection reset right after the previous
  one closed; a dead console then failed every later scenario: seg-2 lost 4 of 10). Connect
  retries, a Close frame, and a lane restarting vanilla after `setup-failed`: seg-3 4 of 4.

## Verified (2026-10-28, staging 26139947)

- `--stub --bots 3 --duration 40`, 3 scenarios: s1 replayed (3 conns, 3/12 actions differ, 17 new
  entries); s2/s3 `replay-failed` ("life 1: no RespawnAt snapshot", replayed since 2026-10-29 as a
  dead life, docs/net/replay/HOW-IT-WORKS.md § How it works (Session): a stub bot that died in s1
  rejoined awake as a new player; recorded and skipped).
- `rsf-client bot`, `--bots 3 --duration 60 --scenarios auto,craft,auto`, 3 scenarios, all `ok`:
  129/113/111 coverage lines, 56/117, 12/110, 42/109 actions differ, 27 new entries; 73 causes
  (top: `ConsoleCommand missing destroy pistol_revolver.entity` ×9, `… missing rpc
  client_recievelocalrelationships` ×5; AntiHack NoClip / tick-rejected and DoPlace rejections
  are our first validate reasons in many); no regression candidate (every session diverges).
  Run dir 23 MB.
- `--bots 2 --duration 30 --tap-mb 4`, stopped by `out/botfarm/STOP` after s4: vanilla restarted
  after s2 ("capture near its cap"), all 4 `ok`, causes seen in the previous run ranked at novelty
  0.5; the mod was undeployed and the stop file removed. Cumulative after these runs: 99 of 3041
  entries exercised, 76 accepted, 43 verified (rpc 53 / 30 / 28 of 638).
- Not exercised for real yet: a bot hang/crash under the engine and vanilla dying mid-run (the
  paths are the recorded statuses above).

## Throughput (2026-10-29, staging 26139947, seed 1, 5 × `auto`, `--duration 90`)

| run | bots | wall | median intent gap | bot actions | replayed actions / min | verified / min | new entries / min |
|---|---|---|---|---|---|---|---|
| `speed-before` (master 2b37adb) | 3 | 597 s | 0.98 s | 649 | 74.9 | 36.4 | 1.31 |
| `speed-after2` (`--groups 3 --bots 3`) | 9 | 617 s | 0.48 s | 2202 | 340.4 | 70.5 | 0.29 |

After: boot 47 s (8%), save 8 s (1%), play 509 s (83%), capture 23 s (4%), replay 30 s (5%; 15–17
sessions per window in ~3 s). Kit 12 commands in ~0.3 s (was ~3.6 s). The after run started from
the coverage the before run had added, so fewer gaps were left (new entries / min is not
comparable). 77% of replayed actions differ (51% before), mostly ours: the first tick after an
admin `teleportpos` is rejected (`AntiHack tick rejected (too_far)`, vanilla accepts it) and now
every long approach teleports; vanilla broadcasts `chat.add` to every bot; bears and polar bears
(vanilla AI, none in ours) kill bots at the rally spots.

## Reach (2026-10-29, staging 26139947, `--groups 3 --bots 3 --duration 90`)

Why batch-2 (24 scenarios) stopped finding surface (bot.jsonl + coverage.json): 4844 of 5882
`DoPlace` toasted "Cannot build this close to Harbor/Substation" (the rally spots predate the PRVB
bake; seed 12345 has no buildable spot at all), so `deploy_pickup`/`lock_box` failed 4763 times
("box not placed") and `duel_revive` 2036 times ("no bot to duel") — a template scenario ran its
template every step; ~390 calls went to us for classes no prefab has (`MortarEntityOld`,
`BaseAIBrain`, `Rust.Ai.Gen2.Cow`, …: all `unhandled`); and the ~520 RPCs vanilla never accepted
were on ~220 classes no entity of which ever stood near a bot, nor was their item in the kit. Console was
saturated (40 of the 49 user commands; admin ones were never run).

Now (docs/client/HEADLESS-CLIENT.md § Bots): gap groups with setup routes (wield the item, or
admin `entity.spawn` the prefab and `entid kill` it after a burst of its class's RPCs), favoured
by open entries and rotated by slice per scenario and group; admin convars queried; boxes spawned
where nothing can be built; template scenarios run their template half the time. rsf-server runs
`entity.spawn` and `entid kill`, and the replay remaps `entid`'s id (docs/net/replay/HOW-IT-WORKS.md § How it works (Id remapping)).

| run | scenarios | wall | bot actions / bot-second | verified / min | new entries / min | RPCs exercised (all runs) | accepted | console exercised |
|---|---|---|---|---|---|---|---|---|
| `batch-2` | 24 (auto + 5 templates) | 2634 s | 1.01 | 233.1 | 0.09 | 116 / 638 | 100 | 40 |
| `reach-1` | 8 (`reach,auto,reach,box_loot,reach,lock_box,reach,auto`, seed 201) | 959 s | 0.45 | 154.5 | 30.61 | 478 / 638 | 401 | 228 |

New entries per scenario 129, 87, 62, 23, 46, 33, 47, 62 (`reach` and `auto` alike: both pick reach
steps). Fewer actions per bot-second: a setup's spawn/kill lines are not counted, and bursts
approach their target first. Reach steps that failed: "nothing spawned" when the snapshot came in
after the console reply (fixed since: the step waits up to 1.2 s), and items whose held entity
never appeared (weapon mods, phones). Left unexercised: system managers (`ClanManager` 21,
`RelationshipManager` 5: global-group entities the view skips), monument/track machinery the deny
list keeps out (rentable shops, satellite computer, coaling tower, NPC talkers), proto-argument RPCs
(markers, projectile updates, firework designs) and calls whose guards need state (mounted, a sell
order, a wounded player).

## Preconditions: batch-4 (2026-10-30, staging 26139947, `--world bigmap --bots 3 --groups 3 --duration 90 --max-scenarios 16 --seed 700 --scenarios gaps,auto`)

The measuring stick after batch-3. The bots now meet the surface guards (docs/client/HEADLESS-CLIENT.md
§ Bots, `precond.rs`): owner/active-item targets only, a seat for `FromMounted`, global managers
as targets, empty protos, no wrong-class calls. All 16 `ok`; 13677 replayed actions, 4955 differ
(36%; batch-3 was 8111/14152 on 682036d); 7425 bot actions (0.53 per bot-second, batch-3 0.45).

| all runs (coverage.json) | before (105 scenarios) | after batch-4 (121) |
|---|---|---|
| RPCs exercised / accepted / verified (of 638) | 535 / 506 / 328 | 579 / 557 / 411 |
| console exercised (of 2394) | 901 | 1240 |

New: all 21 `ClanManager` and 5 `RelationshipManager` RPCs, `CommunityEntity` Drag/Drop, BasePlayer
markers / PerformanceReport / projectile update+ricochet (rejected: no projectile), the proto RPCs
(DigitalClock alarms, firework design, spray, wire tool, paste, conveyor filters), siege-weapon
reloads and `StaticInstrument` notes seated, bear trap, SAM site, recycler, well, confetti cannon,
FlameThrower, cow milking and leading. Top causes now come from them: ours sends no
`client_receiveteaminfo` (bots make teams) nor `client_receiveactionresult` (clan replies), then
the teleport tick (`AntiHack tick rejected (too_far)`), mount/dismount ForcePosition, chat.add.
Still never exercised (59): monument/event machinery (rentable shops, satellite computer, coaling
tower, excavator, lifts, gas-station lift, NPC talkers, travelling vendor, apartments, missions,
reclaim terminal, wipe laptop, trains: no track spawn), explosives (RF/dud pickups, landmine
disarm needs a second player on it), ContainerCorpse, EngineSwitch/DieselEngine (need a quarry /
excavator parent), GestureDoor, a weapon mod's zoom (needs a mod attached), `BaseMelee.CLProject`
and `BaseAIBrain.SubmitAIDesign` (no target); `LivestockAnimal.RequestAnimalStats` was called 21
times but merged as `?Cow`/`?Sheep` (the coverage mapping compared namespaced surface classes;
fixed after batch-4). Exercised, never accepted: fractional reload (only
shotguns/bolt/crossbow after a StartReload), launcher with an empty magazine, livestock loading
(a flatbed module and a led animal), and the `surface.rs` `THROWS` handlers.

## bigmap (2026-10-29, staging 26139947, `--world bigmap --bots 3 --groups 2 --duration 60`)

| run | scenarios | differ / actions | vanilla accepted (coverage `ok`) |
|---|---|---|---|
| `bigmap-smoke` | `auto` ×2 | 128/372, 87/341 | DoPlace 4/6, DoDeploy 3/3, ChangeCode 2, TryLock 3 |
| `bigmap-build` | `deploy_pickup,lock_box,box_loot` | 142/358, 110/330, 116/404 | DoPlace 39/67, DoDeploy 45/45 (17 placed, 28 toasted `error_buildpermission`), ChangeCode 17, TryLock 17 |
| `bigmap-build2` (`--groups 3 --duration 90 --seed 500`) | `deploy_pickup,lock_box,box_loot,auto` ×2 | 311/612, 327/884, 329/1073, 338/795, 191/644, 289/870, 306/954, 192/748 | |

Re-replayed on 2026-10-30 (building branch merged with master fece213): bigmap-build 118/358,
34/330, 105/404; bigmap-smoke 104/372, 63/341; bigmap-build2 290, 233, 285, 283, 156, 229, 263, 164.
`tools/botfarm-replay.sh` needs nothing per world: it passes the run's `vanilla-1/*.map`, and
colliders are per build. Fixed since the first runs: DoDeploy's `IsBuildBlockedByMonument` toast
(the 28 `error_buildpermission`), the replay mapping a code lock to another box's lock (children
now map through their parent; it was most `RPC_ChangeCode`/`TryLock` `MaxDistance(CheckParent)`
refusals), players last in `DeployVolume` overlaps; then (antihack2) `EndSleeping`'s
`ForceCastNoClip` for bots waking inside a box, and every entity prefab in the collider bake
(confetti cannons, vehicles): bigmap-build2 1861 → 1690, bigmap-build 251 → 193. Left: a box's own
Prevent_Building collider vs Harbor's trigger in either order (PhysX's overlap order).

Batch-2 on 12345 placed almost nothing (4844 of 5882 DoPlace toasted Harbor/Substation). Vanilla's
remaining DoPlace rejections: "Blocked by Wood Storage Box" (boxes re-placed on one spot), a road, a
car lift, and Harbor where a group's spot lies late in the rally list. Ours, first divergences: AntiHack NoClip against layer-8 (Deployed)
colliders at the rally spots (bots standing where a box was spawned), `RPC_ChangeCode`/`TryLock`
`MaxDistance(CheckParent)` on locks in a box's slot, DoDeploy without vanilla's
`gametip.showtoast_translated`, and a few DoPlace that ours rejects (road, box, Harbor volume) and
vanilla accepts.

## Lanes + pipeline (2026-11-03, 26139947, `--bots 3 --groups 2 --duration 60 --max-scenarios 6 --scenarios gaps,auto`)

Both runs from the same coverage.json/causes.json snapshot, same `replay` binary.

| run | wall | bot actions / bot-second | verified / min | new entries / min |
|---|---|---|---|---|
| `ab-before` (master 3e3bb8b, one vanilla) | 809 s | 0.40 | 107.5 | 5.49 |
| `ab-after` (`--vanillas 2`, pipeline, burst/settle cuts) | 442 s | 0.56 | 243.5 | 14.39 |

Bot idleness (bot.jsonl gaps): a reach burst re-walked a target 6× after a failed approach (~1.7 s
each, 109–194 `walk stopped short` per scenario); generic RPC settles ran to their 800 ms cap
(new entities streaming in anywhere kept them alive); and `walk_to` never arrived: its last step
lands an ulp short of `stand`, so every walk idled to `max_ticks`. With the arrival fix
(`ab-after2`, host at load ~60 from other sessions, two scenarios lost to a starved vanilla) the
healthy scenarios ran 0.51–1.01 actions per bot-second; stopped-short walks left are corrected (by
the server) or blocked (every heading). Siege's 3 s waits after a teleport (AntiHack cooldown) and
the 2.5 s join gap are untouched. Boot is ~2 min per lane (mod build serialized + bigmap load).
