# Livestock FSM host (fix-livestock)

Round 6–7. Goal: rsf-server runs vanilla's `LivestockAnimalFSM` (rsf-ai `livestock_fsm`) per herd
animal and replaces the HerdTap pins. Default: **shadow mode** beside the pins, which drive the
bytes. Opt-in `+rsf.livestock.live 1` (9a343a982) lets the restored herd's FSMs drive it; § Live.

## The task (from the round-6 brief)

- A livestock brain host implementing `livestock_fsm::env::BaseStateEnv` (MoveToTarget, Flee,
  PlayAnimation(RM), Hurt stagger, PlayServerAdditive) and `LivestockEnv` over livestock/* (herd,
  husbandry, trust, familiarity, overgrazed, sync), plus rsf-ai's `LifeEnv`/`HerdEnv`/`TrustEnv`.
- It replaces pins `clock_ticks.herd_state` (FSMComponent.SetState), `clock_ticks.herd_flag`
  (LivestockAnimal.SetGrazing/Drinking/Sleeping/Mating/Resting/Frisky/LyingIn), likely `herd_familiar`
  (OnPlayerSensed/AddFamiliarity) and `overgraze` (OvergrazedArea.MarkOvergrazed); `herd_pose` (save
  cache) and `needs`/`dung` stay until their own ports are wired.
- Risk: livestock-herd, herd2-savepose and misc15-familiarity move; needs the FSM's Random draws as
  per-site streams (rng-census memory) and the herd's navmesh agent (unbatched MoveInternal).
- Slice plan: (1) shadow + trace, (2) reached env leaves, (3) switch the -r3 animals to the FSM once
  the trace matches; retiring the original pins is main's push. Slice 3 must walk the herd: the
  herd_state pins step livestock between marks, so a predator's DoDamage range check misses them.

## Shadow mode

- Code: crates/rsf-server/src/animal/brain/livestock/. Thread-local `SHADOW` (never a Resource: a new
  one reorders bevy iteration), reads `&World` only, drops flag/RPC writes, own navmesh, per-animal
  copy of its draws.
- Flags: `+rsf.livestock data/ai/livestock-26139947.jsonl +rsf.livestock.shadow <dir>
  +rsf.livestock.navmesh out/regress/<e>/window.navmesh +rsf.livestock.native <libRustNative.so>
  +rsf.livestock.ai data/ai/prefabs-26139947.jsonl`. Trace: `<dir>/<entry>.jsonl` (van / ours /
  unported / hit / target / arrived lines).
- Tools (out/livestock/, untracked): shadow.sh (`LIVESTOCK_DATA`, `SHADOW_EXTRA`, `--no-build`),
  score.sh (default path + `+rsf.framegrid 1`; `SCORE_E` overrides the entries), cmp.py, onoff.sh
  (one entry per call), ab.sh `<base> [b-rev]` (`AB_EXTRA` entries; control first).
- Restore: each animal's first `herd_mind` at/after the save; FSM clock from `_lastTickTime` /
  `nextRefreshTime`; owner timers raw; state names from the InitShared record. Navmesh-ready pin = the
  animal's first vanilla exit. `fsm_skip` (rand.jsonl) skips a pass. Draws come from rand.jsonl's call
  records (`ent`), since single-session pins carry no draw tags. Needs are pinned from `clocks::needs`.
- Gates compare `Time.time` as f32 with no epsilon (`Ls::nav_ready`, `Animal::started`).
- Hurt hook (livestock/hurt.rs, from combat/structure.rs for brainless entities), vanilla's order:
  NoteAttacker, SenseComponent.Hurt, `livestock_fsm::hurt` (TurnAndRun/Hurt triggers, ShouldStagger),
  then `LivestockAnimal.Hurt`'s owner side (defence.rs over a shadow `DefenceEnv`: RememberAggressor,
  AlertHerdOfDistress → mates' OnHerdMateHurt/Spook, queued and run per mate after the victim, since
  it is Hurt's last call). No RNG on that path. Mate order is ours' net id vs vanilla's
  `Query.Server.GetBrainsInSphere` (OwnEnv TODO(exact)); per-mate effects are independent.
- `lend` refreshes `lastAttackedTime` from the world each pass (`brain::host::last_attacked_of`).

## Gotchas

- Without `+rsf.livestock.ai` the shadow has no senses: the tick and hurt hook use the world's `Ai`,
  absent without `rsf.ai` (which starts the brains). Before 8b4dcc0ea no traced entry ran senses.
- Senses' team comes from data/ai/livestock-26139947.jsonl `Senses.team.*` (ai-gen2-fill, fix-truth-gaps).
  Without it every stance is Ignore, TrySetTarget fails and Flee ends the tick it starts.
- gen2.json's other sense params equal the defaults for Cow/Sheep (vision 6/30/60, cone 100/30, touch
  6, cooldowns 5, forget 30); hearingRange/fireDetectionRange have no consumer.
- ReturnToHerd's record has minSpeed 4 > dependentMaxSpeed 1: `Mathf.Clamp(int)` (min wins), rsf-unity
  `clamp_int`, not Rust `clamp`.
- livestock-herd-r4's bitten 12710/12711/12668 carry `gen2_state` clocks, not `herd_*`: not herd-tapped,
  not shadowed; that entry doesn't test the hurt path. herd2-savepose-r4 (cow 12640, 3 bites) does.
- Regress passes despite missing damage: health diffs sit in the ratcheted `max_state_diffs`, and gen2
  predators are in neither end save.

## Trace scores

Strict = same state within 0.05 s; state-only = same state. Grid = `+rsf.framegrid 1`; the default
path's frames sit up to ±16 ms off vanilla's (replay timing, not the FSM).

| grid strict / state-only | herd-r3 /114 | herd2-r3 /76 | misc15-r3 /69 | herd-r4 /89 | herd2-r4 /82 |
|---|---|---|---|---|---|
| push 3 (senses not running) | 44/65 | 62/69 | 40/51 | 81/89 | 16/25 |
| + predators (fix-npc-spawn) | 44/65 | 62/71 | 40/51 | | |
| + shadow Ai, herd fan-out | 50/74 | 65/71 | 45/51 | 86/89 | 20/27 |
| + lastAttacked, stagger, team, IsSoreAt | 50/72 | 65/72 | 45/51 | 86/89 | 20/29 |

TurnAndRun/Flee entered, ours vs vanilla (grid), latest: herd-r3 21/17, herd2-r3 3/4, herd2-r4 6/5.
Before the team data: 27/17, 7/4, 14/5.

## Live

- `live.rs`: each animal's flags, RPCs, NPCNetworking tick and pose land right after its own tick, in
  queue order; its `herd_state`/`herd_flag` pins and a seen animal's wire pins are dropped.
- Score (`out/livestock/live-score.sh`, c920066f7; state≠ pins/live, snapcount L1 pins→live, seen
  pins dropped): herd-r3 22/23, 0→21, 2 of 12; herd2-r3 22/27, 0→0, 2; misc15-r3 23/27, 0→83, 2.
  The L1 is two cows: herd-r3 12681/12682 send 26/25 vs vanilla's 15, misc15 12682 4 vs 87.
- Save cache (`livestock_save_cache`): live drops `herd_pose`. Built at boot, cleared by
  SendNetworkUpdate/InvalidateNetworkCache/a move, rebuilt at the end save. On all 4 savepose entries
  ours and vanilla clear all 12 animals. The live end poses are metres off: that's the FSM's motion,
  which the pins masked (herd-r3 12682: vanilla Charge/Headbutt, ours Flee; ours never moves it).

### Before the flip (live by default, herd pins deleted)

1. Brain-grid staleness (`livestock/mod.rs:164`): vanilla's grid moves as each animal does; ours is
   the pass's start. Grid order vs ours: env_world.rs:56, env_owner.rs:85 (net id).
2. Hurt-hook writes (`livestock/mod.rs:260`): the hook holds `&World`, so live drops Hurt's
   additive send. GrazedCells (env.rs:163) is dropped too; the replay pins the areas.
3. Output pins, one push each, scored against the pins: TickCondition/needs (`clocks/queues.rs`
   `tick_needs`) → overgraze/depleted_kill → `herd_pose` save cache.
4. NPCNetworking: InitShared claimed (c920066f7); Tick and SaveComponent blocked (§ NPCNetworking).
5. Seen (puppet) animals: branch `fix-livespawn-handover-wip` (d76fc79fe, not for merging) hands a pinned
   animal to its fresh FSM under `rsf.ai.live` + `rsf.livestock`; it skips recorded ones, which the flip
   must restore live instead (the -mt cows 12631-12636 are saved, recorded, seen).
   Unsaved in-window livestock get a fresh FSM (`livestock/fresh.rs`), but no regress entry exercises it:
   in-window livestock spawns occur only in entries without live animals. A live_animals capture with a
   console-spawned cow next to a wolf would cover it.
6. Then main retires the pins.

### Input pins kept (they stay after the flip until their sources are ported)

- RNG draws: per-animal from rand.jsonl call records (single-session pins carry no draw tags).
- Navmesh-ready time: the animal's first vanilla exit (ours has no tile-build clock).
- Budget cuts: `fsm_skip` (vanilla's RunList budget, wall-clock).
- GrazedCells at the start mark: `overgraze_cell` (a static, never saved), seeded by graze.rs.
- Predators and players: gen2 predators and player movers stay pinned (fix-npc-spawn, replay).

## NPCNetworking (rsf-ai `networking`, rsf-server `npc/networking.rs`)

- State in `NetIndex.2` by net id: a component reorders bevy archetypes (28 entries moved).
- InitShared tagged, 3/3 vectors (data/vectors/server/npc-networking, det boot). Bench fields:
  `_components.<i>` with i from truth `$componentIndex` (vanilla's `BaseEntity.Components` order).
- Tick tagged (`npc::networking::tick_component`; brain hosts read the same via
  `brain/networking.rs`). Left to claim: 3 ScientistNPC2 vectors skip (no bench brain; fix-gen2fsm).
  SenseComponent's `_agent` is a lazy cache (`Senses.agent_cached`, set by an LKP in GetEyeTransform).
- SaveComponent untagged: its vectors record neither `info.forDisk` nor the msg, so the
  npcTargetState branch is unrecorded; needs a tap SaveInfo/msg encoder. Botfarm capture
  (out/livestock/vec-bf2, local) confirms it. Wire evidence: 807 paired snapshots, look 12 bit-equal.
- Next live-brain item after the vectors: ai8-roam 26206 sends 27 vs vanilla's 112; vanilla's look
  tracks a target LKP (y 0.24→0.54 at 35–36 s, 44–52 s), ours has none.
- TODO(exact) in animal/brain/host.rs: vanilla's agent moves after the whole FSM queue.

## Round 8 tooling

- Tap `ProbeTargets.OwnerOf` resolves only `Rust.Ai.Gen2` components: `when prefab/ent` turns down
  every NPCNetworking call.
- `RSF_PROBE_MAX_MB` is per vanilla process: a warm repro stops probing past it, even after re-arming.
- Captures with an init-phase `save = true` probe and no surviving log (may have stalled vanilla
  before d15d8b8b9's save_error): command-block, deepsea-cycle, deepsea-load, fridge, heli,
  metal-detector, ovens-load, stickbones-load, supply-timers, veh-boats, veh-trains, vehicles-load,
  monument-blocker, swimming-npc. Clean logs: ovens, sam, tank, train-signal, elevator-static.

## Spawn init (handover, 2026-11-24)

- Pushed on fix-livestock: 726492caf (specials truth on `Prefabs.livestock_specials`, name packs
  copied by truth-run, Reserved9 at ServerInit). Truth installed in out/truth/26139947:
  livestockspecials.json, LivestockNames*.json (new files; restore = rm them).
- 6a0dbade9 (committed, gate `out/livestock/gate-check.sh 6a0dbade9 9bdfe9401 poptick`): pure move of
  PopulationTick's init into Sim::new. Needs 0 diff bar coverage; on a diff find the reordered query.
- Uncommitted on top (rf-livestock tree): `PopulationTick.1 = LivestockStatics` (population, names,
  languages; specials lent from Prefabs by `statics::with`), `world_env.rs` (WorldEnv for condition
  + spawn), `spawn_env.rs`, `convars.rs`, `truth/livestock_params.rs`, `init.rs` (server_init →
  syncVars into the save's base sync_vars, PackedSyncVar via `entity::sync_vars::queue`, Reserved9).
- `IsPopulationSpawn` = `Spawnable.Population != null`: SpawnHandler.Spawn sets it before `Spawn()`,
  so `spawn_group::create_in(.., Some(population))` inserts Spawnable before ServerInit (fill.rs
  place_live used to insert it after). Spawn groups leave it null; a load sets it (Spawnable.Load).
- Player languages: LivestockLocaleWeights.Count walks `BasePlayer.activePlayerList` (connected,
  no sleepers), skipping `net?.connection == null`; `ValidateServerLanguage(connection.language)`,
  not a listed locale → house. Ours: `admin::active_players` → `Player.owner` → `Connection.user`.
- Score next (vs 6a0dbade9): livestock-spawninit (13 sites, randdiff: sites consumed as pins) and
  sja2-flamepin-s10 34091 (syncVars 47 bytes "Nadine" genes 0x0d156f79, PackedSyncVar 0x24 at +38 ms,
  first snapshot 137 bytes).
- TODO(exact) list:
  - dung/age timers' Fire (`spawn_env.rs` timers only recorded); spawned save's livestockAnimal record.
  - DoServerDestroy's LeavePopulation/ForgetSpecial.
  - ApplyGenes' `Range(0, 15)` tie branch: the capture can't tell it apart.
  - rsf-ai Params not in truth stay behind `+rsf.livestock`.
  - navtiles live mode (keeps only post-"Save" changes now) for 12681/12682 (seq 38443/38450).
- Round-9 capture: the tap's `spawn` record logs `Spawnable.Population`, then livestock-spawninit is
  recaptured. No snapshot has it (BaseEntity.cs:4935 `if (info.forDisk && _spawnable) Save`), so a
  pinned LIVE animal gets population 0 (pin_spawn.rs TODO(exact)): no TryGrantSpecial, and the 6
  specials' extra RollMarker/name draws shift the untagged sites (7 sheep syncVars differ).
- ServerInit runs in `rand::with_scope(uid)`: the recording tags its own draws with the animal.
- Late unordered puppet step (animal/puppet.rs `deliver`): vanilla sends it in the spawn frame, ours
  60–120 ms later, after the spawn's PackedSyncVar flush invalidated the cache (vanilla's
  ShouldInvalidateCache 0–6), so it goes ordered: combat4-hurtparent-s16 cow 34384 (23.166 vs
  23.224), sja3-npcshots-s25 calf 35349 (9.451 vs 9.571). L1 tally of 41d8d03b3: 38 better, 62
  equal, these 2 worse (scratchpad livestock/l1all.sh).

## Round 9 (2026-11-24, from 23385e883)

- Navtiles (2c05e72b7 + 800088ffc): `+rsf.livestock.navtiles <probe.jsonl>` (livestock/navtiles.rs,
  rsf-nav `replay::clocked_landings`). Each default AddTile/FailTile directly under a clocked
  `BackgroundTileBuilder.TickOnMainThread` takes that tick's `clk[0]` (Time.time); those with
  tt > the save's Time.time land on the host's navmesh before the FSM pass (ServerMgr.cs:1243
  RustNavigation.Tick before :1283 RunList; RustNavmesh.cs:901 BeginSave builds the payload on the
  main thread, so the file holds every earlier landing). Only livestock-herd-navtiles has records
  (6845 after the save; herd-r3's probe has none). Live on/off (out/livestock/navtiles/, scratchpad
  livestock/navtiles-onoff.sh): sheep 12682 end pos.y = vanilla's 0x408e3469 (off 0x408e3468), state≠
  52 → 51, snapshot L1 0 → 0; both sheep only Rest in that window (traces 3/3 equal), so motion
  is untested there. Default bytes: ab-bytes 23385e883 → 2c05e72b7, 1966 same, 0 DIFF.
  Door-flag writes (SetDoorPolyFlags*) aren't under the tick: not landed (TODO).
- Late puppet step (task 2), traced: not puppet.rs. sja3-npcshots-s25 calf 35349 is an
  `entity.spawn CalfMale` ConsoleCommand (tap in-record f 262531, tt 829.30267). Vanilla, one frame:
  Net.sv.Cycle runs the command (spawn's ordered sends 439.29881), then BasePlayer.ServerCycle's
  SendEntityUpdates flushes conns 663/364 with the calf unordered from the spawn's cache (439.2993),
  then spoil/needs and the FSM's herd_state (rand.jsonl, same tt). Ours (free clock) flushed 663 at
  9.446, spawned at 9.449 in a later step, so the calf waits in 663's SnapshotQueue to its next
  update (9.571), after the PackedSyncVar flush invalidated the cache → ordered. The pinned cached
  step only poses (queued-pose; PuppetSends counters equal A/B). combat4-hurtparent-s16 cow 34384 is
  the same shape (conn 344: ours spawn 23.164, flush 23.170 without it, send 23.224). Cause: a
  packet and a pinned update frame of one vanilla frame land in different free-clock steps
  (SESSIONS.md § Frame grid)? No: under `RSF_REGRESS_FRAME_GRID=1` (out/livestock/grid-late/, binary
  2c05e72b7) both stay late (34384 conn 344 23.224, 35349 conn 663 9.574), and ours' 663 flush
  stamps straddle the spawn (35002/35348/34515 at 9.446, spawn 9.450, 26468… at 9.450). Next: one
  run with `+rsf.trace` on `send_entity_updates`, `Subscriber::queue` and the spawn command, to get
  ours' in-frame order (vanilla's: command in Net.sv.Cycle before ServerCycle's flush). Unfixed.
  Traced (out/livestock/trace-late{,-grid}/trace.jsonl, out/livestock/trace-late.toml): not an
  in-frame order. Grid: 663's gather runs in step 10.0587, the spawn (OnNetworkSubscribersEnter ×3,
  BaseNetworkable.Spawn 35349) in the next, 10.0626, whose SendEntityUpdates gathers nobody. Default:
  same, 10.0594 vs 10.0626. So ours puts 663's update one vanilla frame early. sja3's pins have no
  `update_frames_by_user` (capture predates GatherClockTap `gather`), only `update_phases_by_user`,
  so `admission::grid_after` models the frame from a phase: the exact input is missing. Fix = a
  recapture with the gather clock (admission's line), not puppet.rs.
- Task 4 committed d7aa105a9 (+ merge b9480f37b of 992fcfbf1's master, trailer commit 5d41db393).
  A/B b9c698aee → d7aa105a9, all entries: 1626 same, 222 DIFF, but only coverage.json (222) and
  det-spawns.jsonl (109: kill `site` kill.rs:63 → :62, the added line). No bytes moved: no entry's
  window grants a special or reads population. New `livestock/lifecycle.rs`. `on_load` (called
  first in `livestock::load`) = ServerInit's JoinPopulation (LivestockAnimal.cs:4017, runs on load
  too; ours' `init::server_init` returns on LoadingSave) + AutoLoadSyncVars → OnSyncVar_AnimalName
  (cs:5143, fromAutoSave old=null) → RememberSpecial (cs:3534). `on_destroy` (entity/kill.rs
  `destroy`, beside the on_kill hooks) = DoServerDestroy cs:4046: LeavePopulation, ForgetSpecial
  (name read with a throwaway Specials so the read doesn't re-register). Both go through rsf-ai's
  ported `auto_load`/`join_population`/`leave_population`/`forget_special` over WorldEnv (+ a
  `LivestockSyncEnv` impl and a NetReader `SyncRead`). TODO(exact) left: ReleaseLeaderSpeed,
  NeedsQueue.Remove. Next: cargo check, then a behaviour A/B on every entry (loaded specials now
  enter `living`, which can move TryGrantSpecial draws in in-window spawns: trace each changed entry).
- Item 6 (livestock-spawninit r4, binary 5d41db393 = out/livestock/binN/replay-5d41db393, run
  out/livestock/spawninit-run, script scratchpad livestock/spawnsnap.py): PASS 4/49 differ, 304 state≠.
  Vanilla: 29 ServerInits at 40.77 from `spawn.fill_populations` (ours logs "not handled"; the pins
  place the spawns). Specials (PickSpecial): 28116, 28117, 28118, 28119, 28122, 28132.
  - Exact (first snapshot's syncVars msg.2.7 byte-equal): 28116–28119 (4 specials) and 28120.
    What still differs on them: msg.2.4 (vanilla f32 0x426585f8 on all, ours per-animal) and on
    28119 msg.198.1.1 by 2 ulps.
  - 12 of the 29 never spawn in ours: 28121–23, 28132–34, 28137–42 (specials 28122, 28132 among
    them). The tap has their spawn records (pop 1267912727) but no snapshot reached a client, so
    the pins have no position and `pinned` places 26/26 (17 sheep).
  - Ours' livestock draws are pinned by per-site call index (randlog `gen:pin`, `call`), so from the
    6th ServerInit (vanilla's 28121, unplaced) on, every later animal takes another animal's calls:
    28124–31, 28135, 28136 differ in name and genes (msg.2.7), flags (msg.2.3 bit 0x4000), and
    msg.198 field 2. randdiff first livestock parting: ServerInit call 5 at +40.779 s.
    LivestockAnimal.ApplyGenes "0 ours" is attribution only (vanilla's records nest RollMarker under
    it; RollMarker counts agree 70 = 29·2 + 6·2 vs ours 42 = 17·2 + 4·2).
  - Fix options (not done): (a) tag the ServerInit-scope draws by animal: vanilla's depth-0 records
    carry `ent`, their depth-1 children (RollAllele, RollAnimalName, …) don't, but nest under one;
    tools/replay `draws::tags_for_life` is multi-session only. (b) port SpawnHandler.FillPopulations
    (positions come from its own draws, so the 12 unseen would be placed exactly too). (a) is the
    smaller step.
  - Decided (coordinator): (b), in this line: port SpawnHandler.FillPopulations and the
    `spawn.fill_populations` console command (out/decomp SpawnHandler.cs; quote the population
    loop and its draw sites, check `task port:queue -- SpawnHandler.FillPopulations` and randdiff).
    It is a behaviour push with per-entry L1. (a) stays a tooling option.
  - msg.2.4 = `BaseEntity.time` (rsf-proto base_entity.rs). Vanilla 57.38 on all 29: they spawn in
    one frame (the command's). Ours places the pins over 3 steps (40.81/40.83/40.84 server.log), so
    each animal gets its own time. (b) runs them all in the command's frame, which fixes this too.
- Tasks 3 + 5 plan (not started; context ran out): vanilla LivestockAnimal.cs InitDung 1658
  (timer id 4, onElapsed DropDung 1692: !IsDead → CanDung? SpawnDung; StartDungTimer), StartAgeTimer
  1375 (id 1, onStarted DecayStarted = true 1388, onElapsed OnAgeTimerElapsed 1393 → AdvanceAgeStage),
  Save 4062 (`timers.Save(…, cachedTime)` = PersistentTimerSet.Save, ported in
  clocks/persistent_timer_port.rs, unwired). State home: the spawned entity's `Restored` proto (no
  new component): write `livestockAnimal.timers` at ServerInit from `Outputs.timers` as start
  stamps, Save computes RemainingFrom. Fire: `Invoke::Livestock(Timer::{Dung,Age})` beside
  `Timer::EnableMilking` (livestock/mod.rs `run_timer`). SpawnDung / AdvanceAgeStage are unported:
  port them or TODO(exact) at the fire. Proof: the capture agent's age-up entry (coordinator), no
  window fires one now (dung ≥ 480 s, age ≥ 3600 s).
- Then: item 6 when 992fcfbf1 lands (watch running); timers (3) + save record (5) ported
  faithfully, pinned, proof from the capture agent's age-up entry (coordinator).

## Round 10 (2026-11-24, item 1: FillPopulations)

- r4 can't give an exact fill: rand.jsonl records no fill draw; 53779 unrecorded draws between the
  last tree ServerInit and sheep 28116, and the command's frame spawns 3172 entities (uids
  24945–28176, tap `spawn` records). Sheep.Population cluster 2–6: between sheep ServerInits vanilla
  draws 7 (same cluster), +10 per new cluster (SampleNode + Range), +4 per failed Sample try; the
  first cluster's node/size precede every anchor. Script: scratchpad livestock/gaps.py.
- Recapture r5 (coordinator: mine): scratchpad livestock/lsspawn5.sh (clone
  /srv/agents/work/rust-builds/26139947-livestock, port 29720, tap out/recapture/tap-bin,
  `RSF_TAP_RAND_SITES=DensitySpawnPopulation.SubFill`) → out/botfarm/livestock-lsspawn/r1. 53 SubFill
  calls (depth 0): 44 in the command's frame (41.669–42.082), 9 from later SpawnTick frames.
  ServerInit keeps `ent` at depth 1 (26: 24 fill sheep 28029–28052, console 32248, 32323).
- Code (uncommitted): `spawn.fill_populations` (admin COMMANDS) → `populate::fill_populations_command`
  → `fill::fill_all`; a pinned world without recorded SubFill returns (TODO(exact), pins place);
  non-LIVE fill spawns `claim` their pin uid like `spawn_group::create_in`.
- Pin from a private cwd out/livestock/pcwd (data reflink copy, out/* symlinked, own out/regress);
  install script out/livestock/recap/install-lsspawn-r5.sh (r4 backup beside it).
- Pushed (0ff25dd94..b57e07e46, r5 toml 6bd895498): fill calls align with vanilla's populations
  (0–43, Sheep 39) once a labelled spill keeps its call live (rand/draws.rs `generator`); each
  SubFill call's spawns take that call's recorded uids (`subfill_ids`, tools/replay draws.rs); a
  seen spawn takes its pin's prefab/pose (`claim::claim_uid`), an unseen sheep its herd FSM's
  `WaitForNavMesh` pose (`herd::spawn_pose`: ours' own cluster pose put 8 sheep in the viewer's cell,
  sent then destroyed); spawns past the recorded ones aren't placed (TODO(exact)).
- livestock-spawninit vs master: 3→2/46 differ (extra `destroy sheep` ×8 and `client_treespawned`
  gone), 65 missing → 0, state≠ 117→416 (accepted): the 25 fill sheep pair and lack the whole
  livestockAnimal save record (needs, homePosition, lineStem, nameLocale, timers = item 5), newly
  paired modular cars differ in pose/physics. randdiff: ServerInit 1→25/26 pinned (26th: a later
  SpawnTick fill), SubFill 0→44/53, RollAllele/RollMarker/Draw/InitSleep/StartDungTimer all pinned.
  All-entries A/B in the private root: only livestock-spawninit's outputs move (pins.json gains
  `subfill_ids`, coverage one more instrumented fn everywhere).
- Left: the 9 SpawnTick SubFill calls (ServerInit 26, RollAnimalName from call 6); sheep 28038's
  end group is one cell off vanilla's (herd enter_state regroups at once); 3 sheep `curious`.

## Round 10 item 3 (first snapshot, gather8-gaps-calf-s1)

- Vanilla frame 55364 (tt 22.7266): console calf 24233 spawns, Spawn's SendNetworkUpdateImmediate
  goes to conns 1, 2 (ordered, 127 B); conn 3 joins in the same frame; the gather (users 1, 2 only,
  user 0 at 55369) flushes the calf to conns 2, 3 unordered from the spawn's cache (same 127 B,
  `createdThisFrame` set). Ours sent conn 1 a second ordered copy and conns 2, 3 fresh ordered 124 B.
- Cause 1 (puppet.rs): the calf's track repeats the spawn's own immediate sends as its first two
  steps; `deliver` re-sent conn 1's and both invalidated the cache. Fix `spawn_sent`: a serialized
  step of an in-window spawn on its first snapshot's tt, to a subscriber, while ours' cache holds,
  is pose only (`spawn-pose` in the puppet deliveries line). The tt, not `creation_frame`: ours
  splits that frame into several steps (cf 1526, step 1528).
- Cause 2 (net_cache.rs/save.rs): ours' cached send re-serialized with the current clock. Vanilla's
  ToStreamForNetwork repeats the cache's bytes, so `NetCache { time, frame }` keeps the clock it
  serialized at and a cached send saves with it (`time`, `createdThisFrame`).
- Result: the calf's first snapshots match vanilla's sends (order, ordered/unordered, bytes but one
  1-ulp f32 in field 198). A/B 3c9f6f93c → 5e6fb2955, private root, 228 entries: report L1 equal on
  all 226 DIFF entries (only ours.jsonl moves); byte-equal Entities payloads vs vanilla 186371 →
  513806 (out/livestock/abwire.py; 129 entries better, 87 equal, 10 worse by 1–13). The worse ones
  are sends ours caches where vanilla serialized again (decay-vehicles-s20 uid 28979: vanilla
  ordered at every send with a new time, ours unordered): a cache-validity gap the stale clock
  now shows, unfixed.

## Round 10 item 2 (age timer, livestock-agetimer)

- `livestock/age.rs`: the age PersistentTimer (id 1) as a pending invoke (milk.rs' shape). Started by
  RefreshHusbandryClocks' leadable branch → StartAgeTimerIfIdle (rsf-ai's StartAgeTimer, per-site
  draw pinned), saved first in `timers` (InitAging registers before InitDung), loaded from disk.
- The capture runs `trustToLead 1` (data/repro/livestock-ageup.txt): trust thresholds now read the
  `Livestock.*` convars (`husbandry::trust`); the hard-coded 300 started it 14.4 s late.
- TimeUntil is stamped at the credit tick's `tt` (`invoke::schedule_from`), not ours' step clock
  (18 ulps off otherwise). Sheep 12681's saved remaining is bit-exact (310.7056); state≠ 32→27.
- A/B 14f2f058d → f0a3cf216, private root, 228 entries: only livestock-agetimer moves (L1 better,
  227 equal, 0 worse; elsewhere coverage only).

## Round 10 item 5 (a fresh spawn's record, livestock-spawninit)

- `livestock/record.rs`: ServerInit writes rsf-ai's `Livestock::save` record onto the spawn, so the
  save's passes (needs `clocks::save`, `familiarity::save`, `persist::clocks` timers) move it on as a
  loaded one's. `livestock/timers.rs`: invoke-backed PersistentTimer start/save in
  `PersistentTimerSet.Register` order (2, 3, 1, 4, 5, 6); age and dung (`livestock/dung.rs`) use it.
- `record::save`: LivestockAnimal.Save writes `livestockAnimal` only `forDisk`. Ours networked the
  loaded record all along (a loaded sheep's first snapshot 218 B → 132 B; vanilla 137 B).
- A/B 40aa00a38 → 9d8185f32, 228 entries: L1 22 better, 206 equal, 0 worse; livestock-spawninit
  state≠ 416→79 (the 25 fill sheep's records match), livestock-firstsnap-r1 103→45, -r2 110→63.
  21 ratcheted; livestock-spawninit not (shared out/regress rand.jsonl re-pinned elsewhere).
- Left on livestock-spawninit: 3 sheep's lineStem (the syncVars name gap), `curious` (not ported),
  and console spawns 32248/32323's homePosition.y (ours 3.66/3.89 = svspawn's pos, vanilla 3.99997
  for both: svspawn → CreateEntity places no snap, so the move is engine-side on instantiate;
  unverified which component).

## Round 10 item 3 (DropDung, AdvanceAgeStage)

- `dung::fire` / `age::fire` run rsf-ai's DropDung / OnAgeTimerElapsed on `lifecycle::live` (the
  loaded vars + needs, acquaintances, conditionUnsentHealth, DecayStarted as they stand), in the
  animal's rand scope. SpawnDung: `ItemManager.Create(DungItem)`, ownership `ownership.pooped` by
  name or Categorize, the 3 velocity draws + insideUnitSphere, `Item.Drop` (`drop_turned`); every
  livestock prefab's DungSpawnPoint is null in entities.json (the position is exact). An adult's
  age timer is DieOfOldAge's `Die()`.
- TODO(exact) left: `Random.rotationUniform` (native icall `get_rotationUniform_Injected`; the name
  has no rip-relative or relocation xref in UnityPlayer.so, so the registration table is reached
  indirectly; route: find it and run it with a seeded tools/unity-native oracle, as oracle_b2.c);
  LivestockCensus.RecordDung (no host census).
- GrowIntoAdult ported (livestock/grow.rs, rsf-ai transfer.rs): AdultForm from livestockspecies.json
  (truth `livestockspecies`; staged out/truth-stage/livestock-species, install
  out/livestock/install-species.sh). ReplaceWith: CreateEntity at the pose, parent, OwnerID, skinID,
  Spawn (the adult's own ServerInit draws), TransferStateTo, send, Kill. Ours has no NPC mount or
  pregnancy/breed timers, so HandOverMountTo and their CopyTo are no-ops. Test:
  livestock_timers.rs `an_infants_age_timer_grows_it_into_its_species_adult`.
  - SpeciesSaleScale ported from the same dump (stats.rs `species_sale_scale`; 1 without the file).
  - Vectors: data/vectors/server/livestock (scenario data/scenarios/livestock.txt, det vanilla on the
    m2 save): get_SaleValueScale 12, GrowIntoAdult 3, all pass. Recapture: `SYSTEM=livestock
    PROBES=data/vector-probes/server/livestock.toml VEC_OUT=data/vectors/server/livestock FRAMES=auto
    tools/locked.sh vanilla sh tools/vectors-run.sh`. The scenario tags the grown adults by net id
    (#4129-4131), which is fixed only while the scenario's spawns before them stay the same.
  - Regress sale values vs vanilla: out/livestock/salecheck.py <ab dir> out/regress (11/35 equal at
    3f2872844). The 24 unequal are capture gaps, not port gaps (2026-11-26): their sessions (hunt-2…15)
    predate the herd pins. No `herd_familiar` → ours' trust stays 0 (vanilla's senses credit it); no
    `livestock_cond` → TickCondition's health write stays pinned; no `ent`-tagged draws → an in-window
    spawn's ServerInit rolls its own IsMale/name/genes (antihack3-vineterrain-s32 uid 38444: ours male
    "Rickey" 0x029e66ab, vanilla "Marla" 0x050eb77b; the Yield gene follows). Only recap1 captures
    (gather8-*) carry all three, and all 7 of their lines match. Raising the count needs those
    sessions re-captured with the current tap.
- No regress window fires either timer: tests/server/tests/livestock_timers.rs fires them directly.

## Queued capture: SpawnTick's SubFill calls (item 1, deferred)

- livestock-lsspawn r1's SubFill calls 44–52 are SpawnHandler.SpawnTick's SpawnRepeating walk (one
  slot per frame; vanilla tt 62.88236, 62.88725, 63.13556, 63.18977, 63.22463, 63.25077, 63.28429,
  63.29601, 63.32571 by the per-frame clock rows); only call 49 spawned (10 × prefab 1244235496,
  pop 2943403063, uids 32238–32247, pins already place them). RandTap writes only calls that draw,
  so slots below a cluster leave no row: the walk's slots, start frame and each `num` are unknown.
- Recipe: as lsspawn r5 (scratchpad livestock/lsspawn5.sh) with
  `RSF_TAP_RAND_SITES=DensitySpawnPopulation.SubFill,SpawnHandler.SpawnRepeating` (each slot's
  `Random.Range` num as a call, SubFill nested at depth 1), and a RandTap change stamping those rows
  with the population (`population.name`, arg 0) and `tt` (`Time.time`). Window: the command plus
  one SpawnTick walk (`spawn.tick_populations` 60 s, or set it lower in the boot convars).
- Then: populate/tick.rs walks in pinned replays with recorded SpawnRepeating calls (its mid_frame
  gate `pinned::active`), each slot at its recorded tt, num from its call.

## Familiarity credit (live)

- SenseComponent.Tick calls `Observer.OnPlayerSensed(player, dt)` per non-NPC player in its grid
  query (rsf-ai `Sight::tick_observed`); dt = now − LastTickTime (0 first), refresh 0.2 s with a
  player near, else 1 s. The livestock host's sense tick (`defence::sense`) runs rsf-ai
  `on_player_sensed` over `DefEnv`.
- AddFamiliarity credits the host's tick copy (`Ls::fam`, loaded at `lend` from the world) so later
  TrustOf reads see it; `Ls::credits` replay on the world in `live::apply` through
  `familiarity::add_at` (CreditFamiliarity + RefreshHusbandryClocks), after the tick's flags
  (TODO(exact): vanilla credits before them). rsf-ai's `acquaintances` mirror is loaded each tick
  (before: always None, trust 0 everywhere in the host).
- `lend` runs before the sense tick (the tick reads the world through `Ls`).
- Live drops `herd_familiar` for the live ids (`familiar_recorded` latched first, so forgetting runs).
  `rsf.livestock.shadow` is optional when live (untraced).
- Vectors: data/vectors/server/livestock-familiar (scenario livestock-familiar.txt): 6 pass (#13 after
  § Timers on save).
- Gate: data/regress/gather8-mutate-live (s10's window, live). Store from
  out/livestock/install-gather8-mutate-live.sh. Its extra causes over s10: an id shift from live
  grazing's overgrazed areas (three gather hits on corpse 35462 miss); the 1 kick is s10's own.
- Open: lamb 34445 ends with no acquaintance vs vanilla's …000 at 2.16 s (§ Open's lamb splits).
- Stage B step 1 (fix-livestock-b): the live herd ticks as its own RunJob in defaultWorkQueue
  (livestock::run_job from brain::frame's queue), on `rsf.ai`'s prefabs and `rsf.navmesh`.
  gather8-mutate-live runs `+rsf.ai` without `rsf.ai.live`: `live_animals = true` unpins the
  window's wild animals and NPCs (differ 46, state≠ 424: corpse loot net ids shift, scarecrow
  sends), the wild-AI parity gap, not livestock; flip it once wild entries are neutral.
- Next: step 2, a fresh `LivestockAnimalFSM.InitShared` brain through attach for an unrecorded
  animal (owner fields from ours' livestock entity, not records' `owner.*`), and one navmesh
  (TODO(exact) in restore_all: the herd loads its own copy of `rsf.navmesh`); step 3, restore.rs
  as an overlay on that fresh brain.

### Timers on save

`persist::clocks::livestock_timers` writes the running age/dung/milk timers on every save, with or
without `LoadedAt` (before: only after a save load, so a fresh-map boot and the vector bench lost
them). The leadable age timer is scheduled on ours' clock: `start_if_idle` maps the credit's
vanilla `Time.time` through `clocks::vanilla::sim_at`; `copy_acquaintances` stamps vanilla time
like every familiarity stamp.

## Follow and CuriousFollow (lamb 34445)

- `WouldFollowOutOfCuriosity` (LivestockAnimal.cs 2106) was a constant false: the lamb rested and
  ours over-credited. Wired with `CuriousAbout` (845) and `StartCuriousFollow` (2099); State_Follow
  and State_CuriousFollow (LivestockAnimalFSM.cs 14–153, 261–317) ported in rsf-ai
  `livestock_fsm/follow.rs` (wiring the gate without them flapped).
- Inputs: `estimated_speed_2d` (entity/estimated.rs `speed_2d`), the agent's
  `raycast_between` (rsf-ai agent/path.rs). TODO(exact): `CountWalkingAbreast` answers (0, 0): the
  other brains' `IsWalkingAfter` isn't readable inside a tick.
- Transitions now match vanilla through Graze 1047.835; open splits in § Open.

## Send cadence (NetworkPositionTick)

- Every brained animal's pose goes through `animal/brain/place.rs::place`, which sets
  `transform.hasChanged` on its `item_physics::net_position::PositionTick`; the tick sends
  (`TransformChanged`: ValidBounds, group update, `SendNetworkUpdate_Position`; BaseEntity.cs
  3114–3156) at `PositionTickRate`. Started by `give_brain` / the livestock install for loaded
  animals (past the stop tail) and by `spawn_group::create` for spawned ones (fresh).
- Gotcha: place compares the agent's quat with the transform's own; the euler round trip is an ulp
  off, and counted every resting animal as moved.
- TODO(exact): under lockstep this tick runs on SimTime at the jitter's mean, not the handler's NPT
  invoke; a loaded animal's `ticksSinceStopped` at the start mark; `swim_tick`'s writes don't mark.
- Numbers (2026-11-26, vs 2d4a941d8): gather8-mutate-live lamb 5815 → 294 deliveries (132 send
  times vs vanilla's 104, gap 0.095 s); `replay sendcounts` over the 49 entries with animal rows:
  307 → 148 flagged animal rows. Regenerate: out/livestock/sendcounts-ab.sh.
- Vectors: position-tick NetworkPositionTick runs non-players through `position_net::tick`.
  BaseVehicle classes (RHIB, RidableHorse, ModularCar, MotorRowboat, Bike) skip: their
  `TransformChanged` override (lastGoodPos, lastPosition, lastNavmeshMoveTime,
  navmeshRebuildPending) is unported (routed to car-sim).

## Open

- Brain tick order (done, animal/brain/queue.rs): the two TickFSMWorkQueues as lists in the brain
  `Pass`, default then critter; give_brain appends (attach sorts a pass's new brains by net id), the
  `Networkable` remove hook swap-removes, the first fsm_skip brain is the next RunList start.
  Order now matters for content, not only line order: a Chase reads its prey's pose mid-frame
  (ai9-wolves roam dests 178 → 181/199). A live save's queue is vanilla's history: FsmQueueTap
  writes `fsm_order` (workList, currentIndex) at each SaveRestore.Save, replay pins the last before
  the start, queue.rs `seed` applies it at the first RunList (tap det A/B vs master: frames, draws,
  invokes, end save equal). No entry carries it yet: recapture pending; a booted save adds in file order. Live livestock FSMs run as defaultWorkQueue jobs
  (fix-livestock-b, `livestock::run_job`), joined at install in net id order ahead of the Gen2
  brains attach adds; only shadow mode still ticks in `livestock::frame`.
- Kick classification (pre-existing, not livestock): gather8-mutate-s10 user 76561190000000001 (ours
  conn 12) is kicked "Invalid Packet: Client Ready" where vanilla says "Packet Flooding: Client
  Ready" (s10's and -live's max_kicked 1).
- Subscribers: not a divergence (fix-subs, research/subs-handover.md). sendcounts cut vanilla's tap
  at the warped window end on wall stamps; per conn, cow 12664 (gather8-mutate-live) and cow 24893
  (livestock-firstsnap-r1) get the same counts on both sides. Lamb 34445's extra conns 10/11 are its
  walk-on (§ Follow below), not subscriptions.
- Lamb 34445 (§ Follow). Fixed: restore.rs left the SenseComponent clock at its default, so the
  first sense tick ran at the mark (dt 0) and every later one ~0.11 s early: one extra 0.2 s credit
  to user …000 at 1016.06 put TrustOf over trustToFollow a tick early (GetUp 1027.668 vs 1027.847),
  and all later splits followed. Now seeded from `herd_last`'s `sense` [nextRefreshTime,
  LastTickTime]. With it and `frame_grid` (needed: off-grid frames drift the 0.2 s refresh by a
  frame) every state entry matches through Graze 1047.834; 1031.197's extra exit is gone.
  The …001 "35 credits" were downstream: vanilla's lamb stayed near that player after 1049.1.
- Fixed, lamb 34445's locomotion: the host gave a lamb its class record's agent (`Sheep`, walk
  0.77) and gaitPenalty 0. Vanilla's Lamb.prefab walks at half the adult's speeds (gen2.json; Calf
  likewise vs Cow) and InitFrailty sets AgeGaitPenalty −1 for an infant, so Walk runs at jog 1.01
  m/s (what vanilla's sends show). restore.rs now takes the prefab's speeds (prefab.rs
  `gait_speeds`) and the penalty. Every state entry of 34445 now matches vanilla's (16 of 16), it
  ends at vanilla's (722.42, −666.37) with vanilla's acquaintance …000, and its overgrazed area
  sits where vanilla's does; state≠ 119 → 116. Accepted: RequestAnimalStats #32 now answers like
  vanilla. Not a subscription gap: vanilla's later lamb `update`s (Time.time 1099.31, wall
  +0.25 s ×3) go to both subscribed conns at once: NPCNetworking's FLAG_IS_ALERT (Reserved6) on and
  LookDirection at a target, i.e. vanilla's lamb Senses found a target while resting; ours' never
  does. Cause (traced): player 35381 teleports beside the resting lamb before 1098.67; vanilla's
  sense ticks (1098.671/.875/1099.077/.281) see it 4× and clarity passes 1 at 1099.281 (TickTargeting);
  ours' run 0.023 s earlier (1098.648 misses it), 3 sightings, clarity 0.94, then it leaves.
  The phase split was a replay frame: a joiner's handshake step at 1082.264, inside vanilla's
  1082.2524 → 1082.2659 frame (rand.jsonl `frames`), ran the whole frame, so the 0.2 s refresh due
  at 1082.2603 landed there. Fixed (fix-frames): a split step runs only the handshake
  (`Sim::split_step`); lamb credit times off vanilla's 78 → 13, alert flag and acquaintance match.
  Open: its end pose drifts 9 mm (pose sends never matched bit-exactly; base stopped on vanilla's
  spot by chance) and the credits before 1064 (1039.14–1040.36 extra, 1026.017 dt). Fsm skips match vanilla's (checked 1070–1100). Done: the needs queue's TickFrailty reaches the live brain
  (clocks → `brain::livestock_tick_frailty`; age is per prefab, so only an adult's AgeFraction moves
  it: old-age gait penalty, roam home radius). Byte-neutral on all 232 entries.
- Not an AI bug (fixed, fix-subs): "animals vanilla keeps still" (quarry-run boar 26139, livestock-firstsnap-r1
  cow 24893) came from `replay sendcounts` counting vanilla's raw tap.jsonl wall stamps over report.json's
  warped `window` (warp.rs); now warped first. Per conn both sides' counts match (cow 24893: 78/100/113).
- Late puppet step (§ Round 9): waits on the capture agent's gather-clock recapture
  (update_frames_by_user) of sja3-npcshots-s25 (calf 35349, conn 663) and combat4-hurtparent-s16
  (cow 34384, conn 344); then re-score both, no code change expected in puppet.rs.
- Net-cache gap (round 10 item 2), decay-vehicles-s20 NPC 28974 + its m92 28979: a subscription-queue
  timing gap, not cache validity; no pin (one in `puppet::step`'s queued branch changed no byte).
  Vanilla sends one ordered snapshot per puppet step (conn2 4.441, conn1 +8 ms, conn3 10.69). Ours
  (DBGPIN trace, admits None, cached false, join false on all three): conn1 gets 2 (its queue + the
  step), conn2's goes out of its queue 115 ms late, unordered from the cache conn1's send refilled,
  and conn3's queue sends a cached copy 3 ms before the step's ordered one.
  - Cause: `puppet::init` hides a puppet with no start pose in Limbo (the pin artifact, ANIMALS.md).
    Vanilla had it in its cell: conn2's subscription batch (stamps 4.4386–4.4424, ~400 entities)
    holds 28974, 28979, 31305, 31310, 31505. Ours' batch (4.4393) lacks them; the first step puts
    them in the group a frame later, subscribers-enter queues them, and conn2's next update sends
    them 121 ms late. The same ~120 ms late sends occur on frame-grid entries (deaths2-npchits-s9:
    19, build2-portal: 7; scratchpad livestock/puplate.py), whose steps carry no `tt` (0 of 4147
    / 7293). So recording frames or tt alone would not fix it.
  - Tried, not kept (branch exp-unhide, local; A/B vs 4f37d699f, 228 entries):
    (b) unseen puppets keep the save's pose: late sends drop (8→1, 19→6) but 25 entries get worse
    (+1–3 differ) and the subscription and step each send (extra sends 54→74, 309→339).
    Round 1, grid-gated, plus a count pin (a step that ours' own sends already matched is pose
    only): 6 worse, 0 better; build2-portal late 7→75, missing 122→155 (ours' earlier extras
    swallowed later steps). Round 2, the pin only on an unseen puppet's first step per conn: the
    same 6 worse (build2-portal, car2-damage, ckpt-gather-r1, deaths3-mountpickup-s33,
    frames-siege-r2, msgs-holster-s36: +1 differ each; car2-damage's is a destroy shifted across an
    action, not an extra one). Un-hiding itself moves them.
  - Open: the step stamp lands a recorded frame after vanilla's subscription batch (+3.9 ms on
    deaths2), so frame membership from stamps isn't enough. Needs vanilla's per-send frame (a tap of
    the SnapshotQueue's sends with Time.frameCount), then the step that is the subscription's send
    poses before ours' subscription.
  - The tap already records it: `sf`/`stt` on every out send since fix-tapframes. Capture with it:
    `livestock-npcsub-det` (det vanilla, one bot walking west from (-107, 407) on bigmap's beach,
    stopped by ForcePosition near (-215, 403); `data/repro/npc-subscribe.txt`). It is det-twice
    (REPRO.md § det-twice): B and C agree on pins and every per-send frame. Live repro runs never
    agree (different uids, step times). It does not hold the case: its 18 start-None puppets are
    in-window spawns (uid > the start mark's 35935). Runner out/livestock/det/detsub.sh (record A,
    replay B/C; detcmp.py compares), private copy out/livestock/det, install out/livestock/install-npcsub.sh.
  - Not captured, capped (3 walks). What the walk needs: a saved puppet (livestock, horse) whose cell is
    9+ cells from the join and comes within 8 along the walk. NPCs and Gen2 wild animals aren't
    saved, so a det run from a save has none unseen at the start. `replay sav near <sav> x z r` lists
    candidates: from the det save, sheep 12683 at (-210, 86) is 10 cells south of the sleeper. It also
    needs a dry path with no map statics (`rsf-physics probe` down rays; scratchpad hgrid.sh), because
    walk_to only steers around entities and vanilla corrects a walk into a rock (NoClip) or the sea
    floor. Tried: west along z 400 (rock near -215), east (rocks at (-80..-65, 405)), and south of
    them (blocked by entities 17 m along z 392, then corrected 46 m into the south leg). Next: a path from a probe
    grid of the whole route at 2 m, or a `walk` that follows the navmesh.
- No reached leaf is unported (TrustOf 6812ed186; TrySetTarget, PlayServerAdditive after it).
- Victim timing is frame phase. herd2-savepose-r4 cow 12640: wolf 26310's bite lands late in frame
  tt 77.60857, GetUp on the next frame 77.61795 (frames bracketed from rand.jsonl's per-frame records
  by a22f73b748b834d78). `LivestockAnimalFSM.Hurt` only calls ForceTickOnTheNextUpdate. The bite is
  `State_AnimalBite.ScheduleDamage`'s `Invoke`, and InvokeHandler runs in LateUpdate, after
  ServerMgr.Update's `FSMComponent.defaultWorkQueue.RunList`. So every invoked bite lands after
  that frame's whole FSM queue, wherever the biter sits in it. Ours lands pinned bites in
  `animal::puppet::frame`, before `animal::brain::frame`: GetUp at 77.60857. Queue order (save-record
  order at load, append on spawn/wake, swap-remove, RunList start kept unless the budget cuts) only
  matters for damage dealt inside the queue.
- Open: where a player's hit falls relative to the FSM work queue in vanilla's frame. Needs a
  player-hit capture.
- Suspected pin gaps (one pair short of vanilla), unverified. 0bef08281 (a hurt puppet's update stays
  local) left these one ordered snapshot under vanilla; snapcount conn index, uid ours = vanilla:
  combat-kill-s3 26981 #13, 28366 #13, 25715 #18, 28367 #18, 26987 #31; combat-bites-s4 28302 #1;
  deaths-npchits-s14 12640 #2; livestock-herd-r3 28880 #12. Verified on combat-kill-s3 25735 #17:
  the pins lack one of vanilla's 62 deliveries, and the removed double send had masked it.
- herd2-savepose-r3 12681's first entry (RaiseHead 20.381) is off the 0.5 s phase all 12 restore with.
  Not a queue skip, not ShouldRefreshFast, no draw before 22.08.
- Predator timing (fix-npc-spawn): 12683's hit lands at 75.20, vanilla's at 69.20.
- TickCondition runs on the pinned needs path (254b3366e, livestock/condition.rs). SetHealth and
  DieOfNeglect run by default where the start mark pins conditionUnsentHealth (fix-tapprobe's
  `livestock_cond` clock; 59b0b2b4a), else live-only. livestock-herd-cond-r11 cow 12639 is 4 ulps off
  (ours 0x439d800a, vanilla 0x439d800e); suspect the per-tick dt summation order (husbandry.rs
  TODO(exact)). The 15 entries still differing on
  breedingPaused (A/B 254b3366e), traced:
  - 8 have no recorded needs queue (captures before ClockTap's needs): clocks-s5, combat2-eats-s18,
    drops-backpack-s21, hackcrate-hackprogress, inv2-corpsepair-s3, netvis-dismountkill,
    vehicles2-horseupdate, world-paint (the one vanilla-false: it resumed, ours keeps the load's true).
  - 6 lose health in vanilla but not in ours (unreproduced hurt), so condition never falls to 0.6:
    ai11/ai12-critters, ai5-roam-warm, ai8-roam, frames-animals-r10, livestock-herd.
  - sja2-flamepin-s10 34091, an in-window spawn: our spawn template (`entity::spawn::network_template`)
    has no livestockAnimal, so its save has no needs or breedingPaused to write. Vanilla's first
    snapshot is 137 bytes, ours 84: it lacks flags Reserved9 (Sheep ShearReady) and the 47-byte
    syncVars (IsMale, AnimalName, Genes …; a PackedSyncVar of AnimalName + Genes follows 38 ms later).
- Spawn-init draws (input needed: tap hooks, consumed by the rand pins/census like the hooked
  sites). The capture records none of `LivestockAnimal.ServerInit`'s draws, so its draw-set values
  (sex, genes, name, and the age/dung/sleep timers and curiosity) aren't exact and ours doesn't send
  them. Vanilla order, site = ours' (rsf-ai) site string, `Random` call, condition:
  1. `LivestockAnimal.ServerInit`: `Range(0f, 1f) > 0.5` IsMale; Form Either, not loading, not purchased.
  2. `LivestockGenome.RollAllele` ×10: `value`, a pair per gene (Dung, Longevity, Yield, Fertility,
     Hardiness); then `LivestockGenome.RollMarker` ×2: `Range(0, 16)` (InitGenes → `Roll`).
  3. `LivestockAnimal.TryGrantSpecial`: `value < specialChance`; table non-empty, none queued,
     population spawn. On a hit: `LivestockAnimal.PickSpecial` `value × Σweight`, then `ApplyGenes`'
     2 `RollMarker` and `LivestockAnimal.ApplyGenes` `Range(0, 15)` when they tie.
  4. InitName (no name yet): `LivestockAnimal.RollAnimalName` `value < devNameChance`;
     `LivestockLocaleWeights.PickFrom` `Range(0, Σtally)` (localeNames on, Σ > 0);
     `LivestockAnimal.DrawFrom` `Range(0, pool.Length)` (pool non-empty).
  5. `LivestockAnimal.StartAgeTimer`: `Range(1 − GrowTimeVariance, 1 + …)`; IsAging.
  6. `LivestockAnimal.StartDungTimer`: `Range(1 − DungIntervalVariance, 1 + …)`; DungEnabled.
  7. `LivestockAnimal.InitSleep`: `value`.
  8. `LivestockAnimal.InitFamiliarity`: `value < curiousChance`; not loading.
- Navmesh tiles: livestock-herd-r3 sheep 12681/12682 at (-183, 4, 405) never
  move live. window.navmesh has no poly within 200 m of them (out/nav's full-map mesh does), so
  their agents bind to poly 0 (restore.rs validate line). Vanilla builds those tiles during the
  window. Input needed: the window's tile landings (`navtiles`, a `RSF_TAP_NAV=1` capture), landed
  by the livestock host's navmesh like `rsf.navtiles.replay`.
- Spawn order: `populate::fill::place` now creates, runs ServerInit, then sends (4e9580249). The
  order-sensitive part was `ItemPickup.Spawn`: its item comes after `base.Spawn()`'s send, so it moved
  out of ServerInit into `lifecycle::spawned` (f6af009b2). Left: `spawn_prefab_as`'s callers (gather
  spots, markers, throws) run no ServerInit (TODO(exact) there).
- Explained, not a wobble: the "join frame 236 vs 254" on/off diffs were my scripts. The "on" dirs
  were score.sh's `+rsf.framegrid 1` runs (the grid joins at 236), compared against default off runs.
  The old onoff.sh copied the newest run dir instead of the one its own run created; its per-entry
  "SAME" results compared off against off. onoff.sh now checks each side's own new dir and flags.
