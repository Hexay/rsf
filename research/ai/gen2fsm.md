# Gen2 predator FSMs on the animal brain (fix-gen2fsm)

Round 8. Goal: port the unported `Rust.Ai.Gen2` FSMs and states that block the ai system, Wolf2
first, then the ScientistNPC2/Jellyfish bench skips, then `task port:queue -- ai` by call count.

## State (2026-11-23)

- **Wolf2, Jellyfish, SeaTurtle: bench-only brains.** A brain's FSM is `Graph::Animal` (Basic /
  Critter, `Fsm<Host>`) or `Graph::Predator` (rsf-ai `predator::wolf` / `predator::sea` graph over
  `predator::Predator`, the animal host behind a newtype for predator `Kind`/`Leaf`):
  crates/rsf-server/src/animal/brain/predator.rs.
- `predator::is_predator` classes are kept off live brains: `prefab_of` (attach) and `live_class`
  (release from pins) exclude them, so live regress wolves and jellyfish stay pinned. `host::tick`
  returns early for a predator graph. The bench attach (`brain::vector::attach`, `class_of`) gives them
  brains, so their vectors run as far as the FSM.
- Wired: `Wolf2FSM.Hurt` (rsf-ai `predator::hurt::wolf_hurt`, `Random.value` site `Wolf2FSM.Hurt`)
  and `OnDied` for all three (`DeathTrans` with the hit). `InitShared`'s `SetState`/`SetFsmActive`
  is TODO(exact) in predator.rs.
