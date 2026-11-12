# Gen2 animal AI — brain map (build 26139947)

Recon for porting the decision layer. `G/` = `out/decomp/26139947/src/Assembly-CSharp/Rust.Ai.Gen2/`,
`A/` = `out/decomp/26139947/src/Assembly-CSharp/`. Semantics paraphrased; cite, never copy.
Census = `out/census/26139947.json` (64-min bot run). Livestock (`LivestockAnimalFSM`) out of scope.

## 1. Which FSM each animal runs

FSM is a separate `FSMComponent` subclass on the prefab; entity classes only *soft*-require it
(`SoftRequireComponent`, editor hint), so the authoritative mapping is prefab data.

| prefab (truth entities.json) | entity class | FSM (hint / evidence) | census InitShared |
|---|---|---|---|
| Bear, Bear_Tutorial, PolarBear, Boar, Stag, Chicken(.tutorial) | Bear/PolarBear/Boar/Stag/Chicken : BaseNPC2 | BasicAnimalFsm (`G/Bear.cs:3`, `PolarBear.cs:3`, `Boar.cs:3`, `Stag.cs:3`, `Chicken.cs:5`) | BasicAnimalFsm 97 (Chicken.ServerInit 46 of them) |
| Wolf2 | Wolf2 : BaseNPC2 | Wolf2FSM (`G/Wolf2.cs:3`) | 17 |
| Tiger, Panther | Tiger/Panther : BaseNPC2 | TigerFSM (`G/Tiger.cs:3`, `Panther.cs:3`) | 5 |
| Crocodile | Crocodile : BaseNPC2 | CrocodileFSM (no attribute: prefab only) | 2 |
| Rabbit, Squirrel, Frog, Crabs, Crab_Single | X : CritterAnimal : BaseNPC2 (`CritterAnimal.cs:11`) | CritterAnimalFSM or its subclasses (Rabbit/Squirrel/Frog/CrabsFSM): Rabbit/Squirrel/Frog/CrabsFSM by name, prefab only — §3c | CritterAnimalFSM 51 (= CritterAnimal.ServerInit 51) |
| Jellyfish, SeaTurtle | : SwimmingNPC : BaseNPC2 (`A/Jellyfish.cs`, `A/SeaTurtle.cs`) | JellyfishFSM 8 / SeaTurtleFSM 7 (critter queue) | |
| Cow/Bull/Calf, Sheep/Lamb | : LivestockAnimal | CowFSM (`G/Cow.cs:11`, `Sheep.cs:12`) → LivestockAnimalFSM | 16 (out of scope) |
| Scientist2(.Heavy/.Shotgun) | ScientistNPC2 | Scientist2FSM* | 41 (not animals) |

Truth gap: `out/truth/26139947/components.json` lists only `Spawnable` on animal prefabs — no
FSMComponent/SenseComponent/RustNavMeshAgent/RootMotionPlayer data. The truth mod must export them (§5).
Bot-run calls: Roam enter 9527, Idle/Sleep enter 6918, MoveToTarget enter 1043, Flee 404, Bite 182, Dead 74; Basic Hurt 125 / OnDied 43, Wolf Hurt 30, Tiger 20, Croc single digits.

## 2. FSMComponent runtime

**Driver.** `ServerMgr.Update` (`A/ServerMgr.cs:873`) runs every server frame, after
`RustNavigation.Tick` (:1238) and the NPC managers (fire, noise `NpcNoiseManager.Tick`, cover; :1258–1271):
1. `FSMComponent.defaultWorkQueue.RunList(ai.fsm_frametime=1 ms)` (:1281–1283)
2. `CritterAnimalFSM.critterWorkQueue.RunList(ai.critters_frametime=0.2 ms)` (:1293–1295;
   critters + SwimmingNPCFSM use it: `G/CritterAnimalFSM.cs:293,301,303`, `SwimmingNPCFSM.cs:236`)
3. `SwimmingNPC.swimQueue` (movement).
`PersistentObjectWorkQueue.RunList` (`src/Rust.Global/PersistentObjectWorkQueue.cs:41–81`): round-robin
over a `ListHashSet`, resuming at `currentIndex`, stopping after one full lap **or when the wall-clock
stopwatch passes the budget** → which NPCs run in a frame is wall-clock dependent (nondeterministic;
pin or run all). `RunJob` (`FSMComponent.cs:16–34`) per NPC, if entity valid and `isRunning`:
`Senses.Tick()` → `NPCEncounterTimer.Tick()` → `FSMComponent.Tick()` → `NpcBarkComponent.Tick()` →
`NPCNetworking.Tick()`.
**Tick gate** (`FSMComponent.cs:259–314`): return if `Time.timeAsDouble < nextRefreshTime`; else
`nextRefreshTime = now + (Senses.ShouldRefreshFast ? 0 : 0.5)` (:105–115, :267). `dt = now − LastTickTime`
(first tick lazily seeds LastTickTime = now → dt 0; `SetFsmActive(true)` nulls it, :212). Census: RunJob
90.0 M vs real FSM ticks 1.68 M → nearly all animals tick at 0.5 s; senses/encounter/networking run every frame.
`ForceTickOnTheNextUpdate` (:250) zeroes `nextRefreshTime` (next frame ticks).

**Tick body.** `OnTicked(dt)` hook; clear same-frame history; if a deferred state change is pending, apply it
and stop. Else:
1. Tick transitions: ancestry list **root → leaf** (`FSMStateBase.FindAncestry`, `FSMStateBase.cs:81–93`);
   per state, `transitions` in **add order**; lazy `Init(owner)`; first `Evaluate` true and not an
   *inherited self-transition* (dst == current but declared on an ancestor, :355–362) → `TakeTransition`, return.
