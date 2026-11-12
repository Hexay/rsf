# AI port: verification tooling (how prior ports did it)

Recon 2026-11-12 on rf-ai (5ed37ffb). Analogs: rsf-io (electricity), rsf-farm, rsf-deploy,
turrets (`clocks/sentry/`, `autoturret/`), heli (`events/heli/`). Canonical docs:
docs/net/PROBES.md § Vectors / § World check, research/determinism-spike.md, docs/net/REPLAY.md.

## Recipe: add a vector-checked family

1. **Crate** `crates/rsf-<x>/` (engine- and server-free). Add to root `Cargo.toml` `members`;
   deps only `rsf-vectors = { path = "../rsf-vectors" }` + `serde_json` (normal dep: the `vector`
   module lives in `src/`). `[lints] workspace = true`. Layout (rsf-farm):
   - `model.rs`: state by net id (`Farm { growables, planters, time, rng, conv, queue, trace }`),
     an `Env` trait for engine leaves (raycasts, climate, splat…), `Effect`s back to the world.
   - one module per vanilla area, fns tagged `/// port: Type.Method` (doc line, no attribute
     here — `porttags lint` only scans `crates/rsf-server/src`).
   - `rng.rs`: own copy of the `UnityEngine.Random` subset (rsf-server `rand::unity` is the reference).
   - `trace.rs`: `traced(fm, env, "Type.Method", Some(id), args, |fm, env| …)` wraps each ported
     fn so it reports itself to `rsf_vectors::Trace` (`enter`/`exit`) under vanilla's name + arg names.
   - `vector/{mod,fields,calls,oracle}.rs`: the `Port` impl.
