# fix-det handover

Owner: fix-det (det corpus and the yardstick, user decision 2026-12-08). Worktree /srv/agents/work/rf-det, branch
fix-det. Install clone /srv/agents/work/rust-builds/26139947-det; ports from `tools/det-port.sh` (DET.md § Gotchas).
How det works: docs/net/replay/DET.md. Overwritten each push.

## Step 1: risk check (big map, AI-heavy, 2026-12-09)

World: bigmap 2000/2026 save in out/det/world/ (own navmesh cache `<sav>.navmesh` + `.key`). Scenario
`ai.sleepwake false`, 6 animals, 4 scientists near the bot spots; bots gather+build, combat, vehicles; replays use
idle holders. 9600 frames (300 s, dt 1/32, seed 1), compared by det.jsonl per-frame state+hash, the draw census and
statediff with an empty allow-list:

| runs | draws (census) | end save | notes |
|---|---|---|---|
| scenario only, x3 | 312,230, identical | 7979/7979 equal | 600-690 s wall each; a cache-building boot equals a cache-loaded one |
| live bots (FPS 32) + 3 InputLock replays | 324,463, identical x4 | 8045/8045 equal | 38,472 packets applied; join stalls 1-3 |
| with calldiff probes (810 fns) | identical to scenario only | equal | probes don't change the run |

Probe `f` is raw Time.frameCount (boot-dependent): subtract det.jsonl `start` to align det runs.

Quiet world (1000/12345, data/det/quiet.convars, 2026-12-10): a recording re-run from its own input is identical
over 6224 frames (det.jsonl, det-rand); only the boot EnforceLimits kill lines of det-spawns.jsonl reorder.

## Det settings

What det mode changes in vanilla (tools/tap DetMode) and whether ours mirrors it under `+rsf.lockstep`. Rows not
mirrored are det/known.rs's owners. Audited 2026-12-09; "partly" rows are unaudited past what they name.

| # | det setting (tools/tap) | ours |
|---|---|---|
| 1 | frame dt 1/32 (captureDeltaTime), FixedUpdate 1/16, maximumDeltaTime >= dt | yes: `+rsf.lockstep 0.03125`, clocks/fixed.rs |
| 2 | boot clock frozen: Time.time 0 at the start frame, realtime 3600 through boot, then 3600 + f·dt | yes: determinism::lockstep_defaults, start::time |
| 3 | DateTime.Now/UtcNow = 2026-01-01T00:00:00Z + realtime, TimeEx.currentTimestamp on the same epoch | yes: LOCKSTEP_EPOCH (determinism/mod.rs); calendar sites see 2026-01-01 (Thu) |
| 3b | DateTimeOffset.UtcNow not rewritten (BuriedItems expiry, BaseMission timers, StorageMonitor, mute checks, WipeTimer) | DetMode gap |
| 4 | Stopwatch elapsed 0, realtime constant within a frame: every wall-clock budget unlimited, 34 work-queue runners and IOEntity budgets forced unlimited | partly: Gen2 FSM queue, conveyor; spoil queue (clocks/spoil_queue.rs), TreeManager (entity/trees.rs), nav tiles a frame late (npc/navbuild/queue.rs) |
| 5 | Random.InitState(seed) at load, StartServer and the start frame | yes: rand/shared.rs |
| 6 | new System.Random() = System.Random(seed + 7919 n); Guid.NewGuid from System.Random(seed·31 + 104729 n); BuriedItems.Random = System.Random(seed) | no System.Random port; respawnId from SimTime (combat/respawn.rs) |
| 7 | InvokeOrder: list sorted, repeating dues Phase(type/method/place) × repeat, nullIndex 0 | yes: determinism/start_list.rs TABLE |
| 8 | SpawnOrder: SpawnGroups sorted, spawnClock = delta + (2 Phase − 1) variance, PuzzleReset groups and FindMapEntities sorted | yes: spawn_group/tick.rs, puzzle.rs, entity/map_entities.rs |
| 9 | RandIsolate: Buoyancy, BuoyancyPoint, BoatAI per-type streams | BoatAI yes (rand/shared.rs); Buoyancy n/a |
| 10 | Gen2 RustNavigation builds synchronous (DetNavDefer), default navmesh loaded from the det cache | partly: see 4 |
| 11 | Unity navmesh (MonumentNavMesh, DungeonNavmesh, DynamicNavMesh) still async, no start wait | n/a; possible vanilla noise source |
| 12 | InputLock: recorded packets at their frame, BaseNetwork.Cycle postfix | yes: determinism/input.rs |
| 13 | Time.frameCount not normalized (AntiHack.ValidateAgainstTerrain, ItemModConsumeChance) | DetMode gap; ours pins terrain_checks |
| 14 | ours' AI flags (`+rsf.ai`, `+rsf.navmesh`, `+rsf.rustnative`, `+rsf.ai.live 1`, `+rsf.npc.live 1`) | not passed by `det run` (fix-emit) |

## State (2026-12-10)

- Corpus: data/det/corpus.txt, recordings out/det/scen/<name>. 17 truncated recordings and the 2 kicked ones were
  re-recorded complete (det-record's run-until-scripts-done, `--paced` bots); old ones in out/det/scen-trunc.
- Re-pins: 21 entries (those 19 plus det-vehicle-horse, det-build-ballista) staged in out/det/repin-root, tomls on
  fix-det (e6479db90). Main applies them with tools/regress-install.sh (MERGING.md § Regress installs) after fix-emit's AI
  flags land; ceilings are provisional until then.
- Quiet tier: data/det/quiet.convars (every convar population 0, ai.npc_enable false, ai.move false), world
  out/det/world-quiet (data/det/quiet-save.scenario.txt's end save). det-q-io-small (staged, recording
  out/det/quiet/io-small-q): prefix 0, its first rows boot/world (parent, sends, ClanManager draws, underwaterlab
  dwellings), routed by main. Hold the tier until those land, then re-record.
- Sends judge: vanilla tap records with `to:0` are skipped (on master). det-q-io-small's first sends row is then
  f530, the bot's Approved: (1) payload: vanilla's levelUrl came from a live map upload (det-record now runs vanilla
  with `server.autouploadmap false`, effective at the next re-record), version `release#168909` vs ours `rsf#…`
  (truth manifest buildInfo, own branch); (2) timing: AuthorisationRoutine's 5 steps take a frame each (fix-detauth;
  37 of 37 det joins at +5).

## Next

- Re-check det-q-io-small after the routed rows land; if its first row is IO, record the tier's scripts.
- Translate corpus scripts to the quiet world's rally (80, 30): io-small's was offset by hand
  (out/det/quiet/scripts/io-small.txt).
- Later: gaps 4/10/11 audit; sharded vector-probe recordings; cleanup of scen-v1, scen-trunc, old clones.
