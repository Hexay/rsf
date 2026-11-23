# AI (Gen2 animals) handover

Worktree convention /srv/agents/work/rf-aiN. Gen2 animal decision layer (porting-plan system 7). State, oracles,
boundary, server wiring: docs/server/AI.md; recon: research/ai/*.md. Gen1 NPCs: research/npc-handover.md.
Finished passes fix-ai5 … fix-ai10: `git log -p -- research/ai-handover.md`. Line idle since 2026-11-12.

Work comes from `task port:queue` (callees first, `--ready`); ai is first with vehicles and electricity:
`task port:queue -- ai --ready`. Hunt only for a merge-blocking regression. Branch from origin/master, keep
branches big, land in batched merge waves. Measure with `porttags progress --merges`.

## Exact pass

fix-exact-ai (2026-11-21, worktree /srv/agents/work/rf-exact-ai; playbook docs/server/EXACT-PASS.md).
Baseline ai 715 called / 401 covered / 18 verified (`out/exactai/baseline.txt`; rsf-ai/-nav/-npc have no
coverage hook until fix-exact-small's `rsf_vectors::cover::hit` lands).

- Rotation (done, eac09a44c): rsf-unity is right. ai `store_rotation` failed 26/250 MathOracle
  `transform` root.rotation writes, `look_rotation_native` 30/305 up=Y rows (24 forward ∥ up, 6 zero
  signs); both now delegate to rsf-unity (tests/rotation_cal.rs); lives.rs unchanged (22,924 ticks).
- Guards: animal/brain/guard_env.rs (`GuardEnv` over the brain host). 6c4182985 (pure): HasTarget,
  IsAfraid, TargetInSafeZone, IsHealthBelow, HasStraightPath, CanReach; byte A/B vs 836411172 on
  ai8-hunt/ai9-bears/ai12-hunt/ai10-critters identical except files that also differ between two runs
  of the same binary (below) and randlog `at` line labels. 99332a707 (vanilla): IsTargetInWater
  (visibility status), IsInWater (canSwim → IsSwimming).
- Coverage: an LLVM `-C instrument-coverage` build (rsf-ai/-nav/-npc/-server/replay; wrapper adds the
  flag per `--crate-name`, separate worktree so the build dir is its own) over the 10 ai entries found
  75 tagged unverified ai fns that run (`out/exactai/ran.txt`); 80eb84fb2 puts `rsf_vectors::cover::hit`
  on them plus the 8 routed guards (81 tags). Not reached: 290, incl. every rsf-npc port.
- Nondeterminism: fixed by fix-detai (shadow move order); byte A/Bs need no control run now.

### fix-wire-ai (2026-11-21): leaves, navready, Unity math

ai 91 → 96 verified (521 covered; porttags with the nested-name fix 2f7e20ca8). Regress 186/186 each push.
- 3598a1684 (pure): critter leaves through `animal::critter_fsm` (NoPlayerConnections TimeSince
  timer + `init_no_players`, LoudNoiseNearby, Deactivate, SetDeactivated, IsInterested); byte A/B
  identical except coverage. Swimming leaves share the type but stay unwired: no swimming NPC host.
- 8c903aaf1 (pure): IsNavmeshReady through `fsm::navready` (brain/nav_ready.rs); sci2 too since
  a592c4fc0. `BaseStateEnv` over the animal host: not done, only livestock states call it.
- 2966947ea + 45683ea2a (pure, all 186 entries byte-identical): 15 MathOracle ops (rsf-unity cal
  rows, 48/48 bit-exact) and ~20 TODO(exact) sites delegating. Unity members aren't in the rsre
  ledger: new rsf-unity fns name them in prose, not `port:` (lint fails NEW lines).
- fa026145d (behaviour, quoted in its message): SampleReachTarget DistanceXZ, steering
  NormalizeXZ/magnitude, DeadlyAttack wide locals, Vector3Ex.MagnitudeXZ. Byte-identical on the 17
  ai entries: none reaches a flipped compare (moves.rs unwired, no player bite, no livestock host).

### fix-ai-hosts (2026-11-22, worktree /srv/agents/work/rf-ai-hosts, vanilla clone k=16 port 29420)

- a592c4fc0 (pure): sci2's IsNavmeshReady through `fsm::navready` (animal/brain/nav_ready.rs
  `BoundAgent`, Humanoid; the animal host uses it too). Byte A/B vs c0d5d0d00 on ai8-herd/ai10-critters/
  ai9-bears/ai12-hunt: every file identical incl. coverage.json (control master×master identical).
  No entry runs a ScientistNPC2 brain.
- Gotcha: a window whose rand.jsonl has no Gen2 sites can't host an FSM: its draws aren't vanilla's.
  livestock-herd, herd2-savepose and misc15-familiarity record only Loot/FindSpawnPoint sites, so the
  livestock host needs re-captured windows (below), never these.
- Capture push: RandTap gains the LivestockAnimalFSM / State_Circle / State_Attack / State_PlayAnimLoop /
  Jellyfish Drift / RoamWater sites (nested types recorded `Outer+Inner.Method`, rsf-ai's site names).
  `data/vector-probes/ai-livestock.toml`: each hosted FSM's InitShared with every serialized state
  field (generated from the decompile by a scratch fields.py: SerializeField/public fields, bases
  followed, clips as `.name`/`.length`), the owner's own fields and the livestock agent params via
  `baseEntity.RestingAgent`. `ai-prefab-states` writes those records to `data/ai/livestock-26139947.jsonl`
  (Cow, Sheep, Jellyfish, SeaTurtle; never into prefabs-*.jsonl, whose classes get a BasicAnimalFsm).
- Prefab `_Name`s differ from kinds.rs's class defaults (Roam, Flee, FoodSearch, Charge,
  StompApproach, Kick, KickBehind, TurnToFace, Observe, Hurt …) and match HerdTap's pin state names:
  the host must take names from the InitShared record (kinds.rs TODO(exact)).
- New entries beside the old (retiring the old is a separate push cleared with main):
  livestock-herd-r2 (r1, herd.txt, 76 herd_state), herd2-savepose-r2 (r2, herd.txt, 65; 1 differ:
  beancan destroy effect), misc15-familiarity-r2 (r3, data/repro/familiarity.txt, 116 herd_familiar).
  Source out/botfarm/aihosts/r1-r3 (vanilla clone 26139947-aihosts, `--rally -258,440`, run probes
  re-armed to an empty toml so windows carry no InitShared records). Pass on master c0d5d0d00,
  det-twice identical. Not live_animals yet: the host push turns that on. Replaced by -r3 (below).
- HerdTap push: livestock `herd_state` gains `s0`/`target` (as gen2_state); every rsf.mark rewrites
  each animal's last one as `herd_last` (with `sense`/`fsm` phase) plus `herd_mind`
  (tools/tap HerdMindTap.cs: the LivestockAnimalFSM's instance fields, its states' and transitions'
  breadth first, shortest path each, and the owner's own leaves as `owner.*`; key `mind`, since the
  replay's records use `v`). New kinds pass through `clock_ticks` unread by ours.
- Window phase: on a fresh `up` the herd sits in WaitForNavMesh until vanilla's navmesh build ends
  (~23 s Time.time vs a first window opening ~17–22 s): re-captures are each the first run after
  their own `up` (scratch fresh-run.sh: down, up, run), so most livestock FSMs are seconds old.
- Recapture push: livestock-herd-r3 / herd2-savepose-r3 / misc15-familiarity-r3 replace the -r2s
  (out/botfarm/aihosts/r6-r8, fresh boot, HerdTap herd_last/herd_mind; 114/76 herd_state, 198
  herd_familiar; LivestockAnimalFSM sites ConsumeAtLocation, Rest, IsVeryHappy, FriskyCanter). Each
  0 differ (beancan cause gone), 23-24 state≠, det-twice identical. Originals stay until the host passes these.
- Blocker, livestock host: the env is 132 LivestockFsmEnv + 37 AnimalEnv methods over
  livestock/* plus senses, terrain splat/biome and agent moves. Not started this round. Next slice:
  shadow mode (FSM built from livestock-26139947.jsonl, `_Name`s from it, restored from herd_last +
  herd_mind, entries traced against herd_state, run-dir bytes untouched, proved by byte A/B).
- Blocker, swimming host: ServerSwim port, a predator::Kind host. Prefab data is captured
  (Jellyfish/SeaTurtle InitShared). No entry sees a swimmer outside Deactivate.

### fix-livestock (2026-11-22): livestock FSM host, shadow mode

- Shadow push (pure): animal/brain/livestock/ hosts `LivestockAnimalFSM` per herd animal beside the
  herd pins, writing nothing (thread-local state, per-animal copy of its tagged draws, own navmesh,
  flag/RPC writes dropped). On with `+rsf.livestock data/ai/livestock-26139947.jsonl
  +rsf.livestock.shadow <dir> +rsf.livestock.navmesh out/regress/<e>/window.navmesh +rsf.livestock.native
  <libRustNative.so>`; trace `<dir>/<entry>.jsonl` (van/ours/unported lines). Runner + compare:
  out/livestock/shadow.sh, cmp.py. Byte A/B vs eab451e41 on 15 ai/herd entries: all identical incl.
  coverage (control identical); shadow on vs off: identical except coverage.json.
- Restore: each animal's first `herd_mind` at/after the save (the start mark follows the save by
  ~0.5 s), FSM clock from `_lastTickTime`/`nextRefreshTime`, owner timers raw, state names from the
  InitShared record. Navmesh-ready pin = the animal's first vanilla exit. Queue: `fsm_skip` (rand.jsonl)
  skips a pass when a skip falls since the last pass (ours' frames are coarser than vanilla's).
- Gotcha: ReturnToHerd's record has minSpeed 4 > dependentMaxSpeed 1; `Agent::set_speed_ratio` panicked
  on Rust `clamp`; now rsf-unity `clamp_int` (Mathf.Clamp(int): min wins).
- Draws (push 2): single-session pins carry no draw tags (tools/replay `draws::tags_for_life` is
  multi-session only), so the shadow builds each animal's recording from rand.jsonl's call records
  (`ent`, after its mark). Needs: pinned from `clocks::needs` each pass (vanilla's recorded TickNeeds).
- Trace (strict = same state ±0.05 s / state only, of vanilla's herd_states): push 1 livestock-herd-r3
  1/53 of 114, herd2-savepose-r3 21/55 of 76, misc15-familiarity-r3 0/39 of 69; push 2 1/65, 42/62
  (4/12 animals whole), 0/48. Open causes: (1) exits one 0.5 s refresh off on the same tick phase
  (Graze ends a tick early: ConsumeAtLocation's update matches vanilla, so consuming starts a tick
  early, i.e. the agent's arrival); the WaitForNavMesh exit tick in herd-r3/misc15; (2) threat
  branches (TurnAndRun/Flee, SquareUpApproach) never taken: the shadow has no senses target; (3)
  `State_MoveToTarget` (FriskyCanter's base) unported, reached in herd-r3/misc15.
- Push 3: senses tick + target (read-only `sight::sense_read`/`target_facts_read`, cores of
  `perceive`/`target_facts`), TargetInRange/EntersRange, FriskyCanter's MoveToTarget base. Byte A/B vs
  1a7c05185: 141/141 identical incl. coverage.
- Graze one tick early (cause 1) is not arrival: ours arrives before vanilla's consume tick and the
  duration timer ends within ~5 ms of a tick. The default path's frames sit up to ±16 ms off vanilla's
  (replay timing, not the FSM): on `+rsf.framegrid 1` herd2-savepose-r3 goes 42 → 62/76 strict. The
  start/navmesh-ready gates compare `Time.time` as f32 to the recorded f32 (an f64 compare missed exact
  grid hits by ulps, shifting every entry one 0.5 s tick).
- Threat branches: TurnAndRun is only `LivestockAnimalFSM.Hurt`'s trigger. The shadow's hurt hook
  (livestock/hurt.rs, from combat/structure.rs for brainless entities) runs NoteAttacker,
  SenseComponent.Hurt, then `livestock_fsm::hurt`. Not exercised: vanilla's herds are attacked by gen2
  predators that appear mid-window (r7 26161 at tt 63.11, Attack 12683 at 68.65; r6 wolf pack
  26300–26304 at 63.56, Attack 12642 at 66.70; 26227 on 12681/12682) and never exist in ours (no
  spawn pin, no draws), so sheep 12683 ends 97.5 vs ours 150, cows 12642/12643 427.5/405 vs 450.
  Regress passes anyway: the health diffs sit in each entry's ratcheted `max_state_diffs`, and gen2
  predators are in neither end save (no "missing" entity). Not TickCondition: contentment ~0.85 is
  above conditionFullContentment 0.5 and its fall rate (max/3600 s) is too slow for the window; it is
  still unwired on the pinned path (clocks/queues.rs `tick_needs`).
- TODO: wire TickCondition on the pinned needs path (later item; rsf-ai `tick_condition` is ported).
- Slice 3 (FSM drives the -r3 animals) should walk the herd: the herd_state pins step livestock between
  marks, so a predator's DoDamage range check misses them (fix-npc-spawn's live trial).
- Open: herd2-savepose-r3 12681's first entry (RaiseHead) is at 20.381, off the 0.5 s phase all 12
  restore with (next refresh 17.559). Not a queue skip (none before 20.565), not ShouldRefreshFast (no
  player in range), no draw of its before 22.08; the rest of herd2 on the frame grid traces to the
  missing predators (12684's early ReturnToHerd exit: its mates flee in vanilla) or falls after the
  window's last frame (~82.4).
- Rescore after fix-npc-spawn + fix-truth-gaps (out/livestock/score.sh; strict/state-only, grid):
  herd2-savepose-r3 62/69 → predators 62/71 → +truth 62/71; herd-r3 44/65, misc15 40/51 unchanged.
  Predators: 12683 hit by 26161 at 75.20 → TurnAndRun (vanilla 69.20; the 6 s is the predator's
  timing). Truth: real hurt-clip length moves 12683's RaiseHead 75.70 → 76.70 (vanilla's 1.5 s gap).
- Herd fan-out (livestock/defence.rs): `LivestockAnimal.Hurt`'s owner side over a shadow `DefenceEnv`
  (rsf-ai `Livestock::hurt`): RememberAggressor, AlertHerdOfDistress → mates' OnHerdMateHurt/Spook,
  queued and run per mate after the victim (Hurt's last call). Ranked first: 18 of vanilla's 26
  -r3/-r4 TurnAndRun/Flee are not a TurnAndRun chain; `RootMotionPlayer.PlayServerAdditive` gates no
  transition (timing only). No RNG on the path. Mate order is ours' net id, vanilla's
  `Query.Server.GetBrainsInSphere` (OwnEnv TODO(exact)); per-mate effects are independent.
- Gotcha: the shadow's senses never ran before this push (push 3 included): tick and hurt hook gated on
  the world's `Ai`, absent without `rsf.ai` (which starts the brains). `+rsf.livestock.ai
  data/ai/prefabs-26139947.jsonl` gives the shadow its own (thread-local, not a Resource).
- Grid strict/state-only now: herd-r3 50/74 (was 44/65), herd2-r3 65/71 (62/71), misc15 40→45/51,
  herd-r4 81→86/89, herd2-r4 16/25 → 20/27; herd2-r4's mates flee on vanilla's tick (12639/12642
  80.7, 12643 77.7). Ours over-flees (herd-r3 26 vs 17): each Flee ends the tick it starts.
- Blocker (truth gap): `NPCTeam_Livestock`'s fields (players, attackers, attacks, fears) are in no
  record (gen2.json names the team only; prefabs.jsonl lists it inside other teams). The shadow's
  `LsPrefab` senses are `Default` (no team) → every stance Ignore → OnHerdMateHurt's TrySetTarget
  fails → State_Flee.OnStateEnter has no target → SUCCESS at once. gen2.json's other sense params
  (vision rect/cone, hearingRange, cooldowns) are not loaded either.
- -r4 entries: herd2-savepose-r4 (12640, 3 hits; vanilla 5 Flee) tests the hurt path;
  livestock-herd-r4's bitten 12710/12711/12668 carry `gen2_state` clocks, not `herd_*`, so they are
  not shadowed (no threat branches), so it does not test the hurt path.
- Wobble evidence (round 7, default-path frame wobble): shadow-on runs (shadow.sh over 3 entries,
  right after score.sh's 10 replays) joined the player at fewer frames than off, same draws:
  herd2-savepose-r3 236 vs 254 (twice), herd2-savepose-r4 220 vs 230, livestock-herd-r3 213 vs 237.
  A lone on run and per-entry on/off (onoff.sh now) were byte-identical to off. Load ~7 (loadavg
  7.09/7.18 at the time). Run dirs: out/livestock/wobble/.

### fix-truth-gaps (2026-11-22): RootMotionData truth

- livestock-26139947.jsonl now holds each RootMotionData field's `<f>.inPlaceAnimation.name/.length`
  and `<f>.<x|y|z>MotionCurve.length`/`.yRotationCurve.length` (key counts), from truth gen2.json
  (`Gen2RootMotion.cs`) via `ai-gen2-fill <gen2.json> <livestock.jsonl>`. Read with
  `LsPrefab::root_motion("<f>")`. Cow: hurt.Stand/CanterKnockdown 2.9333 s, turnAndRun
  TurnLeft/Right 1.8333, TurnAbout 2.0; sheep has no knockdowns, turns 1.3333. Curve keys (for
  `AnimationCurve.Evaluate`) stay in out/truth/26139947/gen2.json `rootMotion`.
- bodies.rs loader fixes: `kick` read `kick.Animation.length` (RootMotionData: never recorded, so
  `kick_has_animation` was always false); `canter_turn` read `turnCantering.turnLeft` (wrong case).
- ShouldStagger reads only Health/MaxHealth/StaggerRatio (StaggerRatio already recorded).
- Teams (2026-11-23): gen2.json `teams` holds all 12 NPCTeam assets (the 6 in prefabs-26139947.jsonl
  match it exactly); `ai-gen2-fill` writes the record's `Senses.team.*` (at_tick's shape) and
  `LsPrefab::of` puts it in `gen2.senses.team`. Livestock: players Attack, attackers Attack, attacks
  Bear/Wolf/BigCat/Crocodile, fears none. Jellyfish NPCTeam_Crabs, seaturtle NPCTeam_Critters.

### fix-npc-spawn (2026-11-22): unseen mid-window Gen2 spawns

- Spawner: SpawnHandler's population tick (`SpawnTick` → `SpawnRepeating` → `SpawnPopulationBase.Fill`,
  SpawnHandler.cs:323-432). In the -r3 windows (fresh boot) one burst at tt ≈63 s spawns every animal
  population in order (bear, polarbear, boar, chicken, croc, panther, snake, stag, wolf2; herd2 uids
  26158-26235). Not reproducible: the fill's draws (`SpawnDistribution` sampling, terrain filters) are no
  RandTap site, and pinned runs skip populations. Not pinned before: world pins come from the client's
  stream (440 m away) and `probe_spawns` needs probe.jsonl (empty in these windows).
- Fix (tools/replay `tap_spawns.rs`): an unseen in-window spawn gets a world pin from the tap `spawn`
  record (uid, prefab, time; rsf-net `Line::Spawn` now keeps `prefab`) plus its `gen2_state`
  `WaitForNavmesh` entry in the same call (pose). herd2 47, livestock-herd 49, misc15 40 pins. Snakes,
  sharks and Gen1 NPCs record no `gen2_state`, so they stay unpinned (no pose).
- Effect, non-live (as the -r3s run): `rand_bites` now finds the biter's species, so a victim's
  `SenseComponent.Hurt` draw lands: herd2 sheep 12683 150 → 123.75 (vanilla 97.5), livestock-herd cow
  12643 450 → 427.5 (vanilla 405); cow 12642 none (no draw). state≠ counts unchanged (23/24/23):
  the victims' health still differs, so no ratchet.
- Open: vanilla's victims took more bites than they drew `SenseComponent.Hurt` (sheep 2 bites / 1 draw,
  cow 12642 1 / 0, 12643 2 / 1). `CanTarget(initiator)` false on those hits is unexplained offline. A
  re-capture with `HitInfo.Init` probes (probe_bites pins exact bites) closes it; don't infer from
  Attack entries.
- Live trial (`RSF_REGRESS_LIVE_ANIMALS=1`): bear 26161 runs its brain from the pin (Roam to vanilla's
  destination, Chase 52.8 / Attack 53.8 vs vanilla ≈49.8 / 51.3 on the pins' clock) but its bites miss:
  the livestock victims are stepped by `herd_state` pins (no walk), so `DoDamage`'s range check fails.
  Same for the seen bear 26227 (livestock-herd: 26 state≠ > 24). Needs the livestock host.
- Other entries: only the -r3 trio has tap `spawn` records. Older captures with unpinned in-window
  Gen2 ids that attack (no prefab, so not pinnable): ai11-critters (28787, 28788, 28792), ai8-roam
  (26200, 26203, 26205, 26292), events27-halloween (29028, 29099, 29101), gather-cooldown (26245,
  26249, 28957), vehicles-samdip2 (26513). Survey scripts: scratchpad npcspawn/{unseen,orphans}.py,
  output out/npcspawn/{unseen,orphans}-all.txt.
- Byte A/B (master 7cc685408 binary vs branch, control master×master: only report/server.log):
  herd2/livestock-herd differ in pins, det-spawns, end save (the health above), randlog stamps (draws
  identical) and one scarecrow `EntityPosition` 0.6 ms earlier (pin deadlines re-split a frame);
  misc15 only pins/det-spawns. Runs: out/npcspawn/runs/{master1,master2,new1}; live trial logs out/npcspawn/live-{new,master}.log.
- Re-capture push: livestock-herd-r4 (r6) and herd2-savepose-r4 (r7) beside the -r3s, from
  out/botfarm/npcspawn (clone 26139947-npcspawn, k=22, removed), each the first run after its own `up`
  (scratchpad npcspawn/{fresh-run,hunt}.sh), `--rally -258,440`, probes `data/probes-bites.toml`
  (HitInfo.Init only). Fresh boots are random: 4 of 13 windows had a predator Attack on the herd; kept
  the herd.txt ones with landed bites (r6: wolf2 26295 → 12710/12711, 26298 → 12668, 8 hits; r7: 26310 →
  cow 12640 ×3 + its kick back). In both, every HitInfo.Init had its SenseComponent.Hurt draw.
  probe_bites pins them: no health diff left, on master's binary too (an unspawned biter still bites).
  The branch adds the biters (pins, det-spawns; herd2-r4 coverage + `BaseCombatEntity.MarkHostileFor`:
  the cow's kick now hits a spawned wolf). 57 / 24 state≠ (r6's extra are a murderer corpse's loot),
  det-twice identical. misc15 not re-captured: its -r3 bites never landed in vanilla (no health diff);
  the familiarity.txt window with attacks (r13) had 166 state≠ (bot inventory), unpinned.
- Landed in wave 80 (b33fa2985, 193/193). The -r3s stay (fix-livestock's shadow traces); main decides
  their retirement at round end.
- Open: the -r3 hurt-draw shortfall (bites without a `SenseComponent.Hurt` draw) is still unexplained;
  the -r4 windows drew on every hit, so they can't show it. Next: a probed window where it recurs
  (`HitInfo.Init` + `SenseComponent.CanTarget` ret). Older entries' unpinnable predators: list above.

### TODO(exact) triage (rsf-ai/-nav/-npc + animal brain)

- Unity math, blocked (native, no managed body to port): Matrix4x4 TRS/`.rotation` (sight 70,
  shooting 209, shoot_update 80), Quaternion.Inverse (shooting 199), AnimationCurve (root_motion);
  Burst `quaternion.AxisAngle` (batch 346) needs a Burst oracle, not MathOracle.
- .NET string formatting, log text only (13): moves 139/162, overgrazing, managed F2, claw_marks,
  flight, save_stats ×2, status 90, shoot_update 16, npc_player, nav_move, names.
- .NET collection order (4): noise, specials ×2, nav builder bag.
- Host-side unported, blocked on wiring (12): mount, social TrustOf, life ReplaceWith, bark, gates
  empty bake, move_host links, npc_rules SetAimDirection, guard_env ×2, prefab `_Name`s ×2, syncvars.
- Vanilla throws, kept as notes (3): shark_states 87, react 59, growl 74.

### Deferred: faithful RustNavMeshAgent movement

agent/moves.rs (`Moving`: Move/MoveInternal/TrySyncWorldPosWithNavPos) and batch.rs
(`TransformBatch`) stay unwired: wiring means a 42-method `AgentEnv` over the server agent plus
the batch flush, replacing `Agent::follow`, which is already bit-exact on tests/lives.rs (22,924
ticks) and regress. No parity gain expected; worth it only with swimmers/door openers (both
`unported` in agent/tick.rs).

### Blocker: livestock FSM host (ready to dispatch)

livestock_fsm/ (LivestockAnimalFSM graph, states, trans) is unwired: rsf-server runs no livestock FSM.
livestock-herd, herd2-savepose and misc15-familiarity replay the herd's decisions from HerdTap pins
(livestock/herd.rs). The task:
- A livestock brain host in rsf-server implementing `livestock_fsm::env::BaseStateEnv` (MoveToTarget,
  Flee, PlayAnimation(RM), Hurt stagger, PlayServerAdditive) and `LivestockEnv` over livestock/*
  (herd, husbandry, trust, familiarity, overgrazed, sync), plus rsf-ai's `LifeEnv`/`HerdEnv`/`TrustEnv`.
- It replaces pins `clock_ticks.herd_state` (FSMComponent.SetState), `clock_ticks.herd_flag`
  (LivestockAnimal.SetGrazing/Drinking/Sleeping/Mating/Resting/Frisky/LyingIn) and likely
  `herd_familiar` (OnPlayerSensed/AddFamiliarity) and `overgraze` (OvergrazedArea.MarkOvergrazed);
  `herd_pose` (save cache) and `needs`/`dung` stay until their own ports are wired.
- Risk: 3 entries move; needs the livestock FSM's Random draws as per-site streams (rng-census memory)
  and the herd's navmesh agent (unbatched MoveInternal, agent/moves.rs).

## Start here

Breadth pass fix-port-ai (2026-11-21, worktree /srv/agents/work/rf-port-ai): the `ai --ready` queue's Gen2/nav rows
are ported, none wired into rsf-server. Where they landed:
- rsf-ai: `livestock/` (LivestockAnimal queries, `LivestockEnv`), `noise.rs`, `hazards.rs` (fire/food),
  `cover.rs`, `bark.rs`, `guards.rs` (near-fire, mount-protected), `spatial.rs` (Spatial.Grid, .NET HashSet
  order via `rsf_nav::dict`), `timer.rs` (TimeSince/TimeUntil/PersistentTimer), `component.rs`, `pet.rs`,
  encounter/path/targetting/Trans_Dead tags. Tests: `tests/livestock.rs`, `tests/managers.rs`.
- rsf-nav: `build/{stats,builder,gates}.rs`, `save.rs`, `recast.rs`, `navigation.rs`, `dict.rs`.
- rsf-npc: `event_exec.rs`, `designs.rs`, `zone_life.rs`, `human.rs` (Gen1 events, AIDesign(s), zone life cycle).
- Env/host methods added: `LivestockEnv` (new), `CritterEnv::set_networked_flag` (rsf-server implements it),
  `Host::dead_taken`, `NoiseEnv`/`HazardEnv`/`CoverEnv`/`BarkEnv`/`PetQueueEnv` (new); rsf-nav `Stopwatch`, `NavLog`;
  rsf-npc `HumanBody`, `HumanSight`, `ZoneLifeHost` (new traits, unimplemented by rsf-server).
- Open `TODO(exact)`: `git grep -n 'TODO(exact)' -- crates/rsf-ai crates/rsf-nav crates/rsf-npc`.
- Left in the queue (not ai's to port here): CH47AIBrain states (rsf-server events/ch47 has them under the
  combined tag "states' GetWeight"; DropCrate.GetWeight lacks `ActiveAirfieldCall`), AIThinkManager/AIPoint/
  EntityTree brain grid (fix-port-npc), PreventBuildingMonumentTag, MeshCache, ArgEx, BaseCorpse.IsSleeping
  (other systems), and owner `-` rows.

Creatures breadth pass fix-port-creatures (worktree /srv/agents/work/rf-port-creatures; census owner `-`, so
queue by entry point: `task port:queue -- Rust.Ai.Gen2.LivestockAnimal.ServerInit`, `…FSMComponent.Tick`,
`…SenseComponent.Tick`, `…RustNavMeshAgent.Tick`, `…LivestockAnimal.TickNeeds`):
- rsf-ai `livestock/`: `config.rs` (flags/enums/convars/params moved out of mod.rs), `genome.rs`
  (LivestockGenome, GeneScale(Of), TraitFor), `names.rs` (LivestockNames packs, LocaleWeights), `lineage.rs`
  (naming, dynasties), `specials.rs` (SpecialTable, specials), `sync.rs` (sync-var setters, weaver ids),
  `life.rs` (ServerInit, aging, frailty, home, sleep), `husbandry.rs` (condition, day budget, dung, water,
  herd load), `herd.rs`/`herd_tick.rs` (herd-mate queries, calf watch, flee heading, packing, needs helpers;
  `HerdEnv` + `Mate` snapshots), `footprint.rs` (LivestockFootprint, resting footprints, `RestEnv`),
  `trust.rs` (TrustOf/IsSoreAt/credits, `TrustEnv`), `overgrazing.rs` (OvergrazedArea cell tally).
  `animal/water.rs` (SwimmingNPC flags/CanSwimAt, Frog NavTarget). rsf-nav `independant.rs`
  (IndependantNavmesh transforms, EnsureNewNavmesh). Tests `tests/livestock_{life,herd}.rs`, rsf-nav
  `tests/independant.rs`. `rng::Draws` (site-named Random draws) is the new shared trait.
- New traits: `LifeEnv` (health/die/timers/dung item/frailty agent), `NameEnv` (name files, languages,
  frame count), `SyncQueue`. `LivestockEnv::gene_scale` removed (the genome is ported).
- Left in ServerInit's queue: Cow/Sheep ServerInit + milk/shear sync, LivestockAnimal.OnFlagsChanged
  (lead stash on mount), LivestockCensus.TallyAt. Tick queues' remaining callees are other owners'
  (GameObjectEx, GameManifest, PlayerEyes, MapHelper, PersistentTimer.Fire) or thin RustNavigation
  getters (DefaultNavmesh, IsDefaultNavmeshBuilt, FillPathFromPathBuffer).
- Skipped: FIMSpace.* (LegsAnimator/FTools IK, ~320 methods, procedural leg animation).

Runtime breadth pass round 2 fix-port-airt (worktree /srv/agents/work/rf-port-airt; forks merged in:
fix-port-airt-live livestock/animals, fix-port-airt-sense senses/FSM, fix-port-airt-npc Gen1):
- Queue gotcha: `animals.pins`/`npcs` in data/pins.toml glob these whole types, so `port:queue` hides
  them (pinned = not queued). Seed by name instead: scratchpad `types.py <worktree> <Type>…` lists
  census-called methods with no resolving tag (multi-name lines, namespace suffixes, get_/set_).
- rsf-nav: `managed/` (RustNavmesh tiles, versions, save window and flight; `MeshEnv`),
  `save_stats.rs` (NavmeshSaveStats, CompletionLine), `default_nav.rs` (RustNavigation instance:
  DefaultNavmesh, Tick, Save/Load/Rebuild, draw viewers; `NavEnv`). Left: `RustNavigation.Instance`
  (the host's singleton). Tests `tests/managed.rs`.
- rsf-ai `agent/`: `env.rs` (`AgentEnv`, `UnityNavAgent`), `props.rs` (`Ext` prefab/batch fields),
  `sample.rs`, `moves.rs` (`Moving`: Move/MoveInternal through the batch), `batch.rs`
  (`TransformBatch`, TickEnabledComponents). The wired `Agent::tick`/`follow` still run the merged
  form; the faithful unbatched/batched path is unwired. No agent unit tests (needs libRustNative).
- live: sync vars (Livestock/Sheep/Critter/Frog/Corpse), BaseNPC2, Chicken, LivestockCensus, defence/
  save/shearing, SimpleShark. Fixed Critter/Swimming `Deactivated` = Reserved12 (0x200000), not InUse.
  Env-routed: familiarity, timers, lead stash, `ValidTarget`, `GetPointOnCircle` (lives in rsf-npc).
- sense: SenseComponent (all but Observer/Agent), VisibilityStatus, FSM core, Shooting, NpcZone, claw
  marks, `fsm/guards.rs` (world-reading Trans_*), `fsm/states/`. Unwired: rsf-server `eval` should call
  `fsm::guards`; animal/ duplicates of them to fold in. Left: Livestock/Critter/Frog/Animal FSM graph
  builders, Tiger/Croc/Jellyfish/SeaTurtle `InitShared`, states needing State_MoveToTarget (Observe,
  ApproachFood, FleeToHide, EatFood, GoBackToWater, TryAmbushUnderwater), `GetComponent` accessors.
- states: `root_motion.rs` (RootMotionPlayer, PlayServerState pool), `predator/` (Wolf2/Tiger/Croc/
  Jellyfish/SeaTurtle InitShared, Hurt, OnDied), `fsm/states/{movers,reachable,food,generic}.rs`.
  `MoveToTarget`/`Flee` gained `*_to`/`*_with` variants for subclass destinations.
- fsm: `livestock_fsm/` (LivestockAnimalFSM states/trans, InitShared, profiler), `animal/critter_fsm.rs`
  (Critter, Frog), `swimming_fsm.rs`, `basic_hooks.rs`. Calls into generic states go through
  `BaseStateEnv`; implement it over the `fsm/states` ports when wiring.
- Host-owned, not ported: cached `GetComponent` accessors (`get_Senses`/`Agent`/`AnimPlayer`/
  `Blackboard`, Patrol's `ClientAnim`/`Path`/`Shooting`/`NpcZoneComponent`). Nothing above is wired
  into rsf-server; rsf-server `eval` should call `fsm::guards`.
- Not in the brief, still open: RustNavDoorGates 7, BackgroundTileBuilder 7, IndependantNavmesh 5,
  RustNavmeshModifierVolume 3, RustNavMeshHelpers 2.

The open items below were found by live-animal replays (`replay aicmp`); treat them as ports only where they
name a vanilla method (Flee, MoveInternal steering, Wolf2/critter FSMs).

## Tools

- Oracles: life `cargo test -p rsf-ai` (AI.md § Oracles), sight `cargo test -p rsf-ai --test vision -- --nocapture`.
- Live compare: live regress runs write `aitrace.jsonl`; `replay aicmp out/regress/<entry>/last-*` vs the window's
  vanilla (AI.md § Trace and mid-life restore). Live entries: ai6-roam, ai7-roam, ai8-roam, ai8-roam2, ai8-herd,
  ai8-hunt, ai9-bears.
- Re-capture the life/sight oracles (≈4 min, background, own install clone):
  `RSF_PROBE_MAX_MB=3072 SERVER_DIR=<clone> PORT=29460 FRAMES=3200 VEC_OUT=out/vectors/ai/vec SYSTEM=ai
  TAP_BIN=out/tap-bin/ai RSF_TAP_NAV=1 KEEP_NAVMESH=1 tools/locked.sh vanilla sh tools/vectors-run.sh`.
  Lives are deterministic, the start navmesh is not: replace lives data and navmesh together; vision.jsonl
  stands alone. Lives trim: `grep -v` depth-0 `SenseComponent.(CanTarget|ClearTarget)` → probe-f.jsonl →
  `ai-lives probe-f.jsonl data/ai-lives/basic.jsonl`; copy `start.navmesh` to
  `out/nav/ai3c-start-26139947.navmesh`. Sight trim: `ai-vision <probe.jsonl> <dir> 10`.
- Prefab states (records the oracle capture lacks): warm-vanilla probe capture with
  `data/vector-probes/ai-states.toml`, then `ai-prefab-states <probe.jsonl> data/ai/prefabs-26139947.jsonl`.
  Hunts for Flee/Dead records: `data/repro/hunt-bears.txt` (god bot: script step `god`; clear stags/boars/polar
  bears over RCON first), `data/repro/animals.txt`, `hunt.txt`.
- Own vanilla for repro windows: reflink-clone an install (`cp -a --reflink=always`), own port,
  `TAP_BIN=out/tap-bin/<run> BOTFARM_REPRO_RUN=<run> tools/locked.sh vanilla target/sim/botfarm repro up
  --server-dir <clone> --port <p>`, then `repro run data/repro/animals.txt --reset` twice (the first warms the
  population). rsf-client must be built and libsteam_api.so copied into target/sim.
- Bigmap navmesh: `tools/map-sav.sh` on 2000/2026 → `out/nav/proceduralmap.2000.2026.289.navmesh`.

## Live queue

1. Port queue items for `ai` (above).
2. Flee (fix-ai6, not finished): HerdTap writes `other` = the senses' target per entry and restore sets it, but no
   window was captured with that tap. Capture (animals.txt, hunt.txt), then check aicmp's Flee entries.
   26072 (vanilla Chase/Attack at 4 s, ours none) is a sight/target gap.
3. Missing prefab records: Stag Chase/Attack (NPCTeam_Deer fears players; a stag chases only when every Flee point
   is in water). fix-ai9 added Bear/PolarBear Flee + Dead, PolarBear Sleep, Boar Attack/Cooldown. Also open:
   a sight capture with players (LOS, watched/aimed paths are unchecked).
4. Locomotion: restored roams end ~1 s early/late (28817: 13.1 s vanilla vs 12.0 s ours); `MoveInternal`
   steering (`RotateTowardsFlat`); Wolf2/critter FSMs (AI.md § Next).
5. ai9-bears: ours' 27807 keeps attacking (vanilla Flee 15.6 → Dead 19.9): the bot's hits miss ours' bear.

Parked (hunt-era, frame grid): `+rsf.framegrid 1` is opt-in for 7 entries (docs/net/replay/SESSIONS.md § Frame grid). Away-moves
left on the grid: mount-dpvshallow, deaths4-sleeperwound-s23, deaths4-corpseorder-s8, rotport-canrotate-s36,
life6-lifeclock, proj2-pitchsetter, inv5-weaponmod, hurt-fire, build2-portal. Lead: the world clock (timers,
fixed steps, ClockTap ticks) and the packets' clock differ by ours' late opening (tens of ms). mortar-r12,
deaths4-sleeperwound-s23, hurt-chainsaw-s25 stay on pins with accepts.

## Gotchas

- Negative results: dropping pin-deadline frame splits re-phases the 240 fps grid (48 of 165 entries moved);
  brains on vanilla's clock made early entries exact but roam arrivals cross a 0.5 s refresh later. Both reverted.
- tools/tap-run.sh deploys the previous DLL when `dotnet build` fails (the grep hides the error): compile the tap
  by hand first. Always pass `TAP_BIN` (the default bin is shared).
- Patching `BaseEntity.Save` from the tap runs FileStorage's initializer before the identity exists (vanilla
  fails to load its save).
- Never hold a whole capture in memory: stream it. Probe `state` lands in `pre.nodes[*].v`; prefab fields not in
  `BasicParams` come from the guard record; ai-lives writes records in completion order.
- `OnDied` drops the agent; only Chicken has a captured `State_Dead`. `brain::init` runs before `puppet::init`.
- Old captures (no `gen2_state`) stay on pins; `live_animals` there = regress WARN and no `--accept`.