2. `CurrentState.OnStateUpdate(dt)` → status.
3. `EvaluateEndTransitions(status)` (:316–353): skip if None; ancestry root→leaf, `endTransitions` in add
   order; entry matches if its mask is Success|Failure (`AddEndTransition`) or equals status
   (`AddFailureTransition` = Failure only); optional guard transition evaluated; take first → also
   `ForceTickOnTheNextUpdate`.

**SetState** (`:382–488`): `RedirectStateChange` hook; history += new; if > 3 changes this tick
(`maxStateChangesPerTick`) the change is **deferred** to the next tick (:392–410). Otherwise:
- exit: for each ancestor of the *old* state root→leaf: `OnStateExit()` on every endTransition guard then
  every tick transition (add order); then **only the leaf** `CurrentState.OnStateExit()`.
- `CurrentState = new`.
- enter: for each ancestor of the *new* state root→leaf: `OnStateEnter()` on every endTransition guard then
  every tick transition; then leaf `OnStateEnter(payload)`; payload disposed; if status ≠ Failure,
  `takenBy.OnTransitionConfirmed`; then `EvaluateEndTransitions(status)` immediately (chains in-frame).
- Parent states are pure containers: they never get OnStateEnter/Exit/Update; their transitions do get
  OnStateExit/OnStateEnter on **every** change below them (even sibling-to-sibling). **This is the RNG
  hot spot:** `Trans_RandomChance` (`Random.value`, `Trans_RandomChance.cs:16`) and
  `Trans_ElapsedTimeRandomized` (`Random.value`, `Trans_ElapsedTimeRandomized.cs:17`) draw in
  `OnStateEnter`, so every state change draws once per such guard in the new state's ancestry, in
  ancestry/add order, *before* the state's own enter draws.
- `TakeTransition` (:369–380): `transition.OnTransitionTaken(from,to)` before SetState (Trans_Cooldown
  stamps here unless `onlyWhenStarted`).

**Transitions** (`FSMTransitionBase.cs`): `Evaluate = Inverted ? !inner : inner`; `~t` flips `Inverted`
in place (mutates!); `a & b` → `Trans_And{a,b}`, `a | b` → `Trans_Or{a,b}` (short-circuit, add order;
`Trans_And.cs`, `Trans_Or.cs`); composites forward Init/OnStateEnter/Exit/Taken/Confirmed to children in
order (`Trans_Composite.cs`). `AddTickBranchingTrans` adds `(shared & t2 → dst2)` before `(shared → dst1)`.
`FSMSlowTransitionBase` (`FSMSlowTransitionBase.cs:24–33`): result cached 1.0 s on `Time.timeAsDouble`
(only refreshed when actually evaluated — And short-circuit skips it).

Generic guards: ElapsedTime (stamp on enter, `now ≥ start+Duration`); Cooldown (`now − lastTaken ≥ cooldown`,
never-taken = true); Triggerable (latched, cleared on enter/exit, payload copied out once); TriggeredWithin
(`now − lastTrigger ≤ Window`, reset on enter/exit); Dead (true, logs); HasBlackboardBool/CounterGte; Lambda; AlwaysValid.
**Active/sleep.** `SetFsmActive` (`FSMComponent.cs:205–220`) adds/removes from the queue. Callers: each
FSM's `InitShared` end (e.g. `BasicAnimalFsm.cs:194`), `NpcSleepingComponent.cs:65`, NavStress, DestroyShared.
`NpcSleepingComponent` (`NpcSleepingComponent.cs:17–20,52–74`) registers with the `AIInformationZone` at
its position (no nearest-zone fallback) and toggles `SetFsmActive(!sleep)` + disables behaviours +
`limitNetworking` when the zone sleeps (`ai.sleepwake`, WakeAIZ triggers, `A/AIInformationZone.cs:220–238`).
Census: NpcSleepingComponent.InitShared 41 = Scientist2 count → **animals never sleep**; SetFsmActive 307
calls ≈ inits + destroys. No distance LOD: every animal ticks (subject to the wall-clock budget).
**Senses gate the FSM rate:** FSM interval is 0 (every frame) while `Senses.ShouldRefreshFast`
(a non-NPC player was in the last sense query, or the target is a player; `SenseComponent.cs:439–453`), else
0.5 s. Near players the FSM ticks per server frame → dt and state timing are frame-rate dependent.
**Save/load.** No FSM state is saved: InitShared rebuilds the graph and `SetState(WaitForNavmesh)` on every
spawn/load (`BasicAnimalFsm.cs:193`). Montage, cooldown and timers start fresh after a load.
**Time.** All FSM timing is `Time.timeAsDouble` (frame start); `dt` is FSM-tick dt (≈0.5 s), not
`Time.deltaTime`. Montage playback steps on `Time.deltaTime` every frame (`RootMotionPlayer.cs:278`, via
`InvokeRepeating(…,0,0)` :264) — frame-rate dependent end time.

## 3. States and transitions

### 3a. BasicAnimalFsm (`G/BasicAnimalFsm.cs`) — bear, polar bear, boar, stag, chicken

Graph built in `InitShared` (:76–196). Indent = child. `T:` tick transitions, `E:` end (Success|Failure),
`F:` failure-only, in add order.