- **Body dispatch (push 7).** rsf-ai `predator::bodies` builds one `Body` per state at graph build
  (record by name; wolf clones map to their source record via `WolfParams::record_name`; code-only
  states get an empty record + the `Kind`'s InitShared overrides). `predator::dispatch` runs
  enter/update/exit over `BodyEnv` (PredatorEnv + HuntEnv + AnimEnv + blackboard clear/increment).
  `Graph.bodies` is lent to `Predator` per call (mem::take). New ports in fsm/states/fire.rs:
  Growl, Intimidated, ApproachFire, FleeFire, `State_Flee`'s `Remove("HitByFire")`, PlayRandom
  over AnimEnv. Roam's `Reset` clears the predator blackboard (heal: TODO(exact)).
  Unported bodies (dispatch.rs `unported`): AttackUnreachable (Wolf2!), sea states, DebugMoveTo,
  tiger/croc-only kinds (no server graph). State fns now take one env (`impl StateEnv + AnimEnv`),
  since the host implements both.
- **Guards (push 7).** predator_guards.rs: `GuardEnv for Predator` (blackboard, initial allies,
  `Known.health_fraction`/`has_target` — new fields, fill in the tick wiring); `eval` runs the
  animal leaves as before, the rest via `predator_guard`. TODO(exact) leaves: fire, food, shore,
  mount, wounded, spoken-near, view cone, target-on-navmesh, tiger prediction, sea guards.
- Env groups on `Predator` (predator_env.rs), unreached until the bodies dispatch:
  - **StateEnv + AnimEnv** (push 3). `try_set_target` uses vanilla's `bypassCooldown = true` default.
    `position(id)` answers from the tick's facts (the target, `Predator.known`). Invokes go in
    `Predator.invokes` (TODO(exact): lockstep `InvokeHandler` order). `play` gives an in-place
    clip its length via `Prefab::clip_length`; `play_rm` plays a RootMotionData (push 13).
  - **CombatEnv** (push 4). Inline or deferred, per vanilla:
    - `OnAttacked`, `DoPush`: deferred. They sit only in `DoDamage`, which `State_Attack`/`_AttackWithTracking`/`_DeadlyAttack`
      invoke (`Owner.Invoke(DoDamageAction, Delay + AI.defaultInterpolationDelay)`). They queue as
      `Effect`s; the invoke's caller applies them right after that `DoDamage`.
    - `Blackboard.Add`: inline, on `Predator.blackboard`.
    - `Track`: inline. TODO(exact) no-op; needs rsf-ai root_motion's player (rmData, initialRotation).
      Only AttackWithTracking calls it (tiger, croc).
    - Facts a body asks about other entities (`Known`: combat entity, velocity, bounds distance) come
      from the tick's snapshot. A missing entity is TODO(exact).
  - rsf-ai additions: `DestParams.deviation` (`currentDeviation`; `swimDepth` still TODO) and
    `Agent::set_speed_ratio_offset` (`SetSpeedRatio`'s `offset`).
- `SwimmingNPC.currentSpeed`: `swimming::Swim.current_speed` (probe field `currentSpeed`, with a
  setter). Its only vanilla writer, `ServerSwim`→`UpdateSpeed`, is not ported.

## Data: gen2.json → prefabs.jsonl (`ai-gen2-init`)

- No capture probes Wolf2/Jellyfish's FSM records. `crates/rsf-ai/src/bin/ai-gen2-init.rs <gen2.json>
  <prefabs.jsonl> <Class>...` writes `<Fsm>.InitShared` (state fields, team, forget time),
  `SenseComponent.Tick` (the serialized sense fields) and `RustNavMeshAgent.Tick` records with
  `"src":"gen2.json"`, in the probe's encoding (f32 hex, enum indices, topology and biome flag bits,
  clips `.name`/`.length`, RootMotionData `.inPlaceAnimation.*` + curve key counts). It replaces only
  that class's gen2.json lines.
- Checked against the probe records: the agent records of Bear/Boar/Stag/Chicken/Rabbit match on every
  shared key except runtime `_desiredSpeed`. Rabbit's CritterAnimalFSM.InitShared matches 32/32. The
  SenseComponent records of Bear/Boar/Chicken/Crabs match 11/11.
- The records carry no statics, so `life::vision::params` takes `vision::Params::default()`. That
  equals the probes' ConVar/SenseComponent statics.
- Wolf2's prefab differs from the C# defaults: `reacCircle.radius` 6 (vs 16), `flee.desiredDistance`
  60 (vs 50), and the prefab state `_Name`s ("Reac circle", "Approach food" …). `WolfParams.names` feeds
  `wolf::build`. Cloned states keep their InitShared renames, so a body record lookup by name must map
  a clone to its source field's record.
- Teams: `ai-gen2-init --teams` writes one `SenseComponent.team` line per gen2.json prefab
  (no `seq`, so `prefab::load` skips it; `prefab::teams` reads it into `Ai.teams`, keyed by prefabID).
  Teams are per prefab, not per class (Chicken.tutorial = NPCTeam_ChickenTutorial). sight.rs `team()`
  reads it; this replaced the Wolf2-only PUPPET_TEAMS, which left livestock teamless (bears ignored them).
- `ai-gen2-fill` (older) fills fields into records a probe already made. `ai-gen2-init` makes records
  for unprobed classes. They share the encoding rules. If a third user appears, move them into a lib
  module.

## Bench (full `RSF_VECTORS_ALL=1` run, 66c282536 vs a18d20f24)

- GetEyeTransform: 3 pass / 3 skip. Jellyfish #1228 passes. The 3 skips (Wolf2, Bear, Crabs) are
  the capture gap: the tap records SenseComponent `players`/`attackers` memory as null. Main passed
  it to fix-tapprobe.
- NPCNetworking.Tick: 15 "not ported" (fix-livestock tags it). Once tagged, the Wolf2 vectors #1376
  and #1507 have no target and should reach the body. #4784 has a target, so it skips on the gap.
- ScientistNPC2 Tick vectors (#14900 …): ScientistNPC2 isn't an animal-brain class. Its live
  brain is npc/sci2 (Scientist2FSM, `+rsf.npc.live`). The bench's Gen2 senses attach only via
  data/ai classes, so the Sci2 bench brain needs its own attach. Done in push 23.

## Proof log

- a18d20f24: A/B over all 204 entries against base 359992662. The base side ran in a detached base
  worktree (old data). The only diff was ai8-hunt det-spawns, kill site `death.rs:38`→`:42` (the
  file grew 4 lines). Control identical.
- 66c282536: A/B over all 204 against a18d20f24 (base worktree at a18). Result in the push report.
- b94f04cdd, c3ffaae2c (env pushes): 0 diff over all entries.
- Team fix 3810e8dfd + merge 17fc00bd7: A/B base master 73d5d530d vs 17fc00bd7, all entries
  (control m73 vs itself identical). 5 entries change, all bears now targeting livestock as vanilla:
  ai8-herd bear 26205 states 1/9→9/9 ±0.5 s; ai8-roam bear 26206 3/19→18/19, cow health now
  vanilla's (bear attack); ai8-roam2 cow corpse now exists as vanilla's; ai12-hunt bear 28865 and
  ai9-bears bear 27807 extra Entities snapshot (target change), same aicmp/statediff totals.
  Bench 1821 pass / 201 known / 521 skip / 0 fail; npc-networking-sense known.txt (3 lines) removed.
- 994da6a89 (CanSee, DoPush, shield): control af36 vs af36 identical; A/B af36f3dd2 vs 18282595f
  223/223, only coverage.json differs, statediff 0 (out/gen2fsm/ab/ab-p11-pure.txt). Accepted, wave 186.
- be7e3f082 (water cache): control 1828 vs 1828 identical (control-p12.txt); A/B 18282595f vs
  be7e3f082: 222/222 byte-identical, coverage included (ab-p12.txt). No corpus entry has a target in
  water at ≥0.3 m, so no livestock, basic or wolf entry changes (L1: all equal). livestock-spawninit
  was missing on both sides while rf-recapture re-pinned it: ab-p12-ls.txt.
- 715338a53: ab-bytes `declare -A skip=() cached=()` (set -u on bash 5.3), pushed on its own.
- 3f28fffe0 (master merge): the 15 entries new since 73d (gather8-*, livestock-herd-graze-r15),
  m77 vs 3f2: 0 diff.
- Pattern: the data file is read at runtime from the cwd. A base binary run in the branch tree would
  read the branch's data, so the A side runs through a wrapper that `cd`s into a base worktree.

## Ally writes (decided, push 5)

Ally blackboard adds and the direct `Intimidate` queue on `Predator.ally_writes` and land on the
ally's `predator::Graph` right after the writer's brain is put back: why it's exact is in the
`AllyWrite` doc (predator.rs). Delayed Bark/Howl are the writer's `Invoke`s carrying the call. The
blackboard lives on `predator::Graph` (not Parts: livestock/restore.rs builds Parts). The tick
wiring must: lend `Graph.blackboard`, fill `initial_allies` (needs `sense::allies::Allies` noted in
the sense tick) and the new `Known` fields, then drain `ally_writes` via `apply_ally`.

## Push 8 (ffb19a1b9): tick wiring + invokes

- brain tick moved host.rs → tick.rs: `Host::lend` (host.rs), `tick::give_back` → (Parts, Left),
  `tick::land(.., place_pose)`. Predator graphs tick via predator_tick.rs `tick` (no early return).
- One constructor: `predator_tick::lend(world, e, ai, g, host)` / `give_back(p, g)` → (Host,
  Writes). Used by the tick and by predator_invoke.rs `invoke_body` (a due invoke).
- Known: target, senses' allies, Triggerable params + fsm.pending payload ids (entity, hit
  initiator). `gone_allies` = allies invalid/dead at lend; `Predator::initial_allies_now` runs
  `Allies::initial` per call (its drops land, exact). `Sight.allies` (rsf-ai) noted in
  `Sight::tick` as vanilla SenseComponent.cs:799; `init_shared(now)` in give_brain.
- Writes land after the brain is back and after the tick's own sends (tick.rs): invokes
  (`predator_invoke::flush`), `land_ally` → `apply_ally`, food (CorpseHurt → hurt_amount; item
  writes TODO(exact)), effects (Attacked → HitInfo + melee::on_attacked; Push TODO(exact);
  shield test TODO(exact); Rpc → rpc_to_group).
- Invokes: `InvokeOp::{Add, Closure, Cancel}` tagged with the body index (`Predator.state`, set
  by `with_body`). Lockstep: Add/Cancel = `queue_add`/`queue_remove` of key
  (method `State_Attack.DoDamage` / `State_CircleDynamic.{UpdateBurst,EndBurst,UpdateAngle}`,
  seq `1<<31 | state`); Closure = `invoke_closure("<>c__DisplayClass1_1.<OnStateEnter>b__0")`
  (push 19), call kept on `Graph.pending` by seq. `invoke_actions::run` arm →
  `run_predator_invoke`. Non-lockstep: `Graph.pending` with due, run by `land_due_predator_invokes`
  after the bites (schedule/invokes.rs), order TODO(exact). rsf-ai `Bodies::invoked` dispatches.
- Gotcha: vanilla CancelInvoke is an unconditional QueueRemove (InvokeHandler.cs:79); ours'
  `invoke_handler::cancel_invoke` only removes a listed one, so the predator path calls
  `queue_remove` directly.
- Proof: control A/A (base e05a27306 vs itself, run in rf-gen2fsm-base) 221/221, 1948 same.
  A/B e05a27306 vs ffb19a1b9: see out/gen2fsm/ab/ab.txt and the push report.
- sim test `oxide_plugins_load_and_answer_console_chat_timers_and_entity_hooks` failed once in
  the full run, passed alone (load flake, plugins/items.rs:115).

## Push 9 (AttackUnreachable)

- rsf-ai fsm/states/unreachable.rs + Body::Unreachable; UnreachableEnv on Predator
  (predator_kinds.rs). `Host.state_pause` (Graph.state_pause between ticks) is the state's
  Agent.Pause(this) source; `release_pause` honours it.
- TODO(exact) left after items (a)/(b): inline OnAttacked order vs later sends (item (c)).

- Proof: control ffb vs ffb 221/221, 1948 same; A/B ffb19a1b9 vs db08f3f2f 221/221, 1948 same,
  0 diff (out/gen2fsm/ab/{control-p9,ab-p9}.txt). Sim tests at db08: 855 pass. Landed (accepted).
- Plugin test (oxide_plugins_load…, items.rs:115) failed once in push 8's first full run only;
  base e05 full `--test server` 698/0, db08 full 855/0. Not reproduced; not attributed.

## Push 10 (e038504a1 + merge 4deede2c5): InitShared start

- `Graph.first` (wolf `h.wait`, sea `h.spawning`); predator_tick::tick calls the existing
  `rsf_ai::predator::start` when `fsm.current` is None (first tick, as `basic::start`).
- Proof: A = 70de12fd6 (local-only revert of e038504a1 on 767b9534d), B = 767b9534d: control and
  A/B both 221/221, 1948 same, 0 diff (out/gen2fsm/ab/{control-p10,ab-p10}.txt).

## Item (a) (f21dff49a + 68256d7d4): root-motion curves

- No dump/install needed: Gen2RootMotion.cs already writes keys + weights + wrap modes into
  gen2.json `rootMotion` (56 assets, all unweighted, ClampForever both sides).
- rsf_ai::motion_curves reads it at brain init (`rsf.truth`), shared Arc on every Prefab; evaluated by
  rsf_farm::curve::evaluate (native-oracle exact). AttackUnreachable carries `anim_clip` (RMD name).
- Proof: A 767b9534d vs B f21dff49a: control and A/B 221/221, 1948 same, 0 diff. Landing wave 179.

## Item (b): ground sample under the target (decided)

- `Predator.physics`: `Physics` (two Arcs) cloned in predator_tick.rs `lend`, the constructor the tick
  and invokes share. predator_ground.rs `GroundEnv` implements rsf-ai AgentEnv over it: `trace_down`
  = `GamePhysics.trace` (what game_port `trace_realm` wraps), no Unity navmesh (AI.cs:274 default),
  no independent navmesh (ours' agents are `Agent::new`), so nav↔world is identity as vanilla's.
- rsf-ai gains the WS overload `sample_ground_position_with_physics_ws` (RustNavMeshAgent.cs:2842);
  `sample_ground_under` = WS overload(target pos, 2, PLAYER_RADIUS 0.5, GROUND_LAYER_MASK) →
  `NavToWorldSpace(hit.point)` (State_AttackUnreachable.cs:55-62).

## Next: Wolf2's reachable open inputs, then `rsf.wolf.live` (coordinator, 2026-11-24)

Port every placeholder the Wolf2 graph reaches; what can't be exact yet makes the switch opt-in
(`rsf.wolf.live` convar like rsf.livestock.live, pinned by default, the open TODO(exact)s named).
Default-on only once nothing reachable is open. Trace the opt-in A/B as any (aicmp/firstdiv/statediff).

Wolf2 leaves (rsf-ai predator/wolf.rs): CanReachTarget, HasBlackboardBool, HasStraightPathToTarget,
HasTarget, InitialAlliesNotFighting, IsHealthBelow, IsInWater, IsNavmeshReady, IsTargetInWater,
SeesFood, TargetInFront, TargetIsInSafeZone, TargetIsNearFire, TargetInRange (predict 0: no tiger
prediction). States: ApproachFire ApproachFood Attack AttackUnreachable Bark Circle CircleDynamic Dead
EatFood Flee FleeFire Growl Howl Intimidated MoveToLastReachable MoveToTarget Nothing PlayAnimLoop
PlayAnimationRM PlayRandomAnimation Roam WolfHurt.

Closed (2026-11-24):
- CanSee (e21241414): `BaseEntity.CanSee` = LineOfSight(from, to, 1218519041, this) over
  `Predator.physics`, `Predator.net_id` ignored (predator_hunt.rs `can_see`).
- DoPush + shield test (29df37153): `Effect::Push` inline in a tick like `OnAttacked`
  (player_misc.rs `do_push`, `add_temp_speed_hack_budget`); combat/shield_port.rs
  `process_angle_based_shield_detection` (attacker quat carried on `Effect::Attacked`). Before it
  any active shield skipped the bite. Blocked branch (Shield.OnAttacked/ServerSideAttack) is
  TODO(exact) but unreached: ours never sets Reserved6 (Shield.ServerToggleBlock unported).
- IsTargetInWater cache (be7e3f082, behaviour: basic, livestock, wolf): rsf-ai
  `Status::is_in_water_cached` on `Sight.memory`'s entry (guard_env.rs `TargetWater`),
  `Host.target_mounted` (host.rs `mounted_of`; livestock sets it at its two target refreshes).
  Restore gap: a mid-window memory entry starts with no cache (vanilla's may be <1 s old).

Reached and open:
- Root motion: done in push 13 (below) except its slot: TODO(exact) host.rs `montage_tick` (vanilla's
  PlayServerTick is an InvokeRepeating(0,0) in InvokeHandler.LateUpdate, after the whole FSM queue;
  ours moves right after the owner's agent tick). Fix = a lockstep queue key like predator_invoke.rs.
- PlayServer over a still-playing current: vanilla's `StopServer(current)` (interrupt true) sends
  CL_StopMontage first (RootMotionPlayer.cs:254-257, 311-326); ours' env.rs `play_server` sends none.
  Shared with basic animals (a behaviour push of its own); check which states leave a clip playing.
- SeesFood → `find_food`: rsf-ai hazards.rs `FoodManager` and sense/detect.rs are ported, unwired.
  Host: a field on `Ai` (no Resource). Hooks: BaseCorpse ServerInit/TransformChanged/DestroyShared
  (combat/corpse_port.rs `FoodManagerCall` exists, unconsumed), WorldItem.InitializeItem/DestroyItem/
  RemoveItem, DroppedItem.TransformChanged (dropped_item_pose.rs:50 logs it), State_DragCorpse/
  BringFoodBackToWater (croc). `IsFoodImmobile` = rigidbody sleeping: item_physics PhysxBody
  `asleep` for dropped items; corpses' rigidbody: check. Then predator_hunt.rs's food TODOs.
- TargetIsNearFire → `find_fire` + `has_player_spoken_near`: rsf-ai hazards.rs `FireManager`,
  noise.rs `NoiseManager` ported, unwired. flags_port.rs `NpcFireManager` (a Resource never
  inserted) is the Add/Remove hook site: move it onto `Ai`. `SenseComponent.TickFireDetection`
  (SenseComponent.cs:1262) runs in every sense tick with fireDetectionRange > 0 (22 prefabs 20 m):
  `_nearestFire` + `onFireMelee` → Wolf2's `FireMeleeTrans` (Wolf2FSM.cs:106, wolf.rs `fire_melee`
  never triggered). Both managers' `Tick` draw `Random.Range(4, 6)` (sites
  `NpcNoiseManager.Tick`/`NpcFireManager.Tick`): check rand.jsonl/census for those sites before
  ticking them (a new draw shifts the stream). Voice: conn/voice.rs → `OnPlayerVoiceChat`.
- Food call sites (rsre xref callers): Add ← BaseCorpse.ServerInit, WorldItem.InitializeItem,
  State_DragCorpse.OnStateExit; Move ← BaseCorpse/DroppedItem.TransformChanged; Remove ←
  BaseCorpse.DestroyShared, WorldItem.DestroyItem/RemoveItem, State_DragCorpse/BringFoodBackToWater
  enter; GetFoodAround/IsFoodImmobile ← SenseComponent.TickFoodDetection (SenseComponent.cs:1205, every
  sense tick: TickHearing, TickFoodDetection, TickFireDetection, ForgetOldAttackers, TickTargeting
  at :849-853); Contains ← FindFood (:1194). Grid default ctor = (32, 8096) as rsf-ai's. Ours: corpses
  from animal/corpse.rs `server_init`, combat/corpse.rs, npc/corpse.rs `create_corpse`; rsf-ai
  sense/detect.rs `Detect` (state) needs a home on Parts.
- Done (push 18): `NPCEncounterTimer.onShouldGiveUp` → `EncounterEndTrans` (Wolf2FSM.cs:110; wolf.rs
  `encounter_end`, basic.rs too) is never triggered: rsf-ai encounter.rs unwired in rsf-server. Bears
  share the gap (behaviour change for live bears). Vanilla order (FSMComponent.cs:16-35, RunJob):
  Senses.Tick → NPCEncounterTimer.Tick → FSM Tick → NpcBarkComponent.Tick → NPCNetworking.Tick.
  Tick writes allies inline (StartTimer/GiveUp of initial allies). giveUpDurationSeconds: gen2.json
  `encounter` (120; Tiger/Panther 300, Croc 60): not in prefabs jsonl yet (ai-gen2-init + fill).
  Rate reads Trans_TargetIsNearFire.Test (needs fire, item 3).
- To check, settled: Kind::Attack is State_Attack (no Track: `track` unreached by Wolf2). Item 4
  (push 19) settled the other four: see § Push 19.
Not reached by Wolf2: shore (croc: GoBackToWater, TooFarFromWater), mount (IsTargetProtectedByMount),
wounded (IsTargetDown), view cone, target-on-navmesh, tiger prediction, sea leaves, croc water cache.

## Push 39: a save-loaded livestock keeps its saved y (2026-12-03)

- fix-livestock's firsty breadth (8/12 master brain entries) was f32-vs-decimal `sav near` noise plus critters
  whose first send equals vanilla's bytes (Unpause→Warp syncs in both). Real: the private entries' sheep.
- Cause and port: handover § Push 39. Private entries extra sends 4→0 / 2→0; full A/B 249, 0 changed.
- Recapture r21-r25 (master taps): every herd_blow target (26469, 26545/26546) is a pre-window wild animal;
  r24's 26469 (bear) has a start-mark gen2_state row for fix-livestock's spawn pins.

## Push 38: livestock attacks on animals; -mt recaptures (2026-12-03)

- zz-wolfsense-r3's wolf 26318 diverged at a cow's KickBehind (vanilla: Hurt 0.6 s after, Initiator 12632),
  not a CircleDynamic pose: ours pins the herd FSM (`herd_state`) and never ran the attack's DoDamage.
- `livestock::kick`: a Kick/KickBehind (`State_ShovingAttack`) or Headbutt (`State_AttackWithTracking`) entry
  schedules its ported DoDamage (Delay/damageDelay + 0.1, cancelled by the next entry; truth gen2.json fields).
  It lands when HerdTap's `herd_blow` (DoDamage's input: the senses' Target, its pose) is due; a puppet
  victim is tested at that recorded pose (its track is the client's: r15's tiger was 3.8 m/21 m off).
- Rejected: target = ours' last attacker of the cow (older captures). Full A/B: deaths-npchits-s14,
  deaths3-mountpickup-s33, proj-water-s4 worse (vanilla's herd target was the player). No `herd_blow` → no blow.
- ai13-herdkick (r19): 17 KickBehinds on live bear 27205, every hit/miss as vanilla's Hurt rows.
  ai13-herdkick-bull (r17): bull Headbutt; ours' live bear drifts, 6 of 16 calls differ.
- Missing entity: r19/r20's bear 27202 (tap `spawn` pop, in r16's window) is pre-window, unsaved and never
  client-seen; replay has no source for it (tap_spawns pins in-window spawns, world pins client-seen ones).
  fix-livestock is adding prefab/health to the gen2_state mark rows.
- -mt recaptures (mark_target): ai5-roam-warm-mt, ai8-roam2-mt, ai8-hunt-mt, ai10-critters-mt (fix-gen2fsm4).
- r10's in-window Approach wolves 29114/29115 have no ours trace (not brained or absent): pose compare
  not done; same question as 27202.

## Push 37: vanilla wolf-sense dumps; the senses target at the mark (2026-12-02)

- data/probes-wolfsense.toml (TickTargeting with its memory, UpdateEntityVisibility, IsInAnyRange,
  TrySetTarget(newTarget), SenseComponent.Hurt, CircleDynamic.OnStateUpdate; wolf2 only) on
  data/repro/animals.txt. Runs: out/botfarm/gen2fsm/r1-r3; scratch live pins zz-wolfsense-r1..r3
  (local only, untracked).
- r1: wolves 28761-63 match vanilla's states within ±0.2 s through 75 s, and their TickTargeting
  rows hold the same target. 28760's Approach→Charge (Trans_TargetInRange 12 m) is 0.8 s late:
  ours' CircleDynamic path parts by about 1 m after +15.5 s, so this is pose, not sense. Vanilla's
  later 12675→12676 switch comes from SenseComponent:743 (focus aggressor on a sheep's hit), not
  TickTargeting.
- r2: the window opens on a sense tick that ran after the wolf's Roam entry. 28759 entered Roam at
  321.006 (ClearTarget), and its 321.048 sense tick set Target 12676 before the mark. The restore
  seeded the entry's `other` (none), so ours' 28759 acquired one tick (1 s) late. 28760 howled first,
  and the two wolves swapped Howl/Approach roles. Fix: HerdTap writes `mark_target` [id, lastTargetTime]
  in each mark rewrite, and `restore::seed_target` prefers it. Takes effect only for new captures;
  existing entries have no field, so their bytes don't change. r3 (new tap): 4 of 416 rewrites carry a
  target other than `other` (critter 12666, sheep 12631); aicmp unchanged there.
- Frame phase: no off-by-one-refresh case seen. r2's 1 s gap is the missing target, not phase.
- Not done: ai8-roam2's late switch (no capture shows it; its window predates mark_target), a
  CircleDynamic pose compare (r2's pose rows: 6, too few).

## Push 36: wolf roam restore, god-player wolf bites (2026-12-02)

- ai8-hunt 26289-26291's 8 s-late acquisition was no sight gap. Their restored Roam re-picked a
  destination (the capture has no `home`) and walked NW while vanilla's went E to its recorded
  `target`, so they missed the bot's teleport spot. 51188a5e3: `restore::pin_roam_destination`
  also runs for predators. Live: 26289/26290/26291 now Approach/Charge/Attack within 0.1 s of
  vanilla through 12 s; aicmp 100 → 152/209 state entries matched.
- Wolves live then doubled the god player's hits. `replay::animals` gave each lone `TakeDamageHit`
  to the last `CL_PlayMontage*` animal; Wolf2's `State_Attack` sends none, so the wolves' bites
  were pinned on a bear 120 m off and stayed when `rsf.ai.live` dropped the wolves' pins.
  b033626b4 attributes the bite to a wolf within 6 m of the player's last tick, else the montage
  animal (`immortal_biter`). An any-animal rule took calf hits (social-relationships-s2); dropping
  far-montage bites lost a real one (deaths-npchits-s14). A/B vs a46e44939: 3 DIFF of 232, all PASS.
- Still opted out (live, bin b033626b4): ai8-hunt 11 differ / 33 state≠ (gate 9/29).
  26288's Bark is 3.5 s early (26128 class), and its earlier Attack on 12713 adds two
  `client_setjustattacked`. ai8-roam2 42 (gate 22): 26290/26291 Approach 12639 on time, then Charge
  the bot 7.5 s late (vanilla switches its target 12639 → 31210 at 83.9 s). ai5-roam-warm 23 (21) and
  ai10-critters 60 (57) are unchanged. All of these are target switches, the vanilla SenseComponent
  dump's job (§ 26128 rows).
- fix-subs' single-conn rows (vanilla destroys or stops the animal, ours moves it on): ai12-hunt
  bear 28866 and boar 28891, ai9-bears bear 26111, ai8-hunt bear 26204, ai8-herd boar 26222.
  Bears and boars run pinned. In ai8-hunt, ours' AntiHack rejects the bot's shots on the bear
  ("pistolbullet on bear 2.64 m > 2 m"), so vanilla kills it and ours does not: a pinned pose
  versus projectile check, not targeting. Not traced further.

## Push 35: Wolf2's reached bodies closed; wolves live by default (2026-12-01)

- `rsf.wolf.live` defaults on (convars.rs `wolf_off`; `+rsf.wolf.live 0` pins wolves).
- Bodies:
  - State_EatFood writes inline at its call (predator_hunt.rs `on_food`): corpse `Hurt` then
    `IsDead()`, the DroppedItem's `amount`, `MarkDirty` (send_item_update) and `DestroyItem`+`Kill`
    (`idle_destroy`). The `FoodWrite` queue is gone.
  - State_Roam.Reset heals the predator (rsf-ai generic.rs `HealEnv`/`roam_heal`; predator.rs).
    Gap: the basic-animal host's Roam doesn't heal yet (env.rs `roam_reset`, no world in `Host`).
  - Trans_InitialAlliesNotFighting: the ally's `FindTarget` clears its untargetable target inline
    (predator_tick.rs `ally_find_target`).
  - TickFoodDetection's own-team skip: Gen2Dump.cs dumps `headDispensers` (corpse →
    `SourceEntity`, its team). ai-gen2-init `--teams` writes `HeadDispenser.SourceEntity` lines;
    `Ai.corpse_teams` feeds detect.rs `corpse_source_team`. wolf.corpse → wolf2 (NPCTeam_Wolf), so
    wolves skip wolf corpses. Staged: out/truth-stage/gen2fsm/hd/gen2.json. Install script:
    out/gen2fsm/install-gen2-headdispensers.sh (checks every other key equal; runtime doesn't read it).
- Checked unreached by Wolf2 (TODOs left as they are):
  - Invoke bodies read no guard and no food (dispatch.rs `invoked`).
  - TargetInRange: offset 0, so no rotation is read.
  - canSwim is false, so the swimming leaf isn't read.
  - Every wolf RootMotionData has an inPlaceAnimation.
  - NPCTeam_Wolf has wolves only, so no non-wolf ally.
- Still open (not body TODOs): the invoke, montage and agent-move order without lockstep; PhysX
  corpse sleep (food_immobile, replay-pinned).
- Restore fix (all brains): tick.rs read the target facts before restore seeded `other`, so a
  restored Charge/Flee/Chase cleared its target at once. Now `restore::seed_target` runs first.
  ai8-hunt 26288: Charge → MoveToLastReachable → Roam before, Charge → Approach 2.1 (= vanilla) after.
- Perf: `Spatial.Grid` allocates its 64k nodes on first add. The stand-in `Default` Ai/Managers of
  every brain pass built three grids and dropped them: ~50% of a live-wolf replay (samply, ai8-roam:
  117 s live vs 85 s off before the fix; 20-28 s per AI entry after).
- Opted out (`server = ["+rsf.wolf.live 0"]`, gate WORSE live): ai5-roam-warm (state≠ 21→23),
  ai8-hunt (differ 9→10, state≠ 29→33), ai8-roam2 (22→42: the bot's death and respawn), ai10-critters
  (57→60). Cause: target acquisition and approach timing. ai8-hunt 26289-26291 take the bot ~8 s
  late (vanilla Approach 4.0, ours 12.6); 26288's Bark is 4 s early; ai10-critters 29033's Combat
  entry is 3 s early. Same class as the parked 26128 sight gap.
- Capture gap: ai6-roam predates HerdTap `other`. Wolves 28806/28807 are mid-Charge at the save with
  no target, so they restore to Roam (0/26 states).
- Proof: full A/B c5fbeddb0 (merge base 24524a967's archive) vs f18db5260 + the tomls, all 232:
  8 DIFF, all PASS. Better: ai6-roam, ai7-roam, ai9-bears (-6 causes), ai12-hunt (-1 cause); the
  others keep their counts. Runs: out/gen2fsm/ab4. aicmp A→B (out/gen2fsm/aicmp4):
  ai9-bears 216/245 → 266/292, ai8-roam 44/54 → 87/105, ai6-roam 65/120 → 82/209,
  ai7-roam 158/196 → 167/268. ai9-wolves is byte-identical.

## Install (2026-11-24): gen2.json with `rootMotionPlayer`

- out/truth/26139947/gen2.json = out/truth-stage/gen2fsm/run/gen2.json (cp .tmp + mv; old one at
  gen2.json.bak-20261124-gen2fsm). Proof: master 3a6f1cc23's binary, base tree at master, all 223:
  control A/A all same (control-truth2.txt: 223 passed keys), A old truth / B `RSF_REGRESS_TRUTH`=
  staged copy: 223/223, 1966 same, 0 DIFF (out/gen2fsm/ab/ab-truth.txt).

## Croc (push 34: daa5a8f93, graph behind `rsf.croc.live`, off)

Pick (coordinator, 2026-11-26): CrocodileFSM. 20 gated regress entries spawn a crocodile (prefab 43745372);
panther 10, tiger 2, sea 1 each; no vectors reference any of them.

- Data: `ai-gen2-init <gen2.json> data/ai/prefabs-26139947.jsonl Crocodile` adds the class's
  CrocodileFSM.InitShared, SenseComponent.Tick and RustNavMeshAgent.Tick records.
- rsf-ai: `Prefab::croc` (CrocParams: field → `_Name`). `croc::build(&CrocParams)` names the 16 public
  states by `_Name` ("belly flop", "Static attack", "intimidate snap", "Swim attack", "Flee", "DiveRoam" …).
  Each gets its own record (`prefab::state_fields`, shared with the wolf).
- rsf-server:
  - `is_predator` includes the crocodile, and `predator::build` builds its graph.
  - `hurt` runs CrocodileFSM.Hurt. TODO(exact): its PlayServerAdditive.
  - EncounterEndTrans comes from CrocHandles.
  - `rsf.croc.live 1` gives crocodiles a brain (`brained`).
- Off (default) the crocodiles stay pinned. With croc.live on, every croc-only body is still `Body::None`
  (dispatch.rs `unported`).
- Not byte-pure with off, accepted by the coordinator. Before this push the croc's only record was
  SenseComponent.team, so it wasn't a predator and got the generic BasicAnimal brain (WaitForNavmesh →
  Roam with no destination). It is now pinned. ai9-wolves, ai9-wolves-pose and ai12-critters change bytes,
  with identical verdicts and statediff 0.

Port order (next pushes), with what each needs:
1. CrocIntimidate (healthFraction timer), CrocTurn (SignedAngle → turn90L/R/180 on PlayAnimationRM), and
   AttackWithTracking (Track + invoked DoDamage: OnAttacked, strafe-dodge, DoPush). Tiger shares it.
2. GoBackToWater / TryAmbushUnderwater: already ported in fsm/states/movers.rs, not dispatched. They need
   HuntEnv `coarse_vector_to_shore` (TODO: TerrainTexturing shore map; rsf-vehicle shore.rs may port it),
   `terrain_height` (rsf-server world/height.rs) and the agent's swimming (`Reserved1`; ours never swims).
3. CrocCharge: stamina, the Surprise/ResetSurprise invokes (tapped draw sites), lastAttackedTime,
   SetSpeedRatio, desiredSwimDepth, a player's estimatedVelocity.
4. MoveToBreakFoundation / CrocBreakFoundation (building damage), ApproachFood / BringFoodBackToWater
   (NpcFoodManager.Remove, the corpse's Reserved3 flag, a fixed-time MovePosition of its rigidbody).
- Gotcha: `Bodies::set_roam_home` looks up "Roam", but the croc's roam `_Name` is "roam" (restore TODO).

## ai8 roam "fewer draws" (2026-11-27): negative, roam sampling matches vanilla

Census flagged ai8-hunt/herd call 0 as ours drawing fewer than vanilla: TrySetRoamDestination 1 vs 10,
SampleConnectedPositions 0 vs 1, AnimalMontageLoop 1 vs 2. Every one of ours' calls, matched to vanilla's
by its s0 (out/regress/ai8-{herd,hunt}/last-rf-census-4105080 vs rand.jsonl), ends on vanilla's s1:
- TrySetRoamDestination 77/77 (herd) and 53/53 (hunt), both the 10-draw calls (Range + SCP + 8 values) and
  the 2-draw ones (away from home). Trans_RandomChance 77/53 and nested SCP 84/56 also match.
- AnimalMontageLoop: 68/71 and 43/46 are one step short. That step is Idle's `Animations.GetRandom()`, which
  `Forced::draw` (entry_pins.rs) takes from the forced generator unlogged (no recorded site). Sleep, which
  makes no clip draw, matches.

Why randdiff flags it anyway: it checks each site's k-th pinned call, but entry pins pick calls in
state-entry order.
- herd: TSRD call 0 is 26214's, but ours first enters 26212 and 26228, and both complete.
- hunt: SCP call 0 is scientist 23622's depth-0 State_Patrol call. ai8 has no `rsf.npc.live`, so ours makes
  none of the scientists' patrol calls (325 hunt, 340 herd), and every SCP index after them is offset.

Real gaps behind the parting:
- (a) entry order: the brain-walk TODO, livestock's.
- (b) unbrained scientists.

Cursor-log fix (log Forced's unrecorded draws, count them as reached): routed to census.

## 26128 Bark 1.5 s early (ai9-wolves): time-boxed, open

What the run shows (debug run 2026-11-26, sight inputs logged per stag; vanilla has state-entry rows only):
- Both servers spawn 26128 at 26.023 (a = window time) and enter Approach at 29.565 with the same pose, target 26116.
  Bark (target 26118) is at 41.067 in vanilla and 39.568 in ours. Ours switches 26116 → 26118 at the 35.04 targeting
  tick, the first one past the 5 s cooldown.
- 26116's memory entry has LKP = origin in ours. The first tick has dt 0 (`_lastTickTime` defaults to now), so clarity
  stays below 1 and UpdateVisibility L198 never sets the LKP. The howl payload's `TrySetTarget` touches no status.
  Vanilla's code takes the same path.
- `GetEyeTransform` therefore turns the eye toward (0, size_y, 0), about 27° off the body. 26116 sits about 1° off the
  body yaw at d 50-54 m (a 32-35), so it falls outside the long rectangle's 3 m width. `in=false` every tick.

Ruled out:
- Targeting grid phase and spacing (exact on tgt-t1).
- Score terms (exact on tgt-t1).
- Occlusion (no raycast for non-players).
- The far LKP distances (exact).
- The view-cone and target-down stubs (TigerFSM only).

Parked (coordinator, 2026-11-26: no recapture now). Open: vanilla's wolf yaw and eye during Approach between 29.565
and 41.067. If vanilla's yaw differs by about 25°, 26116 enters its rectangle and its timeNotVisible resets, so the
35.04 switch doesn't happen.

Rows a later capture round needs, for wolf 26128 (`when = {prefab = "wolf2"}`), over window 29.5–41.1 s:
- `SenseComponent.UpdateEntityVisibility`: the owner's `transform.position`/`rotation`, `GetEyeTransform()`
  (position + rotation), and per entity `IsInAnyRange`'s result and clarity.
- `SenseComponent.TickTargeting`: pre/post `Target`, `lastTargetTime`, and `entitiesWeAreAwareOf` (clarity, timeNotVisible,
  lastKnownPosition, predictedPosition).
- `State_CircleDynamic.OnStateUpdate`: the agent's destination and rotation (the Approach yaw).
The probe configs to start from are scratchpad wolf-poses.toml (ai9-wolves-pose) and wolf-target.toml (ai9t).

- Frog 12656 (ai9-wolves, from the coordinator): in ours it takes damage, is at health 15 at the end save and is killed at
  frame 25612. In vanilla it enters Deactivate at 24.14 s and keeps full health (60). Check whether a wolf hits it
  (targeting).

## Push 33: TickTargeting scores every aware entity; tiger view-cone and target-down guards

- f489bbf8f: `Senses::tick_targeting` scores every aware entry. Vanilla `SenseComponent.TickTargeting`
  (L1456-1477) passes the best to `TrySetTarget`, which refuses an untargetable one with no fallback.
- 880fcdfe1 + 8bed27b3d (TigerFSM only; Wolf2FSM reads neither leaf):
  - `Trans_IsInTargetViewCone` (was `_ => false`) calls `sense::growl::is_in_target_view_cone`.
    Inputs: `Host::transform_position`, plus the target's `Known.view_forward` (a non-NPC player's
    `eyes.BodyForward()`, else `bounds::rotation_of` · forward).
  - `Trans_IsTargetDown` reads `Known.wounded` (`combat::wounded::is_wounded`).
- A/B: 8d4070ef2 vs master 16ba291d1 (out/bin archive, sim): 0 DIFF / 232, control clean. Pure.
- 26128 (open): the TickTargeting grid is exact. On tgt-t1 (a scratch pin of out/botfarm/gen2fsm-ai9t/r1),
  ours' ticks and terms equal vanilla's to the ms for 25 ticks; the first divergence is vision at 89.836.
  - 26128 is an in-window spawn. Its phase drifts ~5 ms/tick, so a .178 row at t≈104 says nothing about t≈35.
  - The gap is sight: ours loses all five stags at ≈26.03 and never re-sees 26116.
  - Gen2 raycasts only for non-NPC players (UpdateEntityVisibility L1012), so this is `IsInAnyRange`
    (cone, range, eye rotation clamped toward the LKP), not an occluder.
  - Lost-before-clarity-1 entities keep LKP = origin (UpdateVisibility L198), so ours' d≈180/410 is exact.

## ai9-wolves-pose: a pose-probed window (out/botfarm/gen2fsm-ai9p/r1)

- hunt-bears.txt with scratchpad wolf-poses.toml (CircleDynamic/MoveToTarget OnStateUpdate). Wolf2
  FSM ticks are 0.5 s apart (deltaTime ≈ 0x3f004c5a). 26144's 14 Approach ticks: ours' pose within
  2 cm of Owner.transform, Agent.speed steps on the same ticks, Charge on the same tick. 26145 Howl →
  Approach → Bark → Charge → Combo circle identical in time. First split: 26144 Hurt 65.84 (ours none).
- So ai9-wolves' 26128 early Bark (3 ticks) is window-specific, not the Approach port.
- Pinned at a0a800b43: 13/97 differ, 38 state≠, 10 causes; det-twice 0 DIFF of 10. Install
  (create-only): out/gen2fsm/recap/install-ai9-wolves-pose.sh, stage out/gen2fsm/stage-pose.

## Push 32: TargetInRange from Owner.transform; food pin through pinned_entity

- host.rs `target_in_range` (84c31ef2e, 88443392d): position = `Host.transform_position`, the
  Transform as the tick starts (place.rs writes the agent's pose after each agent tick); offset
  still turns by the agent's rotation (ours keeps Track's mid-tick transform.rotation writes
  there). A/B 15f8caf1d vs 88443392d: 0 DIFF of 230, statediff 0. Ours' transform = the agent's
  last write at every FSM tick, so 26128's 1.5 s-early Bark stays.
- detect.rs `pinned_food_immobile` → `entity::id_pins::pinned_entity` first (census, wave 252):
  an id shifted onto another prefab keeps ours' body state. A/B ca49fd5f5 vs 92ec72de2: 0 DIFF of
  230, statediff 0.
- Bark gap next: a pose recapture with scratchpad wolf-poses.toml (CircleDynamic/MoveToTarget
  OnStateUpdate: transform, Agent.speed/currentSpeed, randomAngle, burst offset, target pos).

## Push 31: food detection reads the food_immobile pin (466c9320d)

- detect.rs `pinned_food_immobile`: on a window replay with tap rows for the id, vanilla's
  IsFoodImmobile (latest row by Time.time, else the first); none → ours' body state (live servers).
  TODO(exact): PhysX corpse sleep, physics-corpse-settle. ClockPins.food_immobile; data/pins.toml.
- A/B (a667e0604 = 00d3013d4 + origin/master vs 466c9320d), private binaries, all 230 entries:
  control 0 DIFF, A/B 0 DIFF, statediff 0 (no gated entry has food_immobile rows).
- r2 check (scratch pin food-r2, A pins / B runs): ours/aitrace/randlog byte-identical. Vanilla's
  row entity 31842 is a chicken.corpse ours never spawns (`<missing>`); ours' 31842 is an
  overgrazedarea (idmap: vanilla 31843), so no capture exercises the pin end to end yet.

## Recapture: ai9-wolves on tap push 2 (out/botfarm/gen2fsm-ai9w/r1)

- hunt-bears.txt on c7042c54c's tap, private clone, port 29440: wolves 26127-26130 Approach/Bark/
  Charge/Attack/Combo circle, 3 State_Bark ally draws, 18 CircleDynamic enters; 26127 kills 12658.
  Pinned (947716264's binary = c7042c54c's Rust): 19/167 differ, 47 state≠, 8 causes; det-twice
  through the gate path 0 DIFF of 10. aicmp: 429/518 states ±0.5 s, 3 strays > 2 m.
- r2 (same vanilla): no Bark ally draw but food_immobile rows (31842 false 261.91 → true 262.91):
  the food consumer's check capture. r1 has no food read (12658's corpse spawns < 3.7 s before end).
- Install: out/gen2fsm/recap/install-ai9-wolves-r2.sh (stage out/gen2fsm/stage-ai9w2; backs the r5
  store up to out/regress/.ai9-wolves.r5-<date>).
- Next stray: 26128 Bark 39.6 vs 41.1 (Approach → Bark 1.5 s early); 26127's Charge 41.6 vs 43.1
  follows it.

## Tap push 2: the remaining Gen2 draw sites and food_immobile (947d33a45, 2178f3af1)

- RandTap.Sites += State_CircleDynamic.OnStateEnter (clockWise), State_Bark.OnStateEnter (each
  ally's Bark delay `Mathf.Max(0, Animation.length + Random.Range(-0.5f, 0.5f))`: 26324's 0.5 s-early
  Charge), State_CrocCharge.Surprise/ResetSurprise, ClawMarkSpawner.SpawnClawMarks,
  Chicken.CheckEggDrop, NpcShootingComponent.CalculateSpreadOffset/CheckIfShouldMiss (sja/npcshots
  entries pin these too once recaptured). All in `Rust.Ai.Gen2`; rand: 94 → 102 methods patched.
- tools/tap/src/FoodSleepTap.cs: `food_immobile` {ent,on} on each IsFoodImmobile first read and flip,
  every read entity at rsf.mark. Cause of 26325's 0.8 s-early Approach food: vanilla's
  TickFoodDetection skips boar 32325's corpse until its rigidbody sleeps (~84.84); ours'
  `food_immobile` counts a corpse on recorded poses as asleep at once. Consumer (later push): a replay
  pin, TODO(exact) PhysX corpse sleep → physics-corpse-settle; live servers keep today's behaviour.
- Det A/B (tap-ab.sh, base 8b1f7ae1e vs 2178f3af1, 3200 frames): 17695/17695 rand lines same, 0
  added, gen2_state 28/28. The det scenario has no corpse, so no food_immobile rows: the recapture
  checks them.

## Push 30: steering path following applies the path's deviation (behaviour)

- agent/tick.rs `follow` (merged CalculatePathFollowing) only marked `path deviation` unported.
  Vanilla, RustNavMeshAgent.cs 2510-2512: `if (path.deviation != 0f && Mathf.Abs(path.speed.remaining
  - Vector3.Distance(path.position, path.destination)) < 5f) vector2 = math.mul(quaternion.AxisAngle(
  math.up(), path.deviation * (MathF.PI / 180f)), vector2);` before RotateTowardsFlat. It now does
  this through `burst::deviate`, shared with the batch form and AdjustMovementForSteering.
  TODO(exact) kept there: native AngleAxis, not Burst's quaternion.
- Cause (ai9-wolves 26323): Approach (State_CircleDynamic) steers at the bot with deviation
  `RemapValClamped(dist, 10, 50, randomAngle, 0)`. Ours ran straight at it (slope -0.587 = the line;
  vanilla -0.45, 6° off) and was 5 m away by Charge at 77.36, with every Circle draw pinned.
- Byte A/B (7617f1346 vs 947716264, all 230, control A/A clean): 229 byte-identical; ai9-wolves
  changed, PASS. Its one extra end entity is vanilla's boar.corpse 32353, which A missed (state≠
  24 → 23, ratcheted). The other changed outputs (aitrace, randlog, ours.jsonl, det-spawns, idmap,
  coverage) follow from the movement and that kill.
- aicmp (wolf.live): 266/299 states (was 255), roams 109/119; strays 14 → 11. 26323 and 26326 never
  stray now. Open: 26324 strays at 78.2 s in Charge (4.5 m), 26325 at 85.1 s in Approach food (2.4 m).

## Push 29: predator draws key on the rand site name; ai9-wolves gated with wolf.live

- predator_env.rs `range`/`value` pass `host::site_name(site)` (50cbbad9a). rsf-ai's sites are
  `Rust.Ai.Gen2.State_*.M`; RandTap keys recordings `State_*.M`. Before this, every predator draw
  fell to the sim stream: in r5 with wolf.live on, 0 of 45 CircleDynamic draws were pinned; after,
  68 of 86 Circle draws are.
- regress `[replay] server = [...]` (7617f1346): an entry's own server args, joined after
  `RSF_REGRESS_SERVER`'s. An absent list isn't serialized, so other entries' cache keys don't move.
- Byte A/B (master 76eaf9d3d, post-232, vs 7617f1346; every entry but ai9-wolves; private binary
  copies, because shared out/bin got pruned mid-run twice): 0 DIFF, 0 ERROR, 229/229 pass, 2016 outputs
  same, control A/A clean. Regress has no predator
  brain in any other entry (wolf.live off), so the site fix is byte-pure there.
- ai9-wolves = out/botfarm/gen2fsm-ai9b/r5 (hunt-bears.txt; wolves 26323-26327 fight the bot,
  26327 dies, 2 boars die). Pinned with 7617f1346 under `+rsf.wolf.live 1`, frame grid:
  18/131 differ, 24 state≠, 9 causes. Det-twice through the entry's `server` arg: 0 DIFF of
  10 outputs, statediff 7976/7976 equal, 68 Circle draws pinned. Install (creates only
  out/regress/ai9-wolves): out/gen2fsm/recap/install-ai9-wolves-r5.sh.
- aicmp, wolf.live on: 255/299 states ±0.5 s, roams 106/113 < 1 cm (253/299 and 106/112
  before the fix). Wolves 26323-26326 stray about 2 m in Approach/Charge. That gap is next.

## Tap push: CircleDynamic invoke sites and a start mark's frame pre-roll (9c6a54c7b, de8e501e7)

- RandTap.Sites adds `State_CircleDynamic.UpdateAngle/UpdateBurst/EndBurst` (Owner.Invoke
  callbacks; OnStateEnter calls EndBurst and UpdateAngle directly).
- SaveClockTap keeps a 600 s ring of flushed frame runs. HerdTap.Mark("start…") writes them as
  `frames_pre` back to the oldest live BaseNPC2's last state entry. Replay clock_ticks/pre_roll.rs
  prepends them before the slice's first frames record, shifting frame_runs, save_rt fi, tod and
  frame_realtimes. This retires the filler start restore (ai12-hunt's +1 after a recapture).
- Replay A/B (b5eff66d9 = push 28 + same master): 0 DIFF of 228. Tap det A/B: 17695/17695 rand
  lines identical.
- Recapture (private clone, gen2fsm-ai9b): r2 has a bear death and no wolf fight (39918 pre
  frames); r5 has the wolf fight and no bear death. ai9-bears stays as it is; r5 is ai9-wolves (push 29).

## Push 28: an animal first recorded after the save takes the mark's clocks (behaviour)

- restore.rs `install`: for an after-save entry, the mark's rewrite of that entry (same tt and state,
  `rfind`) carries its sense and FSM clocks; the raw entry has neither. TODO(exact): those are
  the mark's, so a sense tick between the entry and the mark is skipped.
- Cause (ai9-bears 26185, wolf.live on): the mark's sense last is 467.1725. Vanilla ticks at
  488.2303/489.2313 see boar 32537 (first record 488.1916) twice and are aware by 489.23 (Combat
  entry 489.296). Ours ticked at 488.1624 and took the target only at 490.17.
- Byte A/B (push 27 d16e2b753 vs 8d8c8e73a, all 228, control 0 DIFF): 228/228 pass; 2 entries
  changed bytes, with the same counts:
  - ai8-herd: 26266 (after-save Idle at -0.53) enters Flee at 66.22 instead of 66.72;
    vanilla is at 65.21. One sense tick closer; the 1 s left is open.
  - ai12-hunt: 28866 (after-save Idle at -0.20) sends the same RPCs and draws one frame
    later (FSM phase from the mark's `fsm`). That is not resolvable on packet times
    (no frame grid).
- ai9-bears' regress entry (wolf.live off) is unchanged in bytes.

## Push 27: restore fills no gap inside a recorded frame run (behaviour)

- restore.rs `frames_between`: a recorded frame's dt is Unity's deltaTime (since the frame before),
  so `s - (prev_s + prev_dt) > fill` inside a run is no gap. The old code filled it and counted the
  time twice. Fill now goes only before the first record, at a run's start and after the last record.
- Cause (ai9-bears 26188): interior fills, 11 frames = 51 ms, ended the restored wolf_idle_5 before
  the 469.36 FSM tick, so every state ran about 0.5 s early. Stage results (`+rsf.wolf.live 1`):
  26188 1/7 → 6/7 states, total 254 → 259/292, roams 121/122; off unchanged (216/245).
- Byte A/B (master d26cde8fc vs d16e2b753, all 228 entries, control 0 DIFF): 8 entries changed bytes
  (ai12-critters, ai12-hunt, ai5-roam-warm, ai6-roam, ai7-roam, ai8-hunt, ai8-roam2, ai9-bears).
  All but ai12-hunt keep their differ, state≠ and cause counts.
- ai12-hunt: 10 → 11 differ (`ConsoleCommand extra destroy bear`, #96). Bear 28863's Roam was
  entered at -7.84 s, before the first recorded frame (237.47), so it restores over filler. The
  pose moves 5 mm and later destinations about 3e-5 m. Near a slope, native `CorridorMoveWithQuery`
  holds y for 0.5 s and then jumps 1.76 m; the bear stops 0.45 s early and leaves view at 50.33 s.
  Entry max_differ is now 11 (coordinator-accepted). TODO(exact): tap pre-roll frames back to the
  oldest restored entry retire the filler; after a recapture, set it back to 10.

## Push 26: ai9-bears recaptured with the Wolf2FSM roam home (data)

- Capture: private clone 26139947-gen2fsm, `BOTFARM_REPRO_RUN=gen2fsm-ai9`, push 25's tap, stag/boar/
  polarbear killed over RCON just before each `repro run data/repro/hunt-bears.txt --reset`. Three runs:
  r1 no bear death; r2 1 bear (+3 boars), Wolf2 Roam home 72/72; r3 0 bears. Pinned r2 (coordinator:
  one bear death plus wolf homes is enough).
- Pinned in the private root out/gen2fsm/stage-ai9 (own out/regress, data/regress) with master
  3f79bf0d0's binary, `RSF_REGRESS_FRAME_GRID=1` (then `frame_grid = true`, as the old entry): 30/90
  differ, 32 state≠, 13 causes. det-twice: 0 of 1 differ (out/gen2fsm/det-ai9).
- Install: out/gen2fsm/recap/install-ai9-bears-r2.sh (coordinator, before the wave's regress).
- A/B (scratch wolf-ai9.sh, master binary; out/gen2fsm/wolf-ai9/), aicmp:
  - old off 98/142 states, roams 51/57; old `+rsf.wolf.live 1` 119/178, 58/65.
  - new off 216/245, 108/109; new on 254/292, 119/120.
  - Wolves' own aicmp lines: old 2 wolves 21/36 states, roam Δ 7/8 (27878's 25.17 m: no home);
    new 4 wolves 34/47, roam Δ 9/9 at 0.00.
  - Left on the new capture: strays (26185 Roam 3.5 m, 26186/26187 Approach 2.7 m) and 26188's
    state times running ~0.5 s early (1/7 matched).

## Push 25 (0ae339747): HerdTap roam home for every Gen2 FSM (tap only)

- HerdTap.cs `RoamOf`: the FSM's public `roam` field (BasicAnimalFsm, CritterAnimalFSM, Wolf2FSM,
  TigerFSM, CrocodileFSM; cached per type) instead of `BasicAnimalFsm.roam` alone. Replay side
  unchanged: `restore::enter_predator` already reads `home`.
- Tap det A/B (scratch tap-ab.sh: tools/determinism-run.sh on the private clone
  26139947-gen2fsm-det, TAP_BIN under out/gen2fsm/tapab/, master 40861a49a's tap vs this branch
  merged with it, so only HerdTap.cs differs):
  - m2 save, 3200 frames: rand.jsonl 17695/17695 lines identical after removing wall-time fields
    (line `t`, `rt`/`drts`, frames' `f`, the tt-0 boot frames record); det.jsonl per-frame hashes
    identical (wall/start aside). That run has no wolf or critter roam: home lines 28 = 28.
  - bigmap (ai9-bears' window.sav), 9600 frames: the save isn't run-to-run deterministic (the
    streams part at line 7686, ItemBasedFlowRestrictor decay), so by kind: the same 53 record
    kinds with the same key sets (one more kind in the run with the tap fix, State_Circle.OnStateEnter, from the
    streams parting); Roam entries with `home`: BasicAnimalFsm 541/541 vs 522/522, Wolf2FSM 0/75
    vs 56/56.
- `tools/ab-needed.sh`: skip (no port fn the replay runs).

## Push 24 (6bda14ec8): entry pins from gen2_state s0 (behaviour)

- HerdTap `gen2_state` (HerdTap.cs `StatePrefix`/`StatePostfix` on FSMComponent.SetState) records
  `Random.state` before each SetState. entry_pins.rs: a restored brain keeps its later records
  (`restore::Entry::later`, mark rewrites deduped); at each outermost SetState
  (`fsm::Host::set_state_begin`) naming the next record's state, the SetState's draws come from its
  `s0`: State_PlayRandomAnimation's `ArrayEx.GetRandom` (in no rand record), exit and guard draws.
  A recorded site draws its pinned call (`rand::pinned`, so its calls stay in order) and the
  stream resyncs to the call's `s1`. Ours entering another state ends the animal's pins (info log
  `entry pins end`: the first divergence). Restore entries keep all-forced draws (`Forced::restore`).
- Default A/B (A bfec347c7, B 0b8a8edbc): control 2002 same; A/B 227/228 (livestock-spawninit
  missing both sides: its shared rand.jsonl was re-pinned elsewhere), 1974 same, DIFF randlog 13 /
  aitrace 8 / ours 7, all AI entries, statediff 0. Randlog: the entries' unpinned `sim` draws
  (GetRandom, unrecorded TrySetRoamDestination/RandomChance calls) now come from s0. aicmp per
  entry, state entries matched A → B unchanged in all 13; roam destinations < 1 cm: ai10-critters
  40 → 41/43, ai5-roam-warm 27 → 29/58, ai8-roam2 71 → 72/77, ai9-bears 49 → 51/57, others equal.
- Opt-in `rsf.wolf.live` (ai9-bears): all animals 106 → 119/178; wolf 27879 16/16 entries (was 4);
  27878 5/20, the 2nd roam's destination 25 m off (next section).
- Wolf 27878's 2nd roam: same radius as vanilla's (13.67 m: the distance draw matches), another
  direction. HerdTap wrote `home` for BasicAnimalFsm only, so a restored wolf's roam home is ours'
  first roam; vanilla's later roams all head one way (south-west), as `State_Roam`'s away-from-home
  scoring (`homeRadius` 50) does. Fix: HerdTap records every FSM's `roam` home (0ae339747, not in
  this push); ai9-bears needs a recapture with it.

## Push 23 (3f4c59968): ScientistNPC2 bench brain (pure)

- Vanilla NPCNetworking.Tick (NPCNetworking.cs:40) reads `Senses.GetEyeTransform`,
  `Agent.desiredSwimDepth`, `Senses.FindTarget`: the shared Gen2 components, also on a
  ScientistNPC2. The three vectors (npc-networking#14900/14908/14916) have no Target.
- `animal::brain::gen2`: `Gen2 { senses, sight, agent }` and `with_gen2`, over an animal Brain
  or a `Sci2Brain` (`npc::sci2::with_gen2`). The traced queries (sense_component.rs), the
  NPCNetworking invoke and the bench's field set/read (vector.rs, vector_sense.rs) use it.
- `npc::sci2::bench_attach`: `init_shared` (factored out of `attach`) with the agent on the bench
  navmesh. Gotcha: the agent's rotation must be the pre's recorded quaternion
  (`bounds::rotation_of`). `euler(transform.rotation)` was 3 ulps off LookDirection.
- Sci2 `Parts` gain `senses`/`sight` as SenseComponent.InitShared leaves them (allies spawn time).
  Live scientists never read them. TODO(exact): Scientist2's sense fields (gen2.json team,
  timeToForgetSightings 300, vision) aren't in data/ai; its SenseComponent.Tick isn't ported.
- Proof: NPCNetworking.Tick 26 pass / 0 skip (was 23 / 3). All server vectors: 2010 pass / 211 known /
  0 fail (was 2007). Byte A/B (A 3164c26e2's binary = ed57644f8,
  B 3f4c59968): control 2011 same, A/B 228/228, 2011 same, 0 DIFF, statediff 0.

## Live switch (push 22): `rsf.wolf.live`, opt-in

- convars.rs `wolf_live` (`+rsf.wolf.live 1`); mod.rs `brained`: Wolf2 classes get the predator
  brain only when set, and `live_class` (pins dropped under `rsf.ai.live`) follows. Default off:
  wolves pinned, no brain (A/B below: byte-identical). Sea predators: no brain (TODO(exact)).
- Fixes the opt-in trace found (ai9-bears, the only regress source with wolves under
  `live_animals`; its probe has 2 wolves, 27878/27879):
  - d6fff561d rsf-ai `Prefab::clip_length` reads array fields (`randomIdle.animations.*.name` /
    `.length`) by index: every Random idle had length 0 and ended on entry.
  - 0f5b5838e predator mid-life restore: restore.rs `seed`/`clock`/`walk` shared, `enter_predator`
    over the predator graph (Roam body home, forced s0, FSM clock, mark phase). Push 19 called this
    unreached; wrong: HerdTap's gen2_state holds both wolves (keyed by uid, so a tap.jsonl grep for
    wolf2 missed them).
  - aa844cbed + 3164c26e2 the entry clip runs vanilla's PlayServerTicks to the save: the recorded
    dts (`recorded_dts`, unbroken record from the entry's frame to the save's) — frames_between's
    filled list over-counts (27879: 5.537 s vs 5.397 s).
- aicmp (ai9-bears, on): 27878 matches its first 6 entries (to 22.8 s), 27879 its first 4; all
  animals 106/178 entries ±0.5 s (off: 98/142, the wolves absent). Statediff 0 both ways.
- Open (reachable; why the switch stays opt-in):
  - Replay pins: State_PlayRandomAnimation's `animations.GetRandom()` (ArrayEx.GetRandom) is not in
    the capture's rand.jsonl, so ours draws it unpinned (27879's 2nd Random idle picks another
    clip). Fix path: pin each entry's draws from its gen2_state `s0` (shared with basic animals).
  - 27878's 2nd roam: destination 25 m off with every tagged draw equal (not traced yet).
  - Invoke order without lockstep (push 19); livestock's montage step (push 20).
  - Wolf eating: predator_hunt.rs Kill hooks order, `IsDead()` after Hurt; predator_tick.rs
    DroppedItem amount/DestroyItem; detect.rs asleep body / HeadDispenser.SourceEntity.
  - An invoke body's guards: no noise/fire (predator_guards.rs:89/96).
  - restore: a broken record's clip frames; a root-motion entry clip's moves.
- Proof: default A/B A out/bin/5aebabdb3 (the switch, = p21 bytes), B out/bin/3164c26e2: control 2011
  same; A/B 228/228, 2011 same, 0 DIFF, statediff 0; server vectors 2007 pass / 211 known / 0 fail.
  Opt-in: tools: scratch ab-wolf.sh (a wrapper sets RSF_REGRESS_SERVER="+rsf.wolf.live 1"), then
  `replay aicmp` / `replay firstdiv out/botfarm/ai9/r3 <last dir>`.

## Push 21 (197486935): CL_StopMontage on PlayServer's interrupt (item 6, behaviour)

- env.rs `play_server`: a current (so playing: `current` is Some only while playing) clip is
  stopped as StopServer(current, interrupt: true) (RootMotionPlayer.cs:254-257, 311-326): cancel,
  unpause, then `CL_StopMontage` to the network group, before `CL_PlayMontageDelayed`. Shared by
  basic animals, critters, predators and livestock (its Host).
- Proof: A out/bin/4930b5de2, B out/bin/197486935, base at 197486935: control 2011 same 0 DIFF;
  A/B 228/228, 2011 same, 0 DIFF, statediff 0. No regress entry plays over a still-playing clip
  (ai8-roam2 sends 129 CL_PlayMontageDelayed, 31 CL_StopMontage, unchanged), so no byte to trace.

## Push 20 (315ba6e4d + 4930b5de2): PlayServerTick's slot (item 5, behaviour)

- brain/montage.rs (montage_tick + root_motion_tick moved out of host.rs): PlayServer's
  `InvokeRepeating(PlayServerTickAction, 0, 0)` (RootMotionPlayer.cs:264) and StopServer's
  `CancelInvoke` (:318) are `Host.montage_invokes` (env.rs play_server / stop_montage, the clip's
  end), landed by tick.rs `land` as QueueAdd/QueueRemove of key (owner, `RootMotionPlayer.PlayServerTick`)
  under lockstep (repeat 0 → NaN due, every frame: InvokeHandlerBase.DoTick; det-invokes logs NaN
  dues too); invoke_actions.rs arm → `montage::run`. Without lockstep `land_due` in
  run_late_invokes after the predators' invokes (order TODO(exact), as push 19's settled item).
  So vanilla's order holds: FSM, agent, NPCNetworking send, then the step (a root-motion move
  lands after the send). Livestock keeps its own step (TODO(exact) livestock/mod.rs).
- Gotcha (4930b5de2): `run` lends the parts without take/insert of Brain; the first cut's
  take + insert moved the table row and reordered next pass's brains (randlog same draws,
  swapped order in 8 ai entries; ours/aitrace in 13).
- Proof: A out/bin/cb7d0f59e, B out/bin/4930b5de2, base at 4930b5de2: control 228 same (cached
  keys); A/B 228/228, 1912 same, statediff 0; only det-spawns.jsonl (99×), all site shifts
  (schedule/invokes.rs:32-35, +1 line). No regress byte moves: basic animals' clips are in place,
  wolves pinned.

## Push 19 (cb7d0f59e): the four to-checks (item 4)

- Bark/Howl closure (fixed, pure): IL (`ilspycmd -il`, DOTNET_ROLL_FORWARD=Major; rsre wildcards
  ordinals) has both as `State_{Bark,Howl}/<>c__DisplayClass1_1::<OnStateEnter>b__0`; InvokeLog
  logs `<>c__DisplayClass1_1.<OnStateEnter>b__0` (det-invokes.txt format, as BoatAI's), which
  census.rs `ported_name` passes through. predator_invoke.rs `CLOSURE` is that name.
- Invoke order outside lockstep (settled, not Wolf2's): without `+rsf.lockstep` the server keeps no
  InvokeHandler list at all (invoke_handler.rs: lockstep only; `entity::invoke` one-shots), so every
  system's invokes share that model. Named open for `rsf.wolf.live` (live, non-lockstep only).
- Restored predator state (wrong, see § Live switch: reached in ai9-bears): vanilla saves no FSM state (Wolf2FSM.InitShared
  `SetState(state_Nothing)` + SetFsmActive, Wolf2FSM.cs:342-343; ours `predator::start` when
  `current` is none). The gap is replay-only (restore.rs re-enters HerdTap `gen2_state` records for
  `Fsm<Host>` only): no regress source has a wolf2 record (tap.jsonl grep). Needed with the first
  wolf capture.
- Player Known fields (settled, unreached): `sprinting`/`ducked`/`estimated_speed`/`protection`/
  `velocity` are read only by State_FastSneak.SetSpeed, State_DeadlyAttack.DoDamage (tiger) and
  State_AttackWithTracking.DoDamage (`doesStrafeDodge`; tiger/croc); Wolf2's Attack is State_Attack.
  `combat` for non-Combat entities: CanTarget admits only non-NPC players and IsNpc (SenseComponent.cs:1306-1336).
- Proof: A out/bin/74080ab49, B out/bin/cb7d0f59e, base at cb7d0f59e: control 2011 same 0 DIFF;
  A/B 228/228, 2011 same, 0 DIFF, statediff 0.

## Push 18 (598b7737b): NPCEncounterTimer → EncounterEndTrans (item 3, behaviour)

- brain/encounter.rs: `Parts.encounter` (rsf-ai `Encounter`, giveUp 120 = every hosted class in
  truth gen2.json; Crocodile 60, Tiger/Panther 300 once hosted). `tick` in tick.rs after `perceive`,
  before the FSM (RunJob, FSMComponent.cs:20-24), when queued: FindTarget (host.rs `find_target`,
  shared with `Host::find_target`), SecondsSinceAttacked, rate 12 mounted non-NPC player / 4
  `Trans_TargetIsNearFire.Test` (rsf-ai `guards::near_fire` split out; FindFire + HasPlayerSpokenNear
  over the world) / 1. Attacked < 5 s: each initial ally's StartTimer; giving up: own
  EncounterEndTrans, then each ally's GiveUp (+ its EncounterEndTrans), inline on the ally's Brain
  (`with_ally`; vanilla's `GetComponent<NPCEncounterTimer>()` calls).
- `Handles.encounter_end`: BasicAnimalFsm's (BasicAnimalFsm.cs:103), Wolf2's (Wolf2FSM.cs:111);
  critters none. TODO(exact): TigerFSM / CrocodileFSM handles.
- Proof: A out/bin/4f2329d39 (= ccf6c43cc's code), B out/bin/598b7737b, base at 598b7737b: control
  2011 same 0 DIFF; A/B 228/228, 1783 same, statediff 0, only coverage.json (228×): instrumented
  5468→5469, NPCEncounterTimer.Tick hit where brains tick; ai8-hunt loses a SenseComponent.Forget
  hit: the encounter's FindTarget now clears an untargetable target (memory.remove, as
  Host::find_target) before the next sense tick's `target_look` would forget it, vanilla's order.

## Push 17 (4f2329d39): TickHearing + noise sources (item 2b, behaviour)

- detect.rs `run`: TickHearing (SenseComponent.cs:1114-1156) first, each noise heard →
  `critter::Hearing::on_heard_noise` (CritterAnimal.OnHeardNoise: lastLoudNoise on ≥ Medium);
  SimulateSighting inside rsf-ai `tick_hearing`. Hearing ranges: Bear/Boar/Chicken/PolarBear/Stag 0;
  Crabs/Rabbit/Wolf2/Jellyfish 50; Squirrel 25. Livestock stays 0 (TODO(exact), no records).
- brain/noise.rs sources (vanilla call points): BaseProjectile.CLProject :1668 (guns/fire.rs; new
  `attachments::is_silenced` = BaseProjectile.IsSilenced, truth `isSilencer`); BallistaGun
  SERVER_OnProjectileFired :1067 (last); BaseMelee.CLProject :406 (throw.rs, truth `canAiHearIt`:
  false on all 56 melee prefabs this build); BaseMelee.DoAttackShared :445 (inside DoHitEffects,
  weapon alive); BasePlayer.OnProjectileAttack :9360 (attack.rs, after the effects; `hitInfo.Weapon`);
  TimedExplosive.Explode :461 (inside the damage block, creator alive); ServerProjectile.ProcessHit
  :202 (after the impact's Explode; the projectile's net id, it is killed by then). Voice moved here.
  rsf-ai: `HitWeapon`, `on_projectile_hit`, `on_npc_weapon_shot`, `on_weapon_thrown`, `on_melee_hit`.
  TODO(exact): NpcShootingComponent.Update's OnNpcWeaponShot (unported), CLEntityThrow (no throw).
- Test: managers.rs `projectile_hit_noise_follows_the_weapon`.
- Proof: A out/bin/920c91982, B out/bin/4f2329d39, base at 4f2329d39: control 2011 same 0 DIFF;
  A/B 228/228, 1659 same, statediff 0, no randlog diff. Traced: det-spawns.jsonl 124× = kill
  `site` line shifts only (melee/mod.rs 296→299, explosive/mod.rs 249→251; 0 non-site lines);
  coverage.json 228× = instrumented 5467→5468 (the IsSilenced probe) + IsSilenced hits where guns
  fire (e.g. ai9-bears). No replay entry reaches a live brain that hears: animals are pinned.

## Push 16 (a56d55c0c): NpcFireManager + NpcNoiseManager (item 2a, pure)

- animal/brain/hazards.rs: `Ai.hazards` = `Managers {food, fire, noise}`; `Pass.hazards` is the
  pass's loan (`lend`/`take_back`/`with`/`with_read`, as push 14's food). `tick` at
  ServerMgr.cs:1258 "NpcManagers.Tick" (brain `frame`, after the Pass guard, before the FSM queue):
  Fire then Noise Tick, `Random.Range(4,6)` via `crate::rand::range` on census keys
  "NpcFireManager.Tick" / "NpcNoiseManager.Tick" (rsf-ai noise site renamed to match). `late` =
  RemoveOldNoises after the queue (InvokeRepeating 0/0 in LateUpdate; only TickHearing reads noises).
  TODO(exact): NpcCoverManager.Tick.
- fire.rs hooks: flags_port `npc_fire_add/remove` (OnFlagsChanged OnFire, BaseEntity.cs:1664-1680;
  the dead `NpcFireManager` resource removed); `OvenEnv::npc_fire` in rsf-deploy Start/StopCooking
  when hasOpenFlame (BaseOven.cs:774/808); kill.rs Remove (DoServerDestroy :3258); Move at the
  start of both `transform_changed` (:3138), TorchWeapon.UseFuel (owner item), FlameThrower.FlameTick
  (before ReduceAmmo, :417); rpc_server BroadcastSignalFromClient → OnReceivedSignalServer (:3562,
  before Chainsaw's override body). `fire::seed` at Ai's insert: OnFire entities (Load's
  OnFlagsChanged, :4993-4999) then queued open-flame ovens (PostServerLoad StartCooking), net id order.
  TODO(exact): BasePlayer.NetworkPositionTick's Move (network.rs), BowWeapon.UpdateFireFlag unported.
- voice.rs: OnVoiceChat after the relay (BasePlayer.cs:15256): recent voice + a Low noise.
- Senses: detect.rs `run` = TickFoodDetection then TickFireDetection (TickHearing TODO(exact), 2b);
  `perceive` returns onFireMelee; predator_tick triggers Wolf2's `fire_melee` before the FSM tick
  (Wolf2FSM.cs:105-109; Tiger TODO(exact)). Predator guards: FindFire (SenseComponent.cs:1252),
  HasPlayerSpokenNear(owner, player, 16) (Trans_TargetIsNearFire.cs:27).
- Test: animals.rs `an_entity_on_fire_is_in_the_fire_grid_until_killed_and_the_managers_tick`.
- Proof: A out/bin/03721a5f5, B out/bin/a56d55c0c, base at a56d55c0c: control 2011 same 0 DIFF;
  A/B 228/228, 1985 same, statediff 0. Traced: randlog.jsonl 13× (ai5-ai12) = only new B lines at
  NpcFire/NoiseManager.Tick (12-19 each, own stream) + the `i` index shift; with those dropped and
  `i` ignored, 0 lines differ. det-spawns.jsonl 6× = kill `site` net_position.rs:94→95 (line shift)
  only. coverage.json 7×. Vectors: rsf-server 2007 pass / 211 known / 0 fail; rsf-deploy 1095 / 0 fail.

## Push 15 (789d9fc77): TickFoodDetection + FindFood (item 1, part 2)

- rsf-ai: `Prefab.detect` (life/vision.rs `detect`: SenseComponent noiseRangeMultiplier,
  hearingRange, foodDetectionRange, fireDetectionRange; defaults 1/50/30/20). `Sight::tick_with`
  runs a `detect` step before ForgetOldAttackers (SenseComponent.cs:849-853 order).
  `DetectEnv::corpse_source_team` + `Senses::in_same_team_as` (own-kill check).
- rsf-server animal/brain/detect.rs `ServerDetect` (sight + agent + navmesh): IsFoodImmobile =
  PhysxBody asleep (no body: asleep, TODO(exact)); corpse_source_team None, TODO(exact): HeadDispenser
  SourceEntity is not in the truth dump. Predator `find_food` / `ignore_food` / `water_factor` wired;
  `known_of` fills food kind + item amount. Livestock records have no SenseComponent ranges: all 0,
  TODO(exact).
- Proof: A out/bin/9adc83b38, B out/bin/789d9fc77, base tree at 789d9fc77: control 2011 same 0 DIFF;
  A/B 228/228, 2011 same, 0 DIFF, statediff 0 (out/gen2fsm/ab/sum-p15.txt). Vector bench 32/0/3.

## Push 14 (cf9141a82 + merge f365a2c59): food grid (item 1, part 1)

- rsf-server animal/brain/food.rs: `Ai.food` = rsf-ai `FoodManager`. Hooks (vanilla call points):
  Add at `lifecycle::server_init` (BaseCorpse.ServerInit, every corpse) and WorldItem.InitializeItem
  (world_item.rs `drop_turned`, weapons/world_object.rs, rehydrate.rs `world_item` = Load); Move at
  item_physics/net_position.rs and entity/position_net.rs `transform_changed`, after the base; Remove
  at kill.rs `destroy` after the children (DestroyShared / DoServerDestroy → DestroyItem; pickup,
  merge and RemoveFromWorld kill in the same call). `food::seed` at Ai's insert: Ai comes after
  `init_restored`, so the boot's food is added then, in net id order (= the restore's Spawn+Load order).
- Gotcha: the brain pass (mod.rs `frame`) and predator_invoke.rs `invoke_body` hold `Ai` out of the
  world while ragdolls and bites land. `food::lend` moves the grid onto `Pass` (the existing pass
  resource, now `{at, food}`) and `take_back` returns it; hooks look at Pass's loan first
  (predator_inline puts a lent-out Ai back). Re-inserting Ai around the lands was rejected: hurt.rs
  and livestock `with_animal` would then run their Ai branches for in-pass bites (behaviour change).
- `ItemDefinition.meat` from items.json `Traits`: no 26139947 item has Meat, so DroppedItem food is
  dead code this build; corpses are the only food.
- Test: animals.rs `a_corpse_dropped_inside_the_brain_pass_is_food_until_killed`.
- Proof: A out/bin/80781b7f9 (= ca34914bb), B out/bin/cf9141a82, base tree at cf9141a82: control
  1966 same 0 DIFF; A/B 223/223, only coverage.json (223×), statediff 0 (out/gen2fsm/ab/sum-p14.txt).
  kill.rs changed on master too: merged, prepush on the merge.

## Push 13 (80781b7f9): root motion (item 5)

- rsf-ai: `AnimEnv::play_rm(rm asset name)`; `PlayAnimation.rm` (bodies.rs `play(r, rm)` keeps the
  RMD name `Animation.name`; Hurt's StrongHitL/R/WeakHit are RMD names). `root_motion::CurveEnv`
  (curve_eval/len) split out of RootMotionEnv so `Step`/`SeedMotionAccumulators` run on curves only.
  `MotionCurves::data(rm, in_place)` builds a RootMotionData whose CurveId = `Curve::of` index.
  `Prefab::root_motion_clip(rm)` (in-place clip from `<f>.inPlaceAnimation.*`),
  `Prefab::root_bone_local_z_offset` (`AnimPlayer.rootBoneLocalZOffset` of the gen2 InitShared record).
- Host: `Clip.rm: Option<Box<PlayServerState>>` (mod.rs); env.rs `play_root_motion_data` =
  TakeFromPool(rmData) at the agent pose + PlayServer; host.rs `root_motion_tick` steps it, mirrors
  elapsed/playing into `Clip.m`, and moves via one unbatched `Moving::move_by` (1-agent slice, fresh
  TransformBatch: vanilla's batch is inactive outside path following) + `store_rotation`.
  `RmCurves` (host.rs) evaluates as predator_kinds.rs `curve`. predator_env.rs `track` now ports
  RootMotionPlayer.Track inline (tiger/croc). GroundEnv is now `{physics, dt}`.
- Truth: Gen2Dump.cs adds `rootMotionPlayer`; staged out/truth-stage/gen2fsm/run/gen2.json (world 1/1000,
  clone 26139947-gen2fsm, port 29560): identical to out/truth's but for that key (jq -S diff). Install
  after acceptance: backup + cp/mv; consumers ignore the key (MotionCurves reads `rootMotion`).
  Offsets: Crocodile -1.14, every other prefab 0.
- ai-gen2-init: `AnimPlayer.*` keys; replaces records in place; no longer drops the class's team line
  (it used to: `ours` matched the `--teams` lines too). Re-ran for Wolf2 and Jellyfish: only the new key.
- Unreached live (predators pinned): pure. Livestock's rmData plays stay in place
  (TODO(exact) livestock/prefab.rs).
- Proof (pushed ccb806b4d): A = master 3a62f848c (out/bin, run via a cd wrapper into rf-gen2fsm-base at
  3a62), B = out/bin/80781b7f9. Control A/A 223/223, 1967 same, 0 diff (out/gen2fsm/ab/control-p13.txt).
  A/B 223/223, only coverage.json differs (223×, the new `root_motion_tick` hit), statediff 0
  (ab-p13.txt). prepush PASS at 80781b7f9 and ccb806b4d. Clone removed.
- Next: item 1 food (plan in "Reached and open"), then fire/noise, encounter, to-checks, `rsf.wolf.live`
  (convars.rs AiConvars + mod.rs `prefab_of`/`live_class`; regress args are run.rs `ai_args`).

## Item (c): inline OnAttacked at the call point (c49c6347e; accepted)

Vanilla: State_AttackUnreachable.SetPhase(Attack) calls `baseCombatEntity.OnAttacked(35, Bite, Owner,
ignoreShield: false)` inside OnStateUpdate (State_AttackUnreachable.cs:105-108); OnAttacked builds
`HitInfo.Init(attacker, this, …)` with `PointStart = attacker.transform.position` (HitInfo.cs:285-292)
and the shield test reads `attacker.transform.position/forward` (BaseCombatEntity.cs:1228-1250).
After it in the same tick only the end transitions / next state's enter can read the target
(fsm/run.rs: transitions before update, end transitions after; only when the leap ends this update).
Ours today lands it after the brain is back, after the tick's own sends (predator_tick.rs `land`).

Steps at the call, each against vanilla's order (one shared helper on the host, no copy):
1. Lend back what the hurt path reads: rand (`give_back_detached`), TerrainLayers, Ai into the world.
   Ours-only artifacts: vanilla's world is whole during the call. Re-taken after.
2. Leap pose as state only: set the attacker's Transform to the agent pose for the call, restore it
   after. Vanilla's state wrote `Owner.transform` already; its position send is deferred (agent tick /
   frame-end update), so `place` (which sends position + group change, place.rs:29-32) is NOT run.
3. RPCs queued earlier this tick (`host.sends`): sent before the call. Vanilla's ClientRPC writes at
   once (BaseEntity.cs:2671-2680 → ClientRPCSend `write.Send`).
4. Flags queued earlier this tick (`host.flags`): applied before the call with `flags::set`
   (start_set_flags SendNetworkUpdate = state + QueueUpdate, no send). Vanilla's SetFlag →
   SendNetworkUpdate only queues (BaseNetworkable.cs:777-797), so the queue order (attacker's update
   before the target's hurt update) needs it; nothing is sent early.
5. The existing Effect::Attacked landing (shield, HitInfo from the leap pose, melee::on_attacked).
6. Re-take the lends; refresh `Known` of the target (`known_of`) for the end transitions/enter.
- TODO(exact) left: the attacker's own Brain is out of its entity during the call (it is ticking).
- Basic-animal bite: the delayed `Owner.Invoke(DoDamageAction)` lands in InvokeHandler's LateUpdate
  slot (bite.rs `land_due`): same as vanilla, no gap. The immediate `ScheduleDamage → DoDamage()`
  (no Animation or DamageAtClipFraction ≤ 0, State_AnimalBite.cs:100-105; ours `bite_now`, landed
  after the tick's sends) has the same gap; unreached: every bite record (Bear, PolarBear, Boar)
  has an Animation and fraction 0.35. It takes the same helper.
- No lifetime: `Graph` stores `Fsm<Predator>` in a Component ('static). Instead predator_tick.rs
  `tick` swaps the World itself (and `mem::take`s `Ai`) into the Predator for `fsm.tick`, leaving a
  kept thread-local stand-in (~0.9k instructions/tick; a fresh `World::new` + drop was ~27.6k).
  Invokes get no world: their effects still land after the invoke.
- A/B can't see it: `prefab_of` gives no predator a brain until the live switch.
- Then the live switch: drop `is_predator` from `prefab_of`/`live_class` (mod.rs); A/B all,
  trace every changed entry with aicmp/firstdiv/statediff.
- ScientistNPC2 bench brain: done (push 23). Next: `task port:queue -- ai`.
- After the fix-speedup wave lands: merge master (ab-bytes cache makes controls cheap).

## Files read (push 13)

- Vanilla: RootMotionPlayer.cs (all: Step :150-193, PlayServer :243-265, PlayServerTick :272-297,
  Track :299-310, StopServer :311-326); NpcFoodManager.cs (all); SenseComponent.cs:836-856,
  1185-1300; NPCEncounterTimer.cs (all); FSMComponent.cs:16-35; RustNavMeshAgent.cs:2030-2043, 2903-2925.
- Ours: rsf-ai root_motion.rs (all), montage.rs, motion_curves.rs, prefab.rs:15-230, agent/moves.rs:140-290,
  agent/tick.rs (all), hazards.rs:140-204, encounter.rs; rsf-server host.rs, env.rs:25-80/150-250,
  predator_env.rs:200-261, predator_ground.rs, predator_tick.rs:100-135, corpse_port.rs, animal/corpse.rs:70-100.

## Files read (push 8-10)

- rsf-server brain: tick.rs (all), host.rs (Host, lend), predator.rs, predator_env.rs,
  predator_kinds.rs, predator_guards.rs:100-163, predator_hunt.rs:1-160, bite.rs, sight.rs:77-207,
  networking.rs, critter.rs:70-107 (release_pause, set_flag writes critter Part: don't use for wolves).
- entity: invoke_tick.rs, invoke_actions.rs, invoke_handler.rs:14-228.
- rsf-ai: vision/mod.rs:1-205, sense/allies.rs, predator/dispatch.rs, bodies.rs, mod.rs (start
  at :239), fsm/states/{attack,circle,reachable,unreachable}.rs, root_motion.rs:1-80.
- Vanilla: SenseComponent.cs:518-560, 767-830; InvokeHandler.cs:49-86; BaseCombatEntity.cs:705-720,
  1228-1250; BasePlayer.cs:13900 (DoPush); State_Attack.cs:40-75; State_AttackUnreachable.cs (all);
  RustNavMeshAgent.cs:987-1030, 2563-2600 (pausingSources); Wolf2FSM.cs:342, JellyfishFSM.cs:71,
  SeaTurtleFSM.cs:193.

## Files read (push 7)

- rsf-ai fsm/states: anim.rs (PlayBase/PlayAnimation/PlayAnimLoop), attack.rs (Attack, AttackWithTracking,
  DO_DAMAGE), react.rs (Hurt, TurnToTarget), predator.rs (PredatorEnv, bark/howl/wolf_hurt enter),
  circle.rs (Circle, CircleDynamic, UPDATE_BURST/END_BURST/UPDATE_ANGLE), food.rs, reachable.rs,
  movers.rs (plain, take_payload), generic.rs (OwnerEnv, roam_reset, DriftEnv); guards.rs (GuardEnv).
- rsf-ai animal: chase.rs (MoveToTarget, Flee), bodies.rs (record builders, now pub(crate)), env.rs (AnimalEnv).
- rsf-server brain: predator_env.rs (Known, Effect), predator_kinds.rs, predator_hunt.rs (FoodWrite),
  guard_env.rs (host GuardEnv stubs), bite.rs:44 (bite_at slot, InvokeHandler doc),
  entity/invoke_handler.rs (Key, invoke_closure, cancel_invoke), entity/invoke_tick.rs (do_tick, visit_order).
- Vanilla: State_Growl/ApproachFire/FleeFire/Intimidated/PlayRandomAnimation/PlayAnimationRM, State_Flee.OnStateEnter,
  State_MoveToTarget.OnStateEnter, State_MoveToLastReachablePointNearTarget update/exit, BlackboardComponent.Increment (30 s).

## Older plan (push 6+: live predators)

1. Envs done (push 6: `HuntEnv`; food writes queue as `FoodWrite`, predator_hunt.rs; `AnimalEnv`
   via the shared `animal_env_to_host!`). Food is unreached until `Senses.FindFood` (NpcFoodManager)
   is ported; shore/height/`CanSee` need host maps. Next: body dispatch
   (`fsm::Host` enter/update/exit, the predator-only guards), invokes landing, the tick wiring
   above, InitShared `SetState`/`SetFsmActive`. Fire, food, view cone and root motion are the heavy leaves.
2. Turn live wolves on only when no reached body has a TODO(exact). A/B all 204 entries; trace every
   changed entry with aicmp (ai8-hunt, ai12-hunt carry wolves).
3. Then ScientistNPC2's senses, then port:queue (MeshCache.TryGet/Get, AIInformationGrid.GetIndex,
   CH47AIBrain …).
