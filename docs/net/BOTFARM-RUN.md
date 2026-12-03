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

Bot-loop findings and hard-to-reach surface: docs/net/BOTFARM-RUN-FINDINGS.md.

## Lanes and pipeline

`lane.rs`, `farm.rs`, `install.rs`: `--vanillas N` runs N vanillas side by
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
and the report row follow when it lands. Boot is ~2 min per lane (mod build serialized + bigmap load).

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
   done before the first window's `window.sav`. A window opened earlier holds
   `puzzleReset.danglingSpawnedInstances` + `smallboatpassenger` state rows that no replay of a
   `.sav` can pin (the respawns are mostly off the wire and over the probe cap); waiting on the
   puzzle invokes alone (6.4 s) left drybox loot and rolling cars/bikes differing. Bigmap: the last
   vehicles asleep 14–19 s after startup. After `end-<n>` the slices follow `rsf.flush` (the mod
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
   owners and the replay's moderators, and all G·N connections replay in the one lockstep sim.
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

`--world` (`tools/botfarm/src/world.rs`; default `bigmap`: every scenario places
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
`buildable=`), add a `WORLDS` row. `tools/botfarm-replay.sh` needs nothing per world: it passes the
run's `vanilla-1/*.map`, and colliders are per build.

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
  libsteam_api.so, `build.json`; pruned at each wave by tools/bin-prune.sh) and writes `<run>/run.json` (binary, commit, probes,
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
  inside the lane's replay slot while the next window plays, so `--vs` only re-judges.
  `tools/hunt.sh N PREV` runs the whole hunt that way.

## Rebank (`botfarm rebank`, `rebank.rs`)

Rationale: captures don't depend on our code, so after a merge
wave the last hunts' windows are re-measured with the new build instead of a fresh hunt:

```
task rebank -- [RUN…] [--last 3] [--jobs 2]     # builds, then runs under the gate lock
```
Each window with a tap and its own `replay/report.json` replays with this build (flags from
`run.json`, else the report's members + `--probes data/probes.auto.toml`) into
`s<n>/rebank-<commit10>/` (cached per commit; dirty build → `rebank-dirty/`, always redone). Per
run: `triage-rebank-<c>.md` (the usual triage) and `triage-rebank-<c>-vs-own.{md,json}` (`--vs`
against the run itself: prev = prev bin = the run's replays at hunt time, so every Δ is ours).
Over all runs: `out/botfarm/rebank-<c>.md` (differing actions own → new per run, causes summed).
Gotcha: a build missing a fix the run's hunt-time binary had shows that fix's divergences as ours.

## Segments (`--segment K`, `segments.rs`; opt-in)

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
  one closed; a dead console then failed every later scenario). Connect retries, a Close frame,
  and a lane restarting vanilla after `setup-failed` fixed it.