```
Root
├ Alive               T: →Dead [DeathTrans: Triggerable_HitInfo]   (+ DebugMoveTo, :192)
│ ├ WaitForNavmesh    T: →Roam [IsNavmeshReady]
│ └ OnNavmesh         T: →WaitForNavmesh [!IsNavmeshReady]
│   ├ Passive         T: →Flee [IsAfraidOfTarget & HasTarget]
│   │                 T: →Chase [HasTarget & !IsInWater_Slow(1m) & !IsTargetInWater]
│   │ ├ Roam          F: →Dead [Trans_Dead]   E: →Sleep [RandomChance(sleepChance)]   E: →Idle
│   │ ├ Sleep         E: →Roam
│   │ └ Idle          E: →Roam
│   ├ Combat          T: →Cooldown [!HasTarget]  T: →Flee [EncounterEnd: Triggerable]
│   │                 T: →Flee [IsHealthBelowPercentage(fleeBelowHealthFraction)]
│   │                 T: →Flee [TargetIsInSafeZone]  T: →Flee [IsInWater_Slow(1m) | IsTargetInWater]
│   │ ├ Chase         T: →Attack [TargetInRange(attackRange, attackOffset) & Cooldown(attackIntervalSeconds) & HasStraightPathToTarget]
│   │ │               T: →Cooldown [ElapsedTime(chaseGiveUpSeconds)]  T: →Flee [!CanReachTarget_Slow]  F: →Flee
│   │ └ Attack        E: →Chase
│   ├ Cooldown        T: →Flee [IsAfraidOfTarget & HasTarget]  T: →Chase [AttackedTrans: TriggeredWithin(1s)]
│   │                 T: →Roam [ElapsedTime(cooldownSeconds)]
│   └ Flee            F: →Chase [HasTarget & CanReachTarget_Slow & !InWater(1m) & !TargetInWater]  E: →Roam
└ Dead
```
Initial `SetState(WaitForNavmesh)` then `SetFsmActive(true)` (:193–194). `EncounterEnd` fires from
`NPCEncounterTimer.onShouldGiveUp` (:102–106). Chase and Attack both: gait = chase.speed, no autobrake,
stoppingDistanceOverride = attackRange, no succeed-on-arrival (`SetCombatMovement` :216–222).
`Hurt(hit)` (:198–208): if `Senses.CanTarget(initiator)` → `AttackedTrans.Trigger()` + force tick (unless
dead). `OnDied(hit)` (:210–214): `DeathTrans.Trigger(hit)` (payload carries a pooled HitInfo copy), returns
false (entity kept alive for State_Dead).
Note Roam's Sleep/Idle choice: the RandomChance draw happens when **Roam is entered** (guards' OnStateEnter),
not when it ends.

States:

| state | enter | update | exit | RNG (order) | engine | net |
|---|---|---|---|---|---|---|
| State_Nothing (WaitForNavmesh, Cooldown, containers) | None | None | — | — | — | — |
| State_Roam (`State_Roam.cs`) | `Reset`: `Senses.ClearTarget`, `Blackboard.Clear`, heal to max if health<1 and `SecondsSinceAttacked`>120 (:145–151); remember spawnPosition (first enter); `TrySetRoamDestination` else **Failure** (→Dead via Trans_Dead!) | Success when `!Agent.hasPath` | `Agent.ResetPath` | 1) `Random.Range(distanceRange)` (:66); 2) inside `Eqs.SampleNavigablePositions`: `SampleConnectedPositions` `Random.Range(0,2π)` (`RustNavMeshAgent.cs:1821`), on native failure donut fallback `Random.Range(0,2π)` + **`Shuffle(Environment.TickCount)`** (`A/Eqs.cs:81,88,97,109`); 3) if within homeRadius: one `Random.value` per candidate (:85) | navmesh donut query (native), `IsPositionOnFavoredTerrain` (topology+biome maps), `WaterLevel.GetOverallWaterDepth`, `SamplePosition(10)`, `IsInWater`, `SetDestinationWithParams`, `SetSpeedRatio` (gait = floor(lerp(min,max,ratio))) | movement via NPCNetworking |
| State_AnimalIdle : MontageLoop (`State_AnimalIdle.cs`) | `remaining = Random.Range(Min,Max)` then play `Animations.GetRandom()` | `remaining −= dt` → Success ≤0; replay a new random clip when the clip ended | stop montage (CL_StopMontage) | Range(MinDuration,MaxDuration) (`State_AnimalMontageLoop.cs:19`), then `Random.Range(0,len)` per clip pick (`A/ArrayEx.cs:16`), again on each replay | RootMotionPlayer | `CL_PlayMontageDelayed(animHash)` (`RootMotionPlayer.cs:259`), `CL_StopMontage` (:324) |
| State_AnimalSleep : MontageLoop | as Idle with fixed `Animation` | as Idle | as Idle | Range(Min,Max) only | | same |
| State_AnimalChase : State_MoveToTarget (`State_AnimalChase.cs`, `State_MoveToTarget.cs`) | payload.entity → `Senses.TrySetTarget`; ResetPath; dest = target pos sampled on navmesh (0.5 m, then offNavmeshSampleRadius, else raw); `SetDestinationWithParams`; Failure if no target/dest | if no path: rotate toward target by `angularSpeed·dt` (`Quaternion.RotateTowards`); re-path every tick; Failure if no target | ResetPath | — | navmesh SamplePosition, SetDestination, transform rotation | |
| State_AnimalBite : AnimalChase (`State_AnimalBite.cs`) | Failure if `!Senses.FindTarget`; schedule damage: `Invoke(DoDamage, min(len/speed·DamageAtClipFraction + ai.defaultInterpolationDelay(0.1), max(0, len/speed − 0.25)))` or immediate if no clip/fraction≤0 (:100–110); play clip without pausing agent; then chase enter | chase update (Failure propagates); Success when clip ends / fallback elapsed | CancelInvoke(DoDamage); stop montage | — | Invoke timer; clip length | `CL_PlayMontageDelayed`; DoDamage: if target is BaseCombatEntity within `Range` of `ServerPosition + TransformDirection(AttackOffset)` → `OnAttacked(Damage, DamageType)` (:112–119) |
| State_Flee (`State_Flee.cs`) | `Blackboard.Remove("HitByFire")`; Success if no target pos; attempts=0; startDistance; `MoveAwayFromTarget` | Success if target farther than desiredDistance+startDistance; keep going while path; Success if target gone; `attempts++ ≥ maxAttempts` → Success; else re-flee | ResetPath; optional `ClearTarget` | donut sampling (as Roam step 2) | navmesh, WaterLevel | |
| State_Dead (`State_Dead.cs`) | stats/achievement (`KILL_ANIMAL`, `deathStatName`); no corpse → death anim then Kill, or Kill; natural-death pose path; else `PlayDeathAnim` → `Invoke(StartRagdoll, clip.inPlaceAnimation.length − ragdollWhenAnimRemainingTimeIsBelow + 0.1)`; anim choice: forward-motion clip if speed > run gait, natural death, or hit from behind (`Dot(attackNormal, forward) ≥ 0`), swimming clip if swimming (:124–141) | — | stop montage | loot slots: `Random.Range(0,1)` per slot × numberToSpawn (:168) | root-motion death anim moves the entity | CL_PlayMontageDelayed; corpse spawn (ported: `animal::corpse`) |

