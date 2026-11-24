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
    clip its length via `Prefab::clip_length`. TODO(exact): a RootMotionData's root motion.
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
  data/ai classes, so the Sci2 bench brain needs its own attach. Next item.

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

## Next (push 8+)

- Push 8 (invokes): `Invoke` needs the invoking state's name (a `DoDamage` delegate is bound to
  its state: Attack vs AttackWithTracking body), and `Predator.invokes` must persist on `Graph`
  between ticks (Predator lives only for a tick). Actions: DoDamage, UpdateBurst/EndBurst/
  UpdateAngle (CircleDynamic), StartRagdoll/KillOwner (Dead), ally Bark/Howl calls.
- Port State_AttackUnreachable (202 lines) before the live switch: Wolf2 reaches it.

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