2. **Port** (`crates/rsf-vectors/src/check.rs`): `fn run(&self, v, probed) -> Option<Result<Observed,String>>`
   — `None` = fn not ported, `Some(Err(why))` = skip with reason, `Some(Ok(obs))`. Pattern
   (`crates/rsf-farm/src/vector/mod.rs`): `calls::get(&v.f)?` maps fn name → closure;
   `build(v)` from `v.pre` (nodes by `n.ty`, `pre.clk` → time via `f32_of`, `pre.rng` →
   UnityRandom, `pre.s` statics/convars); skip if `pre.nodes.len() >= 64` (probe cap);
   `fm.trace = Some(Trace::new(probed))`; run; `observe()` fills `Observed { nodes, inv, statics,
   rng, ret, calls }`. A killed entity: omit its node (vanilla's post has none).
   Optional overrides: `ignored(ty, field)` (client-only fields), `unordered_calls(f)` (HashSet
   walks), `normalize_static` / `normalize_field` (canonical forms).
   Compare rules: every field vanilla wrote must be reported equal; reported-but-unwritten must
   equal pre; statics, invokes, RNG state, ret, direct probed callee sequence (fn, ent, args, ret).
   Floats travel as u32 bit hex (`"0x3f800000"`).
3. **Oracle** for engine leaves (`crates/rsf-farm/src/vector/oracle.rs`, deploy `vector/oracle.rs`):
   `Env` answered from the record — a leaf called directly by the checked fn = its recorded
   callee's `ret` in call order; deeper = read back from the field its result was stored in.
   Anything else panics with `UNRECORDED` prefix → the test's panic hook swallows it → Skip.
   So: probe each engine leaf (navmesh sample, raycast, `Vis.Entities`, sense queries) as a plain
   arg/ret probe in the same toml, and model it as an `Env` method.
4. **Test** `crates/rsf-<x>/tests/vectors.rs` (24–37 lines, copy rsf-farm's): install panic hook
   filtering `UNRECORDED`, dir = `RSF_VECTORS_DIR` else `data/vectors`, `check::run_dir(&dir, &Port)`,
   print `rep.render()`, `assert_eq!(fail, 0)`. Truth-dependent data: load `out/truth/26139947/…`,
   print "skipped" and return if missing.
   `cargo test -p rsf-<x> --test vectors -- --nocapture` prints the table (pass/fail/skip per fn).
5. **Taskfile** `vectors:` cmds: add `'cargo test -q -j 4 -p rsf-<x> --test vectors -- --nocapture {{.CLI_ARGS}}'`
   (Taskfile.yml:158). `task vectors` = seconds, no vanilla.
   GOTCHA: `tools/fixgate.sh` tests only `-p rsf-server -p replay -p rsf-physics -p porttags`
   (`PKGS` overrides) — vector tests are not in the gate; run `task vectors` yourself.
6. **Server driver** `crates/rsf-server/src/<x>/` (farming/, io/): a `Resource` wrapping the
   crate state (`Farming(Farm)`, `IoState { io, ents: BTreeMap<u64, Entity> }`), registration at
   `ServerInit`, invokes via `entity::invoke::schedule` / lockstep `InvokeHandler`, a per-frame
   system, `on_kill`, `effects.rs` applies `Effect`s, `env.rs` implements `Env` over rsf-physics
   etc., `rpc.rs`, `save.rs`, `pins.rs`. Draws: one `const SITE: &str = "<VanillaType>"`
   through `crate::rand` (`rand::unpinned_range(world, site, …)`): under lockstep it takes the
   shared Unity stream, census-filled by key; in replays per-site SimRng streams (memory:
   per-site streams) — name sites after vanilla's census keys (e.g. `BaseAIBrain.TickMovement`).
7. **Server `/// port:` fns** need `#[crate::probe::hit]` (coverage bit for the selective gate)
   or `#[crate::probe::port(this = e, …)]` (full probe record, see PROBES.md § Ours; macro in
   `crates/rsf-port/src/lib.rs`). `target/sim/porttags lint [--fix]` (fixgate stage) fails a
   non-const port fn without one; `--fix` inserts `#[hit]`.
   GOTCHA (`porttags select`): any change in another linked workspace crate (a new rsf-ai crate
   linked by rsf-server) selects **ALL** regress entries.
8. **Docs**: `docs/server/<X>.md` with § Ported table, § Pins, § Vectors (capture command),
   § World check results with date; CLAUDE.md layout line.

## Vector capture (vanilla, deterministic)

Probe toml `data/vector-probes/<system>.toml`, `[[probe]]` keys:
- `fn` (`Type.Method`, nested `Outer+Inner`), `args`, `watch`, `ret`, `cap` (records/s; over cap
  writes `{"skip":true}`), `tags`.
- `state` = node fields (`@Base` = all encodable instance fields from runtime type up to Base;
  `*` over collections, e.g. `"inventory.itemList.*.amount"`, `"sunExposure.cachedValue"`).
- `graph` = edge paths walked BFS from `this` + entity args (entity / net id / lists), **≤ 64
  nodes** (`tools/tap/src/ProbeState.cs` MaxNodes); a static fn starts at its `statics`' entities.
- `statics` (`ConVar.Server.planttick`, `TOD_Sky.Instance.IsNight`, queues), `clock = true`
  (Time.time/realtime/frameCount), `rng = true` (Random state), `invokes = true` (pending Invoke
  names per node), `roots = ["RFManager._listeners"]` (statics joining the walk start),
  `overrides = true` (patch every subclass override, recorded `Sub.Method` — use for
  `BaseAIBrain`/state virtuals), `like = "Type.Method"` (copy keys).
- Examples: `farming.toml` (full graph + lite probes, leaves as arg/ret probes),
  `electricity.toml` (overrides, roots), `turret-target.toml` (call records only, physics fns).

Scenario `data/scenarios/<system>.txt` (`tools/tap/src/Scenario.cs`; ours `crates/rsf-server/src/scenario.rs`):
lines `<frame> <command>`, `#` comments; frame `N` or `from-to/step`; same-frame lines in file order.
Any console command (e.g. `1 ai.think false`, `1 server.planttick 1`, `1 env.time 10`) plus:
| command | syntax |
|---|---|
| `rsf.spawn` | `<tag> <prefab> <x> <z> [yaw] [dy]` (on terrain; quote paths with spaces) |
| `rsf.plant` | `<tag> <parent> <prefab> <lx> <ly> <lz>` (Spawn then SetParent) |
| `rsf.wire` | `<from> <out> <to> <in>` (IOEntity.ConnectTo) |
| `rsf.call` | `<tag> <Method> [args…]` (reflection; Vector3 `x,y,z`; Item `<tag>/<main|belt|wear>/<slot>`) |
| `rsf.set` | `<tag> <field> <value>` (entity or its components) |
| `rsf.give` | `<tag> <shortname> <amount> [slot|customer]` |
| `rsf.tag` | `<tag> <Type>` (newest live entity of a C# type) |
| `rsf.auth` | `<turret> <player tag>` |
| `rsf.dumpio` | per tag: `[rsf-tap] ent <tag> <type> <pos> <rot> <health> <eyes> <userID>` / `ent <tag> gone`, `io …`, `turret …` |
| `rsf.dumpev` | events: `[rsf-tap] ev <netid> <type> <pos> <rot> <flags> <extra>` (+ heli tokens, ScenarioHeli.cs) |
| `rsf.end` | ours only: save to `+rsf.persist`, exit |
Tags: `rsf.spawn`/`rsf.tag` names or `#<netid>`. Ours supports a subset of `rsf.set/call` members
(per scenario) — extend `scenario.rs`. No AI-specific dump exists: add `rsf.dumpai` (tap C# +
ours, same token order, floats as bits) like `ScenarioHeli.cs` ↔ `events::heli::dump`.

Capture (background it; needs ~6 GB, vanilla lock 2 slots):
```
SYSTEM=<x> [FRAMES=2600] [PROBES=data/vector-probes/<x>.toml] [VEC_OUT=data/vectors] \
  [CAP=24] [PER_SHAPE=2] [RSF_PROBE_MAX_MB=1024] [RSF_DET_RANDLOG=1] [RSF_DET_INVOKES=0-<FRAMES>] \
  tools/locked.sh vanilla sh tools/vectors-run.sh        # = task vectors:capture SYSTEM=<x>
```
- Clones `rust-builds/26139947` → `26139947-oracle` (reflink) once; port 29320; save
  `out/m2-26139947/proceduralmap.1000.12345.289.sav` (small map), dt 1/32.
- Outputs `out/vectors/<x>/`: `probe.jsonl`, `server.log` (scenario replies + dumps),
  `det.jsonl`, `det-end.sav`, `rand.jsonl`, `det-rand.jsonl` (census, with RANDLOG),
  `det-invokes.txt`, `det-done.json`; runner log `out/vectors/<x>.log`. Then
  `vectors <probe.jsonl> --out $VEC_OUT --cap N --per-shape K` writes `<Type.Method>.jsonl`
  (≤K per outcome shape, ≤N per fn). Prints failed scenario steps — read them.
- Stage new vectors: `VEC_OUT=out/vectors/<x>-vec`, check with `RSF_VECTORS_DIR=… cargo test -p rsf-<x> --test vectors`, then copy into `data/vectors/`.
- `RSF_PROBE_MAX_MB` (default 1024) truncates probe.jsonl: farming needed 8000 (324 MB kept).
- Measured (det-done `wall`, after ~50 s boot): electricity 2600 fr 123 s, farming 7000 fr
  153 s, turrets 1000 fr 226 s, turret-gun 162 s, doors 800 fr 119 s, airdrop 12000 fr 441 s
  (doc: ~8 min), heli ~9 min. Determinism alone: ~150 s per 600 s game incl. boot (~6.5×).

## Deterministic vanilla + world check (T4)

- Mode: tap `RSF_DETERMINISM=<seed>` (`tools/tap/src/DetMode.cs`): frame clock, synchronous
  navmesh builds, InvokeOrder (repeating invokes due at FNV(type/method/place)×repeat),
  SpawnOrder, RandIsolate (Buoyancy/BoatAI per-type streams). `tools/determinism-run.sh`
  env: `OUT` (req), `FRAMES` (9600), `DT`, `DET_SEED`, `SAVE`, `PASSIVE=1`, diagnostics
  `RSF_DET_RANDLOG=1` (draw census), `RSF_DET_INVOKES=f0-f1`, `RSF_DET_DUMP=1`,
  `RSF_DET_SPAWNS=<last frame>` (det-spawns.jsonl), `RSF_DET_STACK`, `RSF_DET_INPUT=record|replay:<bin>`,
  `RSF_DET_ISOLATE`. Spike table (determinism-spike.md § Systems): **AI decision layer direct for
  scientists (navmesh synchronous: identical 600 s); animals pinned (livestock/horse movement
  diverges)**. Animal AI draws vanilla has that ours lacks (idle 900 frames): `BaseAIBrain.TickMovement`
  6,093, `RefreshColliderSize` 2,359, `State_Patrol` 1,176, `HumanPathFinder`, `RustNavMeshAgent`,
  `Trans_ElapsedTimeRandomized`, `TimerAIEvent`.
- Ours on vanilla's frames: `rsf-server +rsf.auth dev +rsf.lockstep 0.03125 [+rsf.detseed 1]
  [+rsf.detfill out/vectors/<x>] [+rsf.detids] [+rsf.randlog <path>] [+rsf.scenario data/scenarios/<x>.txt
  +rsf.persist out/<x>-ours.sav]` (`crates/rsf-server/src/determinism/`). `detfill`: before each
  draw the shared stream takes vanilla's census state for the same key in the frame, so systems
  ours lacks cost nothing downstream — draw keys must match vanilla's call sites.
- Draw diff: `replay randdiff out/vectors/<x> <ours randlog.jsonl>` (vanilla needs
  `RSF_DET_INVOKES=0-<frames>`); A/B ours-vs-ours: `replay randdiff <dirA> <dirB>`.
  Spawn/net-id stream: `replay spawndiff <vanilla dir> <ours dir> [--offset 1] [--frames N]`.
  Save diff: `replay statediff <vanilla det-end.sav> <ours.sav> [--idmap F]` (idmap from both
  logs' `rsf.spawn <tag> = <id>` lines; delete a stale `+rsf.persist` file first).
- World-check harness, in-process (no server boot): `crates/rsf-server/src/tests/io_world/`
  (`mod.rs` 105, `run.rs`, `log.rs`, `check.rs`) — parses vanilla `server.log` scenario lines,
  `Harness::with_content` (truth + map physics when NPCs), `RealTimeSkew(3600)`, census →
  `rand::shared::Shared::new(1, start, draws)`, `determinism::start::StartFrame`,
  `InvokeHandler`, `census::invoke_order(dir)` (same-frame invokes in vanilla's `curList` order),
  spawns take vanilla's net ids, then each dump compared. `#[ignore]` tests run by:
  - `task io:world` (`RSF_IO_WORLD=$PWD/out/vectors/<x>/server.log`; turrets, turret-gun,
    turret-target, turret-weapons use it — exact target/ammo, aim in ulps, NPC health/death).
  - `task events:world` (`tests/event_world.rs`; `RSF_HELI_WORLD`): airdrop exact, landed poses
    25 cm; heli lines exact, gibs by count (cap3: 1841/2660 dumps, diverges at a water junkpile).
- How each port checked its world: electricity/turrets = io_world dumps; events/heli =
  event_world dumps; farming + signs/vending/racks/doors = `+rsf.scenario … rsf.end` +
  `replay statediff` (results recorded with dates in FARMING.md, DEPLOYABLES.md, BASE.md).
- For AI: write `tests/ai_world.rs` on the io_world pattern with an `rsf.dumpai` per frame block
  (pose bits, FSM state, target, health); scenario with `ai.think true`, animals spawned by
  `rsf.spawn` on the flat shore (z 90..125 small map). Navmesh-dependent movement: dump the
  decision layer exactly, poses in ulps or pinned (spike: livestock movement diverged run-to-run).

## Pins (replays)

- tools/replay builds one `life<N>-pins.json` per life (`tools/replay/src/life.rs` `life_pins`,
  multi-member `multi_pins.rs`) from the capture; rsf-server loads it with `+rsf.pins <path>`
  (`gather/pins.rs` → `SpawnPins`). Categories are **not** chosen per regress entry: all are
  emitted every replay; `replay … --pins false` turns all off. Regress entries carry only
  `[replay]` flags (marks, map, moderators) + checksums + `[expect]` ceilings.
- Animal categories: `animals` (`tools/replay/src/animals.rs` → `animal::pins`/`animal::puppet`:
  per uid `start`, `track` poses, `leaves`, `rpcs`, `bites`; `animals.eggs` from `eggs.rs`),
  `npcs` (`npcs.rs`, puppeted the same way), probe bites (`probe_bites.rs`), `npc_hits`;
  `clock_ticks` herd kinds from tap `HerdTap.cs`: `herd_state` (FSM state entry + pose),
  `herd_flag`, `herd_pose` (save cache), `herd_familiar`, overgraze (`clock_ticks.rs` → `livestock/`).
  Docs: ANIMALS.md § Pins, § Livestock table (pinned vs ported per behaviour).
- Retiring a pin when the port runs (sentry, 22f19503): port runs in its place; the generator
  stops emitting what's now simulated (`tools/replay/src/npc_hits.rs` dropped the `SENTRIES`
  prefix), consumer doc updated, new windows pinned (`turret-hostile-s7`, `turret-flap-s12`).
  Farming (a6edc916) went the other way: ported growth, kept `plant_ticks` for restored phase
  (not saved), accepted moved entries with trailers. Expect replays to need pins for anything a
  window's save doesn't carry (AI state, brain timers, navmesh path): keep `animals` as
  fallback for unseen/unported species, pin initial state, simulate decisions.
- Animal-related regress entries (`data/regress/`, 156 total): `combat-bites-s4`,
  `combat6-bites-s25`, `combat2-eats-s18` (State_EatFood), `herd2-puppetpose`, `herd2-savepose`,
  `livestock-herd` (area livestock), `misc15-familiarity`, `dropmove-eggs-s35`,
  `corpse-gather-s1`, `inv5-beartrap-s31`, `alloweditems-bait-s10`, `vehicles2-horseupdate`,
  `vehicles3-horsedecay`; ~140 others mention animals in causes/accepts.
  Quick tier: `task regress -- --quick combat` / `--quick livestock` (+ rng canaries).

## Gate

- Locks: always `tools/locked.sh build|gate|vanilla <cmd>` (re-entrant via /proc/locks;
  build 2 slots, vanilla 2 slots, gate 1). `task regress`, merge-wave lock themselves.
- `tools/fixgate.sh` (background): build `--profile sim` replay/botfarm/porttags → `porttags lint`
  → test-build → test → clippy `-D warnings` (one build-lock hold), then regress of entries
  `porttags select` picks (+ rng canaries) under the gate lock; `--cached-only` first (cache per
  binary). `FULL=1` = all entries, only full green stamps (`out/gate/stamps/`). Flags
  `--no-regress`, `--no-clippy`, trailing names = regress args. Logs `out/gate/<checkout>-<stamp>/`.
  Measured: full regress 156 entries 167–245 s at -j 6; `task gate` ~45 s warm (CLAUDE.md).
- Never `--update`. Reviewed trade: `replay regress run --accept "<reason>" <names…>` and commit
  trailer `Regress-Accept: <entry>: <reason>` per entry (re-applied by `tools/merge-wave.sh` /
  `tools/merge-verify.sh <branch>` which runs FULL fixgate on master and ratchets).
- New windows: `task regress:pin -- <run-dir> <area>-<cause> [--area A]`.
- `git merge origin/master` right before the final gate. Bisect: `tools/regress-bisect.sh <entry> <good> <bad>`.

## Live vanilla for probing (docs/net/FIX-AGENT-BRIEF.md)

`cp -a --reflink=always /srv/agents/work/rust-builds/26139947 /srv/agents/work/rust-builds/26139947-ai`,
own port 29100+20·k (check `ss -ltnu`), `free -g` first; `botfarm repro` (`task repro:up|run|down`,
~15–30 s/run) for scripted bot windows; `RSF_PROBES=<toml>` / `repro up --probes`. Vector
captures use their own `26139947-oracle` clone automatically.