Transitions specific to this FSM (sense-reading ones are in §4):
- `Trans_IsNavmeshReady` (`Trans_IsNavmeshReady.cs:54–94`): `ai.useUnityNavmesh=false` (`A/ConVar/AI.cs:274`)
  → `Agent.IsNavMeshBuilt && Agent.isOnNavMesh`; false if `!ai.move`.
- `Trans_CanReachTarget_Slow`: `Agent.CanReach(target nav pos)` (path query), cached 1 s.
- `Trans_HasStraightPathToTarget`: `!Agent.Raycast(targetPos)` (navmesh raycast) or `HasStraightPathTo`
  if `ProjectTarget`.
- `Trans_IsInWater_Slow(minDepth)`: `WaterLevel.GetWaterDepth(pos) ≥ minDepth` (or `IsSwimming` for swimmers
  with minDepth 0), cached 1 s.

**Navmesh is native.** `RustNavmesh` queries go to `RustNative` P/Invokes (`A/Rust.Ai.Gen2.Nav/RecastWrapper.cs`:
SamplePosition, FindDonutPointsInCircle, Raycast, FindPath, corridor moves; `RustNavmesh.cs:608,658`), a
Recast/Detour fork; the server loads a saved navmesh (`RecastWrapper.LoadNavMesh`, `RustNavmesh.cs:1358`).
Every movement-picking state depends on it.

### 3b. Wolf2FSM (`G/Wolf2FSM.cs`) — wolves (packs)

22 public prefab-tuned state objects (`:7–51`) + code-built locals (`:67–102`: Combo circle = State_Circle r2
Sprint; Step forward = MoveToTarget Walk decel 6; MTLR = MoveToLastReachablePointNearTarget; Flee fire after
attack = Flee 8/16; clones of leapAway/charge/attack via MemberwiseClone — they inherit prefab values). Does
not call base.InitShared. Init reads prefab values `reacCircle.radius+5` (:250, :338), `flee.desiredDistance` (:293).
Tree (`:180–340`): Alive{→dead}; WaitForNavMesh→roam; OnNavmesh{NotHurt{Roaming(roam ⇢ sleep RandomChance .25 /
randomIdle → wait ETR 0–3 s), HasTarget{Reachable{NoFire(howl/approach/bark/charge/attack/leapAway/ComboCircle/
reacCircle/fastApproach/fleeForHowl), Fire(FireEntry/approachFire/StepForward/growlFire/intimidated/
CircleShortFire/ChargeFire/AttackFire/fleeFire)}, Unreachable(MTLR, LeapAwayUnreachable), flee}, Food(approachFood/
eatFood/growlFood)}, hurt(8 ordered end transitions incl. RandomChance .5 & InRange 12)}, attackUnreachable (under
Alive: agent is paused mid-jump)}. Pack coordination: State_Howl/Bark/WolfHurt call `Howl/Bark/Intimidate` on
"initial allies" (Invoke 1 s; Bark delay = clip.length + `Random.Range(-0.5,0.5)` per ally), blackboard
WolfNearbyAlreadyHowled/Barked. `Hurt` (:347–357): CanTarget(initiator) and (initiator is real player **or**
`Random.value ≤ 0.5`, drawn only for NPC attackers) → HurtTrans + force tick. Triggers: `Senses.onFireMelee`,
`NPCEncounterTimer.onShouldGiveUp`.

Wolf-specific states (all RNG at enter unless noted): PlayRandomAnimation (`GetRandom` → Range(0,len));
State_Attack (`State_Attack.cs`: Damage 30, Delay 0.5; if aligning, `Random.value>0.5` picks ±1 m aim side;
Invoke DoDamage at Delay+0.1, **no range check**); State_Circle (Range(−1,1) radius jitter, then value for
direction; navmesh Raycast per tick; never succeeds); State_CircleDynamic (value, Range(burstCooldown), Range(angle),
Range(angleDuration) at enter; more draws from its own Invoke timers mid-state — invoke-timing dependent);
ApproachFire (CircleDynamic, permanently mutates `distanceSpeedRange.x=16`); MoveToLastReachable (path/LOS/
`SampleGroundPositionWithPhysics` probes); AttackUnreachable (root-motion jump arc, 35 dmg ≤1.7 m, push);
State_Hurt/WolfHurt (clip by stagger + `dot(attackNormal,right)`, HitByFire BB, retarget < 16 m); PlayAnimLoop
(Range(Min,Max)); EatFood (corpse `Hurt(2.5)` per loop — ported as `animal::bite::eat`); FleeFire (escalating
distances 20/14/8 with a 30 s reset). Montage RPCs as §3a.

### 3c. CritterAnimalFSM (`G/CritterAnimalFSM.cs`) — rabbit, squirrel, frog, crabs

