# Det scenarios

The yardstick since 2026-12-08: vanilla runs in the tap's deterministic mode (docs/net/TAP.md §
Deterministic mode), ours replays it in lockstep on vanilla's frames, with no pins and no timing
inference. A scenario is **exact** when every frame matches and the end saves are equal. Its
**exact prefix** is the number of frames before the first divergence.

## Record

`tools/det-record.sh` (env: `OUT SCENARIO [BOTS FRAMES DET_SEED SAVE …]`, under
`tools/locked.sh vanilla`) runs `tools/determinism-run.sh` with the corpus settings. It records:

- the boundary end save;
- the draw census;
- the invoke list;
- the spawn log;
- the console `SCENARIO`;
- each bot's input (InputLock `record`; bots need live pacing, `FPS=32`; the recording replays
  bit-identically at full speed);
- `det-meta.json` (frames, seed, dt, owners).

Bot k is SteamID `76561190000000000 + 1000k`, an owner on both sides.

Re-running a recording, e.g. under probes: `INPUT=<store>/det-input.bin HOLDERS=<n>` replays its
input (InputLock `replay`) on n idle holder bots, n being the recording's bot count (its entry's
`moderators`). `PROBES` arm from the det start frame, `PROBE_BOOT=1` from boot, and
`RSF_PROBE_TO=<det frame>` stops them after that frame.

`tools/det-corpus.sh [name…]` records `data/det/corpus.txt` into `out/det/scen/<name>/`, skipping
names it already recorded. A bot entry runs `data/repro/<script>.txt` after a teleport to the bigmap
rally (-256, 440); `-` runs the entry's console scenario alone. The world is the bigmap (2000/2026,
build 26139947), with its navmesh cache.

Reproducibility check before trusting a recording setup: 3 runs plus `replay statediff` with an
empty allow-list (research/determinism-spike.md § Reproduce).

## Pin and run

`replay regress pin-det <det run dir> <name> --world <boot .sav> --map F [--area A] [--note T]`
copies the run (`crate::det::REQUIRED`/`OPTIONAL`) and the boot save into `out/regress/<name>/`.
It writes `data/regress/<name>.toml` with `[replay.det]` and sets `rng_canary` (every `--quick`
tier runs it).

The entry's child is `replay det run` (`tools/replay/src/det/`):

- ours boots `world.sav` with `+rsf.lockstep`, the seed, `+rsf.detinput` and `+rsf.scenario`;
- each fed message's ids go through the window replay's id map (`det/ids.rs`; vanilla's view from
  tap.jsonl, ours' from ours' sends), so a bot's input reaches its own entities once ids drift; sends
  still compare unmapped. `det-idmap.json` in the run dir lists the pairs and unresolved ids;
- it steps frames 0..=N and saves;
- it runs with `+rsf.physx 1`, since no pins place bodies;
- it runs every brain live (`regress::spawn::ai_args` + `+rsf.npc.live 1`), on `<store>/window.navmesh`:
  the boot save's `<sav>.navmesh`, the cache vanilla's det run loaded. `pin-det` copies it; a store
  without it fails the run. Exception: det-meta `"navmesh":"none"` (vanilla had no default navmesh at
  the start frame: no cache and `ai.move false` holds BootstrapBuildNavMesh; the quiet tier) pins
  `[replay.det] navmesh = "none"`, and ours runs with no `+rsf.navmesh`;
- it logs only when `RUST_LOG` is set (e.g. `RUST_LOG=warn,rsf_server::spawn_group=debug`), to the
  entry's `last-*.log`.

Ours-side det settings not mirrored yet (owner in brackets):

| setting | state |
|---|---|
| ours' AI flags (`+rsf.ai`, `+rsf.navmesh`, `+rsf.rustnative`, `+rsf.ai.live 1`, `+rsf.npc.live 1`) | not passed by `det run` config() or regress `det_command`, so no NpcBrain runs (fix-emit, via `spawn::ai_args`) |