Own work queue (0.2 ms budget). Graph (`:311–350`): Alive{→dead}; if `patrol.Enabled` WaitForNavMesh→patrol
(State_Patrol_Points, `LivestockAnimalFSM.cs:1057–1137`), else WaitForNavMesh→deactivate; deactivate→idle
[~NoPlayerConnectionsInRange]; "Can flee"{→deactivate [NoPlayerConnectionsInRange], →flee [RecentlyHurt |
LoudNoiseNearby], →startle [HasTarget]; "Can follow"{idle ⇢ interested [Trans_IsInterestingLocationInRange] /
roam; interested ⇢ idle; roam ⇢ idle}}; flee ⇢ idle; startle →flee […], ⇢ idle. Nested: Trans_RecentlyHurt
(`Time.time − lastAttacked < 5`), Trans_LoudNoiseNearby (CritterAnimal heard a loud noise < 10 s,
`CritterAnimal.cs:55,89`), Trans_NoPlayerConnectionsInRange (per-instance, every 5 s
`!HasCloseConnections(pos,128)`, first eval immediate), State_Deactivate (networked flag Reserved12 + agent pause),
State_Interested (Range(interestedDurationRange) on arrival, networked flag Reserved8; stale-phase quirk when
entered without a location), Trans_IsInterestingLocationInRange (donut sample: Range(0,2π) + **TickCount shuffle**).
Census: Deactivate.OnStateUpdate 207 k vs Idle 11.6 k → critters are mostly deactivated (no player within 128 m).
Subclasses: Rabbit/Squirrel/CrabsFSM empty; FrogFSM adds `stopIdle` (CritterAnimalFSM.State_Idle,
Range(3,8)) and pushes `Agent.destinationWS` to `Frog.SetNavTarget` in OnTicked.

### 3d. Others (brief)
TigerFSM (tiger, panther): FastSneak, Roar, Observe, DeadlyAttack, HurtWithAdditive, FleeToHide,
AttackUnreachableWarped, DragCorpse; ServerVar `chargeRange` 20; Hurt has no RNG gate, BB HitDuringCharge,
stagger trigger (`TigerFSM.cs:271–291`). CrocodileFSM: CrocCharge/Intimidate/Turn, 4× AttackWithTracking,
GoBackToWater, BringFoodBackToWater, TryAmbushUnderwater, break-foundation pair. SwimmingNPCFSM (abstract;
Jellyfish drift, SeaTurtle flee) on the critter queue with its own NoPlayerConnections (10 s) and
State_RoamWater (RNG `SwimmingNPCFSM.cs:191,204`). CowFSM = LivestockAnimalFSM (out of scope).

**Packet caveat:** `out/packets/26139947/ai.md` § RNG sites misses virtual/transition draws (Roam, MontageLoop, RandomChance, ETR, SampleConnectedPositions, GetRandom, State_Attack, SenseComponent.Hurt); the lists here are complete for these FSMs.

## 4. Senses, blackboard, encounter timer, BaseNPC2

`S` = `G/SenseComponent.cs`. Nothing here is saved (BaseNPC2 has no Save/Load override; `BaseNPC2.cs:226–243`
only reclaims a mount).

**Cadence.** `Senses.Tick` runs first in every RunJob (every frame) but gates itself: skip while
`now < nextRefreshTime` (`S:771–775`), next = now + (fast ? `minRefreshIntervalSeconds` 0.2 :
`maxRefreshIntervalSeconds` 1.0) — both server convars (`S:320–326,404–416`); dt = now − last (first 0).
Order inside (`S:767–856`): query → decay memory → hearing → food → fire → forget old attackers → targeting.
Census: SenseComponent.Tick 90 M calls, TickTargeting 588 k real ticks.

**Finding candidates** (`S:783–807`): `BaseEntity.Query.Server.GetPlayersAndBrainsInSphere(pos,
LongRangeVisionRectangle.z, list, DistanceCheckType.None)` — PlayerGrid then BrainGrid, XZ grid cells, **no
distance trim** (`A/BaseEntity.cs:534–545`). No Physics overlap. Per candidate ≠ self: non-NPC player →
`HasPlayerInVicinity` (+ `ISenseObserver.OnPlayerSensed`, livestock only); same team & new → ally record;
`CanTarget` → `UpdateEntityVisibility`. Grid order → memory Dictionary insertion order → target tie-break.

**CanTarget** (`S:1306–1356`), in order: valid, not transfer-protected, not destroyed; non-NPC player or NPC
but not NPC-player (scientists excluded); alive; `StanceToward ≠ Ignore`; NPCs in safe zone excluded (players
in safe zone are *not*); `ai.ignoreplayers` / `SimpleAIMemory.PlayerIgnoreList`; `Observer.RefusesToTarget`.
No sleeping-player or building-block check. Census: 309 M calls — the hottest AI function.

**Teams/stance** (`S:1034–1101`, `G/NPCTeam.cs:7–36`, `NPCStance.cs`): NPCTeam is a ScriptableObject
{`players` stance, `attacks[]`, `fears[]`, `attackers` = Attack}. Toward a player → `team.players`; toward an
NPC → Fear if its team ∈ fears, else Attack if ∈ attacks, else Ignore; Ignore + hurt us within
`timeToForgetSightings` → `team.attackers`. No team → Ignore. **`Trans_IsAfraidOfTarget` = stance == Fear**
(no health/size formula).

**Vision** (`S:858–1032`): eye = CenterPoint (animals, `S:478–481`); eye rotation = body rotation turned toward
the target LKP, clamped 90° (70°/0° when behind; `S:704–722`). Target point = player eye pos (crouch
respected) else pos + bounds height. Per-target modifiers for mounted/ducked/running (`S:858–901`). In range =
within `touchDistance`, or in `ShortRangeVisionCone` (halfAngle, range) without smoke, or (combat flag or
`TOD_Sky` day) inside the long rectangle without smoke. Clarity remaps (angle/distance; 999 under 1.2 m) /
`ai.npcReactionTime` 0.65. **LOS raycast only for player targets**: `GamePhysics.Trace` eye→target, mask
`1218519041` (Default|Vehicle_Detailed|World|Construction|Terrain|Vehicle_Large|Tree), once per sense refresh
per candidate (`S:667–682,1015`). Smoke: segment–sphere vs smoke grenades within 50 m, r 4 (`S:977–989`).

**Memory** (`VisibilityStatus`, `S:27–295`): clarity 0..2 (aware ≥ 1): floor → max, gain>0 → +gain·dt, else
−dt/3. LKP/predicted position; visible / not-visible / aware / watched / aimed timers ("not" timers start at
100). Watched: 2×angle(target head fwd, dir to us) < `ai.watchedAngle` 50; aimed adds `modelState.aiming` and
< `ai.aimedAtAngle` 10. Surprise / camping flags. `isInWaterCached` (`WaterLevel.GetWaterInfo`, 1 s, depth ≥ 0.3).
Decay pass (`S:812–846`): forget untargetable; forget unseen > `timeToForgetSightings` (30) unless recent
attacker; not refreshed → re-run visibility in combat (flag Reserved3) else decay.

**Targeting** (`S:1436–1480`): drop untargetable target; bail if target set < `TargetingCooldown` 5 s ago or
aggressor switch < `SwitchTargetToFocusAggressorCooldown` 5 s ago; score aware targetable memories (predicted
LKP): +1000 if visible and < 3 m, +100·remap(timeNotVisible 0..10 → 1..0), +remap(dist 0..50 → 1..0); strict
`>` → first in Dictionary order wins ties; `TrySetTarget(best, bypassCooldown:false)` (`S:1395–1421`: lock,
null clears, same ok, cooldown).

**Hurt hook** (`S:730–749`): `BaseNPC2.Hurt` → `NoteAttacker` (`BaseNPC2.cs:274–281`) → `BaseCombatEntity.Hurt`
→ each `EntityComponentBase.Hurt` in prefab component order (`A/BaseCombatEntity.cs:750–757`,
`A/EntityComponentBase.cs:42,59`) → SenseComponent.Hurt: if CanTarget(initiator): **`Random.Range(0,360)`**
bearing, guess LKP 5 m off the initiator, `SimulateSighting` (clarity floor 1); no target → TrySetTarget; else
switch to aggressor if different, not switched recently, < 50 m. Then the FSM's Hurt (§3a). Component order
on the prefab decides Senses-before-FSM; census shows SenseComponent.Hurt 318 = BaseNPC2.Hurt 318.

**Hearing** (`S:1114–1178`, `G/NpcNoiseManager.cs`): global noise grid (32 m cells) + FIFO, entries dropped
after 10 s (every-frame InvokeRepeating). Sources: projectile/server-projectile hits, shots (silenced/bow
lower), NPC shots, thrown melee, explosions, voice chat (Low + 1 s "spoke"), melee swings
(`NpcNoiseManager.cs:74–147`). Radius Low 10 / Medium 20 / High 50 (`S:351–369`) × `noiseRangeMultiplier`,
capped by `hearingRange` 50; heard ≤ 5 s old, not own, targetable initiator → `OnHeardNoise` (critters,
livestock) + `SimulateSighting`. Most relevant = highest intensity, ties HashSet order.

**Food** (`S:1194–1250`): `NpcFoodManager` grid within `foodDetectionRange` 30; nearest (strict `<`) immobile
(rigidbody sleeping), not ignored, not a teammate's corpse, **on navmesh**. Sources: BaseCorpse, Meat WorldItems.
**Fire** (`S:1252–1294`): burning-melee swing by target within 10 m < 1 s → `onFireMelee` (Wolf/Tiger listen);
nearest fire in `fireDetectionRange` 20 (cached; not cleared when none found).

**RNG in senses/support**: `BlackboardComponent.cs:18` `Random.value` once at InitShared (cleanup phase);
`S:737` once per targetable hurt; global per-frame-when-due `NpcFireManager.cs:123` and `NpcNoiseManager.cs:166`
`Random.Range(4,6)` (ServerMgr :1262, :1266). Sense tick/targeting/hearing/food/fire draw nothing.

**BlackboardComponent**: key → (count, expiry `Time.time`, default 30 s); Add keeps existing expiry, Increment
refreshes; cleanup every 1 s; Roam clears all. Keys: AlreadyRoared, AlreadyGrowled, HitDuringCharge,
WolfNearbyAlreadyHowled, AlreadyBarked, HitByFire, TriedToApproachUnreachableFood.

**NPCEncounterTimer** (`NPCEncounterTimer.cs:47–113`): every RunJob (ungated). Target gained → start
`giveUpDurationSeconds` 120; lost → reset. Attacked < 5 s ago → restart ours + initial allies' (allies first
seen within 2×maxRefresh of spawn, `S:538–556`). Countdown rate ×12 if target is a mounted player, ×4 if
`Trans_TargetIsNearFire.Test`, else ×1; ≤ 0 → `onShouldGiveUp` (FSM EncounterEnd → Flee).

**BaseNPC2** (`BaseNPC2.cs`): serialized `mass` 45; InitShared scales startHealth by `ai.npcHealthMultiplier`
and registers in BrainGrid (:262–272); `InSafeZone` cached per frame (:292–300); no Invoke, no AI save.

Sense-reading transitions (one line each; all via `FindTarget`, which re-runs CanTarget, `S:1358–1368`):