It runs `<replay>-physx`, the same commit built with `rsf-server/physx`. `tools/det-build.sh
<checkout> <bin>` builds it, into its own target dir (`<target>/physx`, so the plain binary is never
rebuilt). merge-wave, fixgate, replay-at (archives it as `out/bin/<sha>/replay-physx`)
and ab-bytes (pins it as `<out>/bin/{a,b}-physx`) call it when `data/regress` holds det entries. A
failed physx build leaves `<bin>-physx.failed`: det entries report it as ERROR and the rest run.

## Judge

The streams, each giving its first divergent frame (ours' step = vanilla frame + 1):

- **draws**: the census against ours' randlog (`randdiff::det`);
- **spawns**: net-id takes, spawns and kills (`spawndiff`). Under `replay det run`, ours' takes also
  carry `callers`, the rsf_server fns above `take` (`determinism/spawnlog.rs`). `tools/det-phases.py
  <vanilla run> <ours run>` lists boot takes on both sides as caller runs, to place a boot-order gap;
- **sends**: per connection, every server→client message's bytes, frame and order (`det/sends.rs`).
  A same-frame swap counts as a divergence.

The end saves are compared with `statediff::strict`: vanilla's ids on both sides, no allow-list. The
exact prefix is the earliest first divergence. A boot divergence (frame -1) gives prefix 0.
report.json's `det` carries `prefix`, `frames`, `exact`, `first`, and `streams` (every stream's first).
While boot diverges it also carries `boot_takes`, the boot takes paired before the first unpaired one,
and `boot_div_id`, that take's id (`spawndiff::first::boot`), so boot work shows while the prefix is 0.
They are not gated.
Regress ratchets `min_det_prefix`: a lower prefix is worse, and `--update` raises the floor.
That is a det entry's only gate (`outcome::judge_det`): a correct upstream fix can raise state
diffs or bring a cause back as the next divergence surfaces, so those are reported, not worse.

The **start list** is judged apart from the prefix. `replay det run` dumps ours' frame-0 invoke list
(`+rsf.detinvokes`, det-invokes.txt's line format; `+rsf.detinvokes.all 1` dumps every frame for a
line-by-line diff). `det/starts.rs` then compares it with vanilla's frame 0 as multisets of
(handler, method, target type, repeat). Dues, ids and places are left out of the key.
report.json's `det.starts` has the counts and the largest gaps. A mismatch keeps `exact` false.

### Boot entries

`det-boot-<world>` is a det run of `tools/det-boot.sh frames` (BOOT_FRAMES, 32) frames on a world's
boot save (`tools/det-record.sh FRAMES=$(tools/det-boot.sh frames)`). It is judged by its start list
and that frame's end save. `ship.sh --det` A/Bs only the det-boot entry of a world whose floor (the
least `min_det_prefix` of its other entries) is under BOOT_FRAMES, and a DIFF there declares all of
that world's entries (`det-boot.sh select`/`expand`). Raise BOOT_FRAMES only together with a re-record.

### Subject

report.json's `det.subject` (`det/subject.rs`, ungated) judges only the entities the script touches:
the bot players, every RPC target in `det-input.bin`, and their spawn descendants and those
descendants' ancestors, all as vanilla ids. Ours' ids come from the whole streams' take alignment, so a
boot id shift doesn't hide a subject that agrees (an unaligned subject take pairs with ours' same-frame
same-prefab one). It carries `ids`, `prefix` (the earliest of `streams`, the spawn streams cut to the
subject: takes, parent, position, reparent, kills), and beside it, not in the prefix, `draws_proxy`,
`sends_conn` and `state_diffs`.

- **draws_proxy** is a proxy: draw records carry no entity, so it compares the per-frame sequence of
  draw sites whose type is in a subject prefab's type chain (`entities.json`, shared base types dropped),
  frames ≥ 0. A bot's BasePlayer chain also matches NPC players' draws, so it parts early.
- **sends_conn** is conn-scoped: the bot connections' Entities, EntityDestroy and RPCMessage sends. The
  records carry no entity id, so narrowing further needs a tap change. Connection ordinals are as in
  the global sends stream, so it shares that stream's connect-order divergence.
- **state_diffs** is `statediff::strict` on the subject's records only.
- **stream_shadow**: true when ours' first draw at the prefix frame starts from a Random state no
  vanilla draw of that frame had. Det runs have no `rsf.detfill`, so every unpinned draw downstream
  differs whatever the port does: the row is a shadow of the draws lag, not a lead.