| Trans_ | semantics (defaults) | deps |
|---|---|---|
| HasTarget | FindTarget ok | pure |
| TargetLost | target, not visible ≥ minLostDuration 10 | T |
| CanSeeTarget | visible & aware | pure |
| IsAfraidOfTarget | stance == Fear | pure |
| HeardNoise | most relevant noise → payload entity + pos | pure |
| SeesFood | FindFood | navmesh upstream |
| TargetInRange | dist(target pos [+ inferred-velocity lead × TimeToPredict 0], our pos + TransformDirection(Offset)) ≤ Range 4; optional \|dy\| ≤ MaxHeightDifference (0 = off) | rotation |
| TargetLkpInRange | dist(us, LKP/predicted) ≤ Range 10 | |
| TargetInFront | angle(fwd, to target) < Angle 90 | rotation |
| IsWatchedByTarget | watched/aimed timer > minTime 1.5 (requireAiming, wantsWatched) | |
| IsInTargetViewCone | dot(target fwd, target→us) > cos(angle 90) | rotation |
| TargetIsNearFire | target spoke within 16 m < 1 s, or fire within 16 m of target (+ us within 18 m unless onlySeeFireWhenClose) | |
| IsTargetRunning, IsTargetDown, TargetIsUndergeared, TargetIsLowHealth (≤0.5), IsTargetProtectedByMount | player state / inventory / mount flag (Tiger/Croc/Wolf only) | |
| IsTargetInWater | player & isInWaterCached | WaterLevel |
| TargetIsInSafeZone / IsInSafeZone | InSafeZone (bounds vs triggers) | triggers |
| IsHealthBelowPercentage | fraction < percentage (0.25 default; Basic passes 0.3) | pure |

SenseComponent serialized (export): LongRangeVisionRectangle (6,30,60), ShortRangeVisionCone (halfAngle 100,
range 30), touchDistance 6, noiseRangeMultiplier 1, hearingRange 50, team (NPCTeam asset → export the team
graph), timeToForgetSightings 30, foodDetectionRange 30, fireDetectionRange 20, TargetingCooldown 5,
SwitchTargetToFocusAggressorCooldown 5 (`S:298–394`). NPCEncounterTimer.giveUpDurationSeconds 120.

## 5. Prefab parameters the truth mod must export

Per animal prefab, dump every serialized field of these components (nested `[Serializable]` state and
transition objects included), plus every referenced `AnimationClip`'s `name` (→ `Animator.StringToHash`)
and `length`, and `RootMotionData.inPlaceAnimation.length`:

| class | fields (default) | cite |
|---|---|---|
| BasicAnimalFsm | attackRange 2, attackOffset (0,0,0), attackIntervalSeconds 1.5, chaseGiveUpSeconds 20, cooldownSeconds 5, fleeBelowHealthFraction 0.3, sleepChance 0.05; public state objects roam/idle/sleep/chase/attack/flee/dead | `BasicAnimalFsm.cs:28–70` |
| FSMComponent | mountVehicle/mounted/dismountVehicle state objects | `FSMComponent.cs:47–52` |
| FSMStateBase | `_Name` | `FSMStateBase.cs:12` |
| State_Roam | distanceRange (10,20), homeRadius 50, minSpeed Sneak, maxSpeed Sprint, useDistanceRangeMinforMinSpeed false, waterAvoidance None | `State_Roam.cs:11–31` |
| State_AnimalMontage | FallbackDuration 1, PlaybackSpeed 1 | `State_AnimalMontage.cs:10–16` |
| State_AnimalMontageLoop | MinDuration 7, MaxDuration 14 | `State_AnimalMontageLoop.cs:9–13` |
| State_AnimalIdle / Sleep | Animations[] / Animation | |
| State_MoveToTarget | speed FullSprint, succeedWhenDestinationIsReached, stopAtDestination, accelerationOverride, decelerationOverride, stoppingDistanceOverride | `State_MoveToTarget.cs:10–27` |
| State_AnimalChase | offNavmeshSampleRadius 6 | `State_AnimalChase.cs:10–12` |
| State_AnimalBite | Animation, Damage 20, DamageType Bite, FallbackDuration 1, PlaybackSpeed 1, DamageAtClipFraction 0.35 (Range/AttackOffset copied from FSM) | `State_AnimalBite.cs:10–36` |
| State_Flee | desiredDistance 50, distance 20, speed Sprint, maxAttempts 3, waterAvoidance, clearSensesTargetOnExit | `State_Flee.cs:11–27` |
| State_Dead | deathStatName, CorpsePrefab, static/forwardMotion/swimmingDeathAnim, ragdollWhenAnimRemainingTimeIsBelow 0.5, LootSpawnSlots, peacefulNaturalDeath, peacefulDeathSettleTime 6 | `State_Dead.cs:10–37` |
| Trans_* (serialized on prefab-held objects) | Inverted; RandomChance.Chance; ElapsedTime.Duration; ElapsedTimeRandomized Min/Max; Cooldown.cooldown/onlyWhenStarted; TriggeredWithin.Window; IsInWater_Slow.minDepth; HasStraightPathToTarget.ProjectTarget | files of the same name |
| RustNavMeshAgent | agentTypeID, baseOffset, desiredSpeed, angularSpeed, acceleration 10, stoppingDistance, autoBraking, height, areaMask; sneak/walk/jog/run/sprint/fullSprint speeds (0.6/0.89/2.45/4.4/6/9), minimumGait, deceleration 2, emergencyDeceleration 10, gaitPenalty, canSteer, maxTurnRadius 2, canOpenDoors, canSwim, swimSpeed 0.6, swimSprintSpeed 0.89, desiredSwimDepth 0.7, preferedTopology, preferedBiome | `RustNavMeshAgent.cs:262–396` |
| Wolf2FSM | 22 public states: PlayRandomAnimation.animations/FaceTarget; CircleDynamic min/maxSpeed, distanceSpeedRange, angleRange, angleDurationRange, burstDurationRange, burstCooldownRange; Circle radius 16/speed; Attack Damage 30/Delay 0.5/DamageType/AlignToTarget/Animation; Hurt StrongHitL/R, WeakHit, StaggerRatio .5; PlayAnimLoop Start/Loop/Stop/Min/Max/handoverFraction .8; AttackUnreachable phase fractions + animClip; EatFood/Howl/Bark/Growl/Intimidated Animation | `Wolf2FSM.cs:7–51`, state files |
| CritterAnimalFSM (+Frog) | randomIdle, roam, flee, startle, dead; patrol {Enabled, TargetPoints, speeds, speedCycleInterval 10}; _interestedTransition {searchRadius 10, interestTopology, timeoutAfterInterest 60}; _interested {distanceRange (10,20), min/maxSpeed, interestedDurationRange (5,15), postAnimationDuration 3}; Frog stopIdle.idleDurationRange (3,8) | `CritterAnimalFSM.cs:12–283` |
| SenseComponent, NPCTeam, NPCEncounterTimer, BaseNPC2.mass | see §4 | |
| RootMotionData | inPlaceAnimation length, root-motion curves (death anims, AttackUnreachable, PlayAnimationRM) | `RootMotionPlayer.cs` |
| Global convars | ai.fsm_frametime 1, critters_frametime 0.2, defaultInterpolationDelay 0.1, npcReactionTime, watchedAngle, aimedAtAngle, npcHealthMultiplier, SenseComponent.min/maxRefreshIntervalSeconds | `A/ConVar/AI.cs` (truth convars.json) |