`det.draws_gap` is randdiff's per-key totals as a lag: `net` (vanilla − ours draws over every key), and
the `top` key with its `top_gap`. It shows the lag shrinking wave by wave.

The quiet-world tier makes most of this unnecessary; it stays lean until a row needs more.

`replay regress det-summary [name…]` reports this binary's cached outcomes (`regress run` first):

- each entry, exact or its prefix, with its first divergence;
- that divergence matched against `det/known.rs`, the ours-side det settings not mirrored yet, each
  with its owning line;
- the total exact and prefix.

A divergence no row matches is NEW.

## Gotchas

- Det entries are host-bound: PhysX raycasts differ by CPU vendor (first divergence det-vehicle-wear f33 `drop_to_ground`, out/speed/detdisc), so they are never judged remote (tools/locked.sh, tools/ab-shard.sh), and re-recording on a new box means re-pinning.
- `<bin>-physx` must be built at `<bin>`'s commit (`physx_exe`): commit or merge first, then build both
  in one job, and check both `--build-info` before judging; else every det entry ERRORs.
- Ports: each install's det runs take their own block (game PORT, rcon +1, query +2) from `tools/det-port.sh`
  (a hash of SERVER_DIR into 29800–32749, blocks 10 apart, a bound block skipped); `PORT=` overrides. Two
  det-records on one port block: the second vanilla fails to bind and exits (tap-run says so).
- determinism-run owns `$OUT.log` (tap-run's output, beside OUT). det-record runs it in its own process group
  and kills that group on exit, so a failed det-record leaves no RustDedicated behind.
- `callers` depends on inlining (a debug=false backtrace), so byte hashes drop it (tools/wave-hashes.sh).
- The end save must be `RSF_DET_ENDSAVE=boundary`; `pin-det` refuses others. The default end save
  runs inside frame N's update, before its late work.
- tap-run recreates `OUT`, so recorders write extra files after the run.
- Det vanilla runs with `+app.port -1` (tools/tap-run.sh): Rust+ would fetch a fresh `app.serverid`
  per run over HTTP and replicate it to every client. Boot is otherwise identical across scenarios on
  one (install, map, save), apart from the wall and raw-frame fields (`t`, `rt`, `drts`, `f`, `sf`).
- Stopwatch `Elapsed*` reads 0 from boot on (DetClock), so boot's frame-budget slicing is one slice
  (World.Spawn, FileSystem_Warmup, PrefabPoolWarmup, work queues). Before that, wall-timed slices moved
  draws between sites (PuzzleReset.ResetTimer vs LocalClock.Add). Boot has no Stopwatch deadline
  wait in the rewritten assemblies; `GetTimestamp` (profiling only) stays wall-timed through boot.
  Out of scope, wall-timed by design: UnityEngine's UnitySynchronizationContext budget, Network.*, Steamworks.
- A save holding more of a population than its convar allows isn't reproducible: at load,
  `SpawnHandler.EnforceLimits` kills `FindAll`'s first N, and `FindAll` is `FindObjectsByType(SortMode.None)`,
  whose order changes between runs. Example: quiet convars on the m2 save (`modularcar.population 0`
  with cars in the save), the dropped `det-q0-io-small`. Its two runs part at f192. Record the quiet
  tier on `out/det/world-quiet`, whose save already obeys the convars.
- Calendar code sees 2026-01-01 (`PlayerInventory.IsBirthday` false, no Advent/Halloween).
- Calldiff probes don't change a det run's outcome (`PROBES=`). Wide ones (`replay calldiff gen
  --wide`) need `RSF_PROBE_MAX_MB` raised. det-record records from the start frame
  (`RSF_PROBE_FROM=start`, about 2.3 GB per scenario-minute). Boot is the same in every scenario (see
  above), so a wide boot is recorded once per (install, map, save) with `PROBE_BOOT=1` (18.6 GB; set
  `BOOT_TIMEOUT` past tap-run's 600 s). det-record refuses when free disk would drop below 150 GB plus the cap.
- `replay calldiff <det entry>` pairs frames by index (`tools/calldiff/src/det.rs`), with no moves.