Code overwrites several state fields from FSM-level ones (BasicAnimalFsm `:93–99`): export both.

## 6. Port order and vector-checkable functions

**Hard blockers for live (unpinned) parity**, in order of weight:
1. **Navmesh**: native Recast/Detour fork in `RustNative` (SamplePosition, FindDonutPointsInCircle, Raycast,
   CanReach/FindPath, corridor movement). Needs a navmesh (vanilla's saved file via `LoadNavMesh`, or our
   bake) + a Detour-compatible query port; decompile `RustNative` (Ghidra, as tools/il2cpp) for exact donut/
   raycast semantics. Every Roam/Flee/Chase/Circle decision and its RNG count depend on it.
2. **Wall-clock nondeterminism**: work-queue budget (stopwatch) decides who ticks per frame; donut fallback and
   interest sampling shuffle with `Environment.TickCount`. Must stay pinned (or record shuffles) even after port.
3. **Frame-rate coupling**: FSM ticks every frame near players; montage end = per-frame `deltaTime` steps.
4. **Shared `UnityEngine.Random`**: every state change draws for RandomChance/ElapsedTimeRandomized guards in
   ancestry order; order across NPCs = work-queue order. Fits our per-site streams (memory: shared-rng-draw-order).
5. Transform rotation (`RotateTowards` in Chase, eye clamp, cones), WaterLevel, topology/biome maps, safe-zone
   triggers, player LOS raycast (rsf-physics has these layers).

**Suggested port order** (each step replay-checkable while the rest stays pinned):
1. *FSM core* — engine-free: state tree, ancestry, tick/end/failure evaluation, inherited-self rule, deferred
   change after 3, Trans_And/Or/~/Inverted, Slow cache, enter/exit hook order, Trigger latching. Unit-test with
   synthetic graphs; then build the BasicAnimalFsm/Wolf/Critter graphs from exported data and compare the
   *state sequence* against vanilla taps (pin transition guard results first, then un-pin guard by guard).
2. *Generic guards*: ElapsedTime(Randomized), Cooldown, RandomChance, Triggerable(_HitInfo), TriggeredWithin,
   Blackboard (+ its 1 s cleanup), NPCEncounterTimer.
3. *Senses (no physics)*: CanTarget, stance/NPCTeam, VisibilityStatus clarity/timer machine, TickTargeting
   scoring, Hurt hook (one RNG draw), hearing via NpcNoiseManager grid, IsAfraidOfTarget, HasTarget,
   TargetInRange/LkpInRange/InFront/IsHealthBelowPercentage. Then vision cone/rectangle + player LOS raycast.
4. *Montage/timing states*: AnimalIdle/Sleep (MontageLoop), AnimalBite damage schedule + DoDamage, State_Dead
   anim timing (needs clip lengths) → CL_PlayMontageDelayed/CL_StopMontage on the wire.
5. *Critter decision layer* (Deactivate/NoPlayerConnections, RecentlyHurt, LoudNoise, flags Reserved8/12) —
   cheap, high population, mostly no navmesh while deactivated.
6. *Navmesh-dependent movement*: Roam, Flee, Chase, Circle(Dynamic), MTLR; then Wolf pack states; Tiger/Croc last.

**Vector-checkable (pure) functions** — good `data/vector-probes/` candidates:
`FSMComponent.Tick`/`SetState`/`EvaluateEndTransitions` on a synthetic graph (state-sequence vectors);
`Trans_And/Or.EvaluateInternal`; `Trans_ElapsedTimeRandomized.OnStateEnter`; `Trans_Cooldown.EvaluateInternal`;
`SenseComponent.VisibilityStatus` update (clarity/LKP/timers, `S:171–277`); `SenseComponent.TickTargeting`
scoring over a memory set; `SenseComponent.StanceToward`/`NPCTeam.StanceToward`; `SenseComponent.CanTarget`
(with entity flags as inputs); `SenseComponent.IsInAnyRange` clarity math (minus smoke/TOD inputs);
`NPCEncounterTimer.Tick`; `BlackboardComponent` Add/Increment/cleanup; `RustNavMeshAgent.SetSpeedRatio`;
`State_AnimalBite.ScheduleDamage` delay; `State_FleeFire` distance escalation; `State_Hurt.ShouldStagger` + clip
choice; `State_Dead.PlayDeathAnim` clip choice; `Trans_TargetInRange` (with rotation input);
`State_Roam` candidate scoring given sampled points (the sampling itself is navmesh).
