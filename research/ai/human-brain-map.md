# Player-type NPC AI (BaseAIBrain / ScientistBrain / ScarecrowBrain) — port map, build 26139947

Legacy "AI design" brain of HumanNPC (scientists, dwellers, bandit guards) and ScarecrowNPC; not Gen2
(`docs/server/AI.md`; ScientistNPC2 = Gen2 `Rust.Ai.Gen2/Scientist2FSM*.cs`, out of scope).
`D/` = `out/decomp/26139947/src/Assembly-CSharp/`; line refs are into the decompile.

## 1. Think loop

Call chain (HumanNPC family):

```
ServerMgr.Update (D/ServerMgr.cs:873)
  … RustNavMeshAgent.TickEnabledComponents (:1322)
  AI.spliceupdates (default true): Human queue on alternate frames with Animal (:1335-1361)
  AIThinkManager.ProcessQueue(Human) (D/AIThinkManager.cs:43)
    DoRemoval; AIInformationZone.BudgetedTick (:53)
    DoProcessing(_processQueue, framebudgetms/1000 = 2 ms realtime, ref lastIndex) (:89)
      round-robin from lastIndex until 2 ms of realtimeSinceStartup spent; wraps to 0 at end
      IThinker.TryThink → HumanNPC.TryThink (D/HumanNPC.cs:141)
        NPCPlayer.ServerThink_Internal (D/NPCPlayer.cs:360): delta = Time.time − npc.lastThinkTime
          HumanNPC.ServerThink(delta) (D/HumanNPC.cs:146) → NPCPlayer.ServerThink → TickAi (no-op)
          if Brain.ShouldServerThink(): Brain.DoThink()
```

- `ShouldServerThink` (D/BaseAIBrain.cs:1333): `Interval && Time.time > lastThinkTime + thinkRate`,
  `thinkRate = 0.25` (ScientistBrain.cs:637, ScarecrowBrain.cs:260) → think on the first queue visit
  ≥ 0.25 s after the last; visit timing is budget/frame dependent (pin it). `DoThink` (:1346) uses its
  own `delta = Time.time − brain.lastThinkTime` (NPCPlayer's delta is discarded).
- Gotcha: `brain.lastThinkTime` starts at 0, set only in `Think` (:1586) → first think `delta = Time.time`:
  all events execute, Timers complete at once (unless a pre-`Start` think ran). Verify by probe.
- Navigator: brain `InvokeRandomized(TickMovement, MovementTickStartDelay, 0.1, 0.01)` (:1460) →
  `DoMovementTick` (:1494, delta = **realtimeSinceStartup**) → `Navigator.Think` (D/BaseNavigator.cs:756);
  stopped while sleeping (:1651-1675). NPCPlayer's own `InvokeRandomized(TickMovement,…)` (NPCPlayer.cs:143)
  is a no-op unless `LegacyNavigation` but still draws per repeat (Facepunch.UnityEngine/InvokeHandlerBase.cs:75).

| Class | Base | Brain component | Think driver |
|---|---|---|---|
| ScientistNPC (all `scientistnpc_*`), TunnelDweller, UnderwaterDweller, BanditGuard | HumanNPC | `ScientistBrain` (`GetComponent`, HumanNPC.cs:63) | AIThinkManager Human queue only (`IsLoadBalanced`=true, HumanNPC.cs:55) |
| GingerbreadNPC | HumanNPC | `GingerbreadBrain` on prefab, but `HumanNPC.Brain` is `GetComponent<ScientistBrain>` | Human queue (seasonal; skip) |
| ScarecrowNPC | NPCPlayer | `ScarecrowBrain` (ScarecrowNPC.cs:57) | **both** AIThinkManager (:60) and `InvokeRepeating(ServerThink_Internal,0,0.1)` (no `IsLoadBalanced` override); brain gate 0.25 s dedups but the think can land in the invoke phase |
| NPCShopKeeper, NPCTalking, NPCMissionProvider, NPCSimpleMissionProvider, vendors | NPCPlayer | none | `InvokeRepeating(ServerThink_Internal,0,0.1)` → `TickAi` no-op; only the TickMovement invoke draws |
| BasePet / FrankensteinPet | NPCPlayer | PetBrain | Pet queue (out of scope) |
| ScientistNPC2 (scientist2*.prefab) | BaseNPC2 | Gen2 `Scientist2FSM` | `FSMComponent.BudgetedUpdate` (ServerMgr.cs:1281) — rsf-ai pattern |

## 2. BaseAIBrain

Fields (prefab-serialized, BaseAIBrain.cs:681-766): `UseAIDesign`, `DefaultDesignSO`, `Designs`
(List<AIDesignSO{Filename}>), `InstanceSpecificDesign`, `SenseRange 10`, `AttackRangeMultiplier 1`,
`TargetLostRange 40`, `VisionCone -0.8`, `CheckVisionCone`, `CheckLOS`, `IgnoreNonVisionSneakers true`,
`IgnoreSneakersMaxDistance 4`, `IgnoreNonVisionMaxDistance 15`, `ListenRange`, `SenseTypes` (EntityType
flags), `HostileTargetsOnly`, `IgnoreSafeZonePlayers`, `MaxGroupSize`, `MemoryDuration 10`,
`RefreshKnownLOS`, `CanBeBlinded true`, `BlindDurationMultiplier`, `MovementTickStartDelay 1`,
`CanUseHealingItems`, `HealChance 0.5`, `HealBelowHealthFraction 0.5`, `AllowedToSleep true`,
`SendClientCurrentState`. Runtime: `states`, `CurrentState`, `currentStateContainerID`, `Events`
(owns `AIMemory`), `Senses`, `Navigator`, `PathFinder`, `Age`, `sleeping`, `disabled`, `unblindTime`.
`NPCSpawner.ModifyHumanBrainStats` (D/NPCSpawner.cs:172, if `UseStatModifiers`) overrides SenseRange,
TargetLostRange (×=), AttackRangeMultiplier, ListenRange, CheckLOS, draws CanUseHealingItems — before `Start`.

Init (`Start` :1380 → `AddStates` → `InitializeAI` :1391): `Navigator = GetComponent<BaseNavigator>`
(NPCPlayerNavigator); `AIDesign.SetAvailableStates`; `Senses.Init(...)` (:1404); `Memory.Position[4] =
spawn pos`; `LoadAIDesign(AIDesigns.GetByNameOrInstance(Designs[0].Filename, InstanceSpecificDesign))`;
register as sleepable in the non-virtual zone at its position; `Query.Server.AddBrain`; `StartMovementTick`.
Subclass then sets ThinkMode/thinkRate/`PathFinder = new HumanPathFinder` (ScientistBrain.cs:633-641) —
**after** the default state was entered, so a default state's `StateEnter` sees `PathFinder == null`.

Design data model: `AIDesign` (D/AIDesign.cs) → Dictionary<int,AIStateContainer> (insertion = proto
order) → `AIStateContainer{ID, State, InputMemorySlot, Events: List<BaseAIEvent>}` (AIStateContainer.cs:16)
→ `BaseAIEvent.CreateEvent(type)` + `Init(data)` + `Reset()` per event (Timer draws here, see §4).
`LoadAIDesign` (:1225) → `SwitchToState(defaultContainer.State, defaultContainer.ID)`. Event fields
(BaseAIEvent.cs): `TriggerStateContainerID` (-1 none), `Inverted` (applied by each subclass), input/output
memory slots, `Rate` Slow 1 / Normal 0.5 / Fast 0.25 / VeryFast 0.1 s, `ShouldExecute`, `Result`,
`executeTimer`, `deltaTime`.

`AIEvents.Tick(delta, stateStatus)` (D/AIEvents.cs:54):
1. every event `Tick`: `deltaTime += delta; executeTimer += delta; ShouldExecute = executeTimer >= rate`
   (then `executeTimer = 0`) (BaseAIEvent.cs:93).
2. for i in order: if next is `And` and not in a block → `inBlock`. Skip `And` events. If `ShouldExecute`
   → `Execute(Memory, senses, status)` + `PostExecute` (`deltaTime = 0`). `result = Result` (**stale
   Result is reused when not executed**). In a block: true and block ends here → if trigger valid, fire +
   `break`; false → jump to `FindNextEventBlock()` (:107). Outside a block: true + valid trigger → fire +
   `break`. First firing event wins; `And` chains = "A; And; B>t" (t fires when A and B both true).
3. Fire = `EventTriggeredStateChange(containerID)` (BaseAIBrain.cs:1840) → `SwitchToState(container.State, id)`.

`SwitchToState(BasicAIState, id)` (:1535): fails if `!newState.CanEnter()` or `!CurrentState.CanLeave()`
(both always true in these brains). With `UseAIDesign` re-entering the same state is allowed. Order:
`CurrentState.StateLeave` → `AddEvents(id)` = `Events.Init` (AIEvents.cs:20: input slot = container's,
clear list, re-add + `Reset()` each event, `Memory.Entity[4] = owner`) → `CurrentState = new` →
`StateEnter` → `currentStateContainerID = id`; public overload then `OnStateChanged` (ScientistBrain.cs:654:
`PlayerFlags.Relaxed` on for Idle/Roam/Patrol/FollowPath/Cooldown, off otherwise; ClientRPC
`ClientChangeState` if `SendClientCurrentState`). No priorities with AIDesign (`GetWeight`, :1608, is non-design only).

`Think(delta)` (:1580): `!AI.think` → return; `lastThinkTime = Time.time`; sleeping/disabled → return;
`Age += delta`; `Senses.Update()`; `UpdateGroup()` (only `MaxGroupSize > 0`); if CurrentState:
`UpdateAgressionTimer(delta)` (:1630, `Senses.TimeInAgressiveState` += delta in AgrresiveState states
else 0), `status = CurrentState.StateThink(delta)`, `Events.Tick(delta, status)`; return.
`SetBlinded` (:1362, flashbang TimedExplosive.cs:500): `unblindTime`, switch to first Blinded container.

Memory slot conventions (`AIMemory`: Entity/Position/AIPoint banks of 8, D/AIMemory.cs; timestamps =
realtimeSinceStartup, AIMemoryBank.cs:26): Entity 0 = target (every design), 4 = self (Events.Init),
5 = owning player (pets), 6 = group leader / debug, 7 = Bradley (MountAPC); Position 4 = home/spawn,
5 = group roam root (OnPositionMemorySet), 6 = debug move, 7 = MoveToVector3 goal (BradleyAPC.cs:977);
AIPoint 4 = claimed cover point. External writers: BradleyAPC.cs:975-1051, HumanNPC.Hurt (SetKnown attacker).

### BaseAIEvent subclasses (`D/<Name>AIEvent.cs`, Execute line)

| Event | Rate | Checks (non-inverted) |
|---|---|---|
| Timer :44 | Fast | `elapsed += deltaTime ≥ currentDuration`; `Reset` draws `Range(DurationMin, DurationMax)` (:40) |
| PlayerDetected(range) :28 | Slow | `senses.GetNearestPlayer(range)`; sets/removes output slot |
| TargetDetected(range) :28 | Slow | `GetNearestTarget(range)` (fraction × SenseRange); sets/removes output |
| ThreatDetected(range) :28 | Slow | `GetNearestThreat(range)`; sets/removes output |
| BestTargetDetected :9 | Normal | `IAIAttack.GetBestTarget()` (HumanNPC.cs:409; Scarecrow returns null); sets/removes output |
| TargetLost :13 | Fast | input null, or dist > `senses.TargetLostRange`, dead/0 hp, or (ignoreSafeZone && in safe zone) |
| InAttackRange :9 | Fast | `IAIAttack.IsTargetInRange(input)` (dist ≤ EngagementRange) |
| InRange(range) :29 | Fast | `Distance2D(owner, input) ≤ range` |
| InRangeOfHome(range) :29 | Fast | `Distance2D(owner, Position[4]) ≤ range` |
| IsVisible :9 | Fast | `senses.Memory.IsLOS(input)` |
| AttackTick :9 | VeryFast | side effect: `IAIAttack.AttackTick(deltaTime, input, IsLOS)`; always true |
| Attacked :21 | Fast | input's `lastAttackedTime ≥ last execute` and attacker not self (player that is Entity[5] and whose lastDealtDamageTo is owner excluded); output = attacker. `Reset` sets lastExecuteTime = Time.time |
| PerformedAttack :21 | Fast | input's `lastDealtDamageTime ≥ last execute` (pet-owner exclusions); output = victim |
| HealthBelow(frac) :30 | Fast | input `healthFraction < frac` |
| AmmoBelow(v) :28 | Normal | `IAIAttack.GetAmmoFraction() < v` |
| Reloading :9 | Fast | input NPCPlayer `IsReloading()` |
| IsMounted :9 | Fast | input `IAIMounted.IsMounted()`; copies input → output |
| IsBlinded :9 | Fast | `brain.Blinded()` (Time.time < unblindTime) |
| StateError :9 / StateFinished :9 | Fast | this tick's `StateStatus` == Error / Finished |
| Chance(c) :28 | Fast | draws `Range(0,1) ≤ c` (:31) |
| TimeSinceThreat(v) :28 | Fast | `senses.TimeSinceThreat ≥ v` (realtime) |
| AggressionTimer(v) :28 | Fast | `TimeInAgressiveState ≥ v` |
| OnPositionMemorySet :9 | Fast | `Position.GetTimeSinceSet(5) ≤ 0.5` (realtime) |
| HungerAbove / TirednessAbove :28 | Slow | owner `IAIHungerAbove`/`IAITirednessAbove` (animals) |
| And :9 | Normal | block marker (never executed) |

### States

Registered: ScientistBrain.AddStates (ScientistBrain.cs:612) = Idle, Roam, Chase, Combat, TakeCover,
Cover, Mounted, Dismounted, BaseFollowPath, BaseNavigateHome, CombatStationary, BaseMoveTorwards,
MoveToVector3, Blinded, KillSelf, MountAPC. ScarecrowBrain.AddStates (ScarecrowBrain.cs:246) = BaseIdle,
Chase, Attack, Roam, BaseFlee. `BasicAIState` (BaseAIBrain.cs:598): Enter/Leave zero `TimeInState`;
`StateThink` base adds delta; Leave stamps `_lastStateExitTime`. "Nav" = `brain.Navigator`.

| State (file:line) | StateEnter | StateThink → status | StateLeave |
|---|---|---|---|
| Sci IdleState / BaseIdleState (BaseAIBrain.cs:350) | — | Running | — |
| Sci RoamState (ScientistBrain.cs:445) | `PathFinder.GetBestRoamPoint(anchor, pos, eyes.BodyForward, MaxRoamDistanceFromHome, BestRoamPointMaxDistance)`; `SetDestination(pt, Slow)` → `SetUsedBy(e)` (no timeout) else `SetUsedBy(e,600)`; Error if none/PathFinder null | Error / Running while `Moving` / Finished (no base call: TimeInState not advanced) | Nav.Stop; clear roam point |
| Sci ChaseState (:27) | Running if PathFinder | face target if LOS ∨ dist ≤ FaceTargetChaseDistance ∨ TimeInState ≤ 5; speed Normal ≤10 m else Fast; every `Range(0.5,1)` s: zone `GetBestMovePointNear(target, self, 0, BestMovementPointMaxDistance, LOS)`; fallbacks: path-find LOS probe (`GetRandomPositionAround(target,1.5,7)`+Linecast mask 1218519297, ×PathFindChaseLOSAttemptCount, then `Range(5,8)`), random move point (`returnRandom`, +15 s), closest; `SetUsedBy(5)`; dest = `GetRandomPositionAround(pt,0,radius-0.3)`; SetDestination Normal/Fast; Error if nothing; Running while Moving else Finished | Stop + clear facing |
| Sci CombatState (:171) | remember start pos; face target | face target; when `Time > nextActionTime`: `Range(0,3)==1` → +`Range(1,2)` s, duck, Nav.Stop; else +`Range(2,3)` s, unduck, `SetDestination(GetRandomPositionAround(start,1), Normal)`; Running | unduck, clear facing |
| Sci CombatStationaryState (:234) | — | face input or clear; Running | clear facing |
| Sci TakeCoverState (:516) | `StartMovingToCover`: hide from input (or `pos + LastAttackedDir*30`); zone `GetBestCoverPoint(pos, hideFrom, SecondsSinceAttacked<2 ? 2 : 0, BestCoverPointMaxDistance, self)`; SetDestination Normal; AIPoint[4] = cover, `SetUsedBy` | face input; Error / Running while Moving / Finished | clear facing, release AIPoint[4] |
| Sci CoverState (:264) | duck; claim AIPoint[4]; if hp ≤ HealBelow and `Range(0,1) ≤ HealChance`: heal item (`FindHealingItem`) if no target or (no LOS and ≥ 5 m) → `UseHealingItem` coroutine | reload if ammo 0 or (no LOS ∧ < 0.25); face input; Running | unduck, clear facing, release AIPoint[4] |
| Sci DismountedState (:326) | zone `GetBestCoverPoint(pos,pos,25,50)`, `SetUsedBy(10)`, SetDestination Fast | Error / Running / Finished | — |
| Sci MountedState / BaseMountedState (:358) | Nav.Stop | Running | — |
| Sci MoveToVector3State (:410) | — | `SetDestination(Position[7], Fast, 0.5)` → Error / Running / Finished | Stop + clear facing |
| Sci BlindedState (:5) | unduck, gesture 235662700, `SetDestination(GetRandomPositionAround(pos,1,2.5), Slowest)` | Running | clear facing, cancel gesture |
| Sci KillSelfState (:373) / MountAPC (:387) | `Kill()` / `BradleyAPC.OnScientistMounted` + `Kill()` | — | — |
| BaseFollowPathState (BaseAIBrain.cs:253) | braking off; `Nav.Path` or zone `GetNearestPath`; nearest point; SetDestination Slow | at point: random look-at (`GetRandomLookAtPoint`), wait `WaitTime`, `GetNextPointIndex`; while moving re-SetDestination(…,1 s interval) | clear facing, braking on |
| BaseNavigateHomeState (:428) | SetDestination(Position[4], Normal) | Error / Running / Finished | Stop |
| BaseMoveTorwardsState (:372) | — | face if `FaceMoveTowardsTarget` ∧ ≤ 1.5 m; SetDestination(input, MoveTowardsSpeed, 0.25) | Stop |
| BaseChaseState (:115) / BaseAttackState (:17) / BaseFleeState (:181) / BaseRoamState (:482) | Gingerbread/animal/pet use; Flee draws `Range(80,100)` stop distance + `Range(3,6)` interval + `GetBestFleePosition`; BaseRoam draws `Range(5,10)` + `insideUnitSphere` | | |
| Scarecrow AttackState (ScarecrowBrain.cs:6) | flag Reserved3 on; stopping distance 1; face (Direction2D); `CanAttack` → `StartAttacking` (=`Attack`: ServerRotation look + `AttackEntity.ServerUse`); SetDestination Fast | safe-zone → Error; SetDestination(target, Fast, 0.2); face; attack if `CanAttack` (in range, no cooldown, not safe zone, `IsVisible` center→center) | restore stopping distance, flag off, Stop |
| Scarecrow ChaseState (:113) | flag Reserved3; `throwDelay = Time + Range(0.2,0.5)`; `useBeanCan = Range(0,100) ≤ 20`; SetDestination Fast | beancan throw (`TryUseThrownWeapon(target,10)`, NPCPlayer.cs:493: 2–20 m, visible, 10 s cooldown, global `NextBeanCanAllowedTime`) → Stop; else unless aiming: SetDestination(…,0.25); Finished when not Moving | flag off, Stop |
| Scarecrow RoamState (:186) | `RoamAroundHomePoint` ? `GetBestRoamPositionFromAnchor(nav, home, home, 1, BestRoamPointMaxDistance)` : `GetBestRoamPosition(nav, pos, home, 10, BestRoamPointMaxDistance)`; SetDestination Slow | Error / Running / Finished | Stop |

Designs in the install (`cfg/ai/<name>`, decoded with a throwaway wire decoder; `[id] State: events`,
`>n` = trigger, `!` inverted):

| Design | Containers (default first) |
|---|---|
| scientist.roam (≈ nvg.roam, arena.roam; bytes differ) | [0] Idle: Timer(2,7)>2; Attacked(in 4)>4; BestTarget>1 · [1] Combat: AmmoBelow(.2)>4; BestTarget; TargetLost>0; !InAttackRange>6; !IsVisible>6; AttackTick; Attacked>4 · [2] Roam: Finished>0; Error>0; Attacked>4; BestTarget>1 · [4] TakeCover: Finished>5; AttackTick; BestTarget · [5] Cover: Timer(2.5,4)>1; AttackTick; BestTarget; Attacked>4 · [6] Chase: TargetLost>0; IsVisible; And; InAttackRange>1; BestTarget; Error>0; Finished>0 · [7] Blinded: !IsBlinded>4 |
| scarecrow (+ .dungeon.noroam) | [0] Idle: TargetDetected(1)>1; Timer(10,15)>3; Attacked>1 · [1] Chase: InAttackRange>2; TargetLost>0; Timer(20)>4; !InRange(100)>0 · [2] Attack: Finished>0; TargetLost>0; !InRange(100)>0; Timer(60)>4 · [3] Roam: Error>0; Finished>0; TargetDetected(1)>1; Attacked>1; Timer(40)>0 · [4] Flee: Timer(10,15)>0; Error>0; Finished>0 |
| others | scientist.{patrol, peacekeeper, junkpile, mt, excavator, cargoship, cargoship.turret, ch47.gunner, bradleyapc, stationary.bradleyapc, spawn.movetovector3}, heavy.scientist.oilrig (default Mounted), bandit.guard (FollowPath + CombatStationary), gingerbread*, animal*, pet*, shark |

## 3. Senses and memory

`AIBrainSenses.Update` (D/AIBrainSenses.cs:115), called from each think:
- `UpdateSenses` (:124) gated `Time.time ≥ nextUpdateTime`, period `UpdateInterval` 0.5 s (convar).
  `senseTypes == Player` → `SensePlayers` (:170: `Query.Server.GetPlayersInSphereFast(pos, maxRange,
  buf64, AiCaresAbout)` = `PlayerGrid.Query(x,z,…)`, BaseEntity.cs:490; grid order); else `SenseBrains`
  (BrainGrid) + players if flagged. Each hit → `Memory.SetKnown(ent, owner, this)`. Then
  `Memory.Forget(MemoryDuration)`.
- `AiCaresAbout` filter (:190), in order: server, not self, hp > 0, not transfer-protected,
  `IsValidSenseType` (:284; NPC players count only if BasePet/ScarecrowNPC/`BasePlayerNPC` flag), not
  dead/tutorial, safe-zone skip; **heard** (`ListenRange > 0`, `TimeSinceLastNoise ≤ 1`,
  `CanLastNoiseBeHeard`) → accept; friendly (when MaxGroupSize > 0) → accept; distance > maxRange →
  reject (`AI.accuratevisiondistance`); vision cone (`IsTargetInVision` :332: dot(eyes.BodyForward,
  dir) ≥ VisionCone) else sneaker rule (ducked ≥ 4 m or ≥ 15 m → reject); `HostileTargetsOnly`;
  `CheckLOS` → `CanSeeTarget` + `Memory.SetLOS` (side effect inside the query filter).
- `UpdateKnownPlayersLOS` (:149) every 0.2 s (HumanNPC; else 0.5): non-NPC `Memory.Players` →
  `SetLOS(CanSeeTarget)`; `RefreshKnownLOS` re-SetKnown within TargetLostRange.
- `GetNearest{Player,Threat,Target}(fraction)` (:338): **bug** — `num` never updated → LAST alive entity
  within `fraction × maxRange` in list order. Port verbatim. `TimeSinceThreat` is realtime (:75).

`SimpleAIMemory` (D/Rust.Ai/SimpleAIMemory.cs): lists `All` (SeenInfo, timestamp realtime), `Players`,
`Targets`, `Threats`, `Friendlies`, HashSet `LOS`. `SetKnown` (:42): ignore-list; `IsThreat` → stamp
LastThreatTimestamp; existing entry → refresh pos/timestamp, return; else add to Players (unless
`AI.ignoreplayers`), Targets/Friendlies/Threats via IAISenses, append SeenInfo. `Forget` (:126) drops
entries older than MemoryDuration from every list. Note: `HumanNPC.Hurt` calls `SetKnown(attacker,
this, null)` (HumanNPC.cs:215; no threat stamp, no distance gate).

IAISenses / IAIAttack:

| | HumanNPC (HumanNPC.cs) | ScarecrowNPC (ScarecrowNPC.cs) |
|---|---|---|
| IsTarget / IsThreat | non-NPC BasePlayer, BasePet, ScarecrowNPC (:319) | non-NPC BasePlayer (:115) |
| IsFriendly | same prefabID (:336) | false |
| CanSeeTarget | non-players true; `IsPlayerVisibleToUs(p, offset, 1218519041 \| 1<<AdditionalLosBlockingLayer)` (:361; BasePlayer.cs:13439: 3 target points × 2 directions, eye pos by stance) | `IsVisible(center, center)` |
| IsTargetInRange | dist ≤ `EngagementRange` = effectiveRange × (aiOnlyInRange?1:2) × AttackRangeMultiplier, else SenseRange (:125) | same |
| CanAttack | true | in range, no reload/cooldown, no safe zone, visible (:129) |
| GetBestTarget | over `Senses.Players`: `1 − InverseLerp(1, SenseRange, d) + InverseLerp(VisionCone,1,dot)/2 + (LOS?2:0)`, strict max (:409) | null |
| AttackTick | `TickAttack` (:155): aim dot > 0.2 with LOS accumulates `targetAimedDuration`; ≥ 0.2 s + LOS + in range → `ShotTest` (NPCPlayer.cs:227: reload at 0 mag, burst `InvokeRepeating(TriggerDown,0,0.01)` length `Range(attackLengthMin, attackLengthMax[×shortRangeScale])`); else `CancelBurst` | no-op (attacks happen in AttackState) |

Aim: `HumanNPC.SetAimDirection` (:233) = `AttackEntity.ModifyAIAim` (BaseProjectile.cs:782: Perlin
sway on Time.time, `Time.deltaTime`) then Lerp/Slerp eyes by `Time.time − lastAimSetTime` × 25/70;
driven from `NPCPlayerNavigator.UpdatePositionAndRotation` / `ApplyFacingDirectionOverride`
(D/NPCPlayerNavigator.cs:45-90; target aim point = eyes − 0.15 up, sleeping/wounded = feet + 0.1).

## 4. UnityEngine.Random sites (decision layer + its direct callees)

| Site | Draw | Drives |
|---|---|---|
| TimerAIEvent.cs:40 (`Reset`) | `Range(min,max)` | every Timer event at design load (all containers, AIStateContainer.cs:16) and again on each entry into its container (AIEvents.Add) — order: StateLeave draws, then event Resets, then StateEnter draws |
| ChanceAIEvent.cs:31 | `Range(0,1)` | per execution |
| ScientistBrain.cs:93 / :127 | `Range(0.5,1)` / `Range(5,8)` | Chase repath time |
| ScientistBrain.cs:204/:206/:212 | `Range(0,3)`, `Range(1,2)`/`Range(2,3)` | Combat duck vs strafe, next action |
| ScientistBrain.cs:281 | `Range(0,1)` (only if hp ≤ HealBelow) | Cover heal |
| ScarecrowBrain.cs:132/:133 | `Range(0.2,0.5)`, `Range(0,100)` | throw delay, beancan |
| BaseAIBrain.cs:198/:239 | `Range(80,100)`, `Range(3,6)` | Flee |
| BaseAIBrain.cs:540/:551 | `Range(5,10)`, `insideUnitSphere` | BaseRoamState (not scientists) |
| BasePathFinder.cs:44 | `insideUnitCircle` | `GetRandomPositionAround` (Chase ×N, Combat, Blinded) |
| BasePathFinder.cs:52/:55/:72/:76 | radius, angle, sample pick | `GetBestRoamPosition` (scarecrow roam) |
| BasePathFinder.cs:87/:90/:105/:107/:111 | same + `Range(0,1) ≤ 0.9` | `GetBestRoamPositionFromAnchor` |
| BasePathFinder.cs:132/:149/:160 | side flip, 135+`Range(0,90)`, `Range(min,max)` per test | `GetBestFleePosition` / `TestFleeDirection` |
| HumanPathFinder.cs:73 | `Range(0.8,1)` **per candidate point inside clamp** (only if MaxRoamDistanceFromHome > -1) | `GetBestRoamPoint` |
| AIInformationZone.cs:656 | `Range(0, buffer.Length)` (2048-slot grid buffer, not pointCount — can pick stale/null) | `GetBestMovePointNear(returnRandom)` |
| AIMovePoint.cs:78 | `Range(0, LookAtPoints.Count)` | FollowPath look-at |
| BaseNavigator.cs:615 | `Range(0,21)` | avoidance priority, only `SpeedBasedAvoidancePriority` |
| NPCPlayer.cs:269/:273 | burst length | ShotTest |
| InvokeHandlerBase.cs:75 | `Range(-r, r)` per repeat | brain TickMovement (r 0.01), NPCPlayer TickMovement (0.01), ScientistNPC IdleCheck (1), LightCheck (5), WakeAIZ tick |
| spawn/death (mostly ported) | NPCPlayer.cs:119/:155/:169, ScientistNPC.cs:75/:107/:124/:142, NPCSpawner.cs:183, HumanNPC.cs:494, ScarecrowNPC.cs:261/:278 | randomOffset, loadout, chatter, flashlight/laser, CanUseHealingItems, corpse loot |

## 5. Where designs and data come from

- Runtime design = `AIDesigns.GetByNameOrInstance(Designs[i].Filename, InstanceSpecificDesign)`
  (D/AIDesigns.cs:14): per-entity proto if set, else file `cfg/ai/<name>_custom`, else `cfg/ai/<name>`,
  read relative to the server cwd and cached (:36). The files ship in the install:
  `/srv/agents/work/rust-builds/26139947/cfg/ai/` (34 files). `AIDesignSO` (AIDesignSO.cs) only carries
  `Filename`; the prefab's brain holds `Designs`/`DefaultDesignSO`. Bradley switches designs at runtime
  (`LoadAIDesignAtIndex(1)`, BradleyAPC.cs:1018).
- Codecs exist: `crates/rsf-proto/src/generated/protobuf/{ai_design, ai_state_container, ai_event_data,
  *_ai_event_data}.rs` (AIDesign: 1 availableStates, 2 stateContainers, 3 default, 4 description, 5 scope;
  container: 1 id, 2 state, 3 events, 4 inputMemorySlot; event: 1 type, 2 trigger, 3 inverted, 4 in, 5 out,
  6 id, 100–112 typed data).
- Prefab → design filename, brain params (SenseRange, VisionCone, CheckLOS, SenseTypes, MemoryDuration,
  MaxGroupSize…) and NPCPlayerNavigator params (Speed, fractions, Best*MaxDistance,
  MaxRoamDistanceFromHome, FaceTargetChaseDistance, CanPathFindToChaseTargetIfNoMovePoint, …): **not
  dumped anywhere**. Name matching is a guess (scientistnpc_roam → scientist.roam, tunneldweller →
  scientist.mt?).
- Truth today: `entities.json` = entity fields only (ScientistNPC `aimConeScale`,
  `AdditionalLosBlockingLayer`, `loadouts`, `LegacyNavigation`, `shortRange`, …; no components);
  `spawngroups.json` `.npcs` = loadouts + navmesh (tools/truth/src/SpawnGroupDump.cs:123), spawner
  entries carry NPCSpawner modifiers (`UseStatModifiers`, SenseRange, TargetLostRange, CheckLOS,
  `VirtualInfoZone: "AIInformationZone:<name>"`). No zone/point/path/grid data in any truth file; tools/tap
  has nothing on brains.
- Needed: per NPC prefab — brain fields + `Designs[].Filename`, navigator + RustNavMeshAgent fields; per
  zone (monument scenes, memory "truth-monument-triggers") — OBB, `Virtual`, `ShouldSleepAI`, grid
  cells (order), move points (pos, radius, WaitTime, LookAtPoints, parent active), cover points (pos,
  forward, coverDot), paths, WakeAIZ radii, and a post-bake `distancesToCover` snapshot.

## 6. Engine dependencies a port must model

| Dependency | Where | Note |
|---|---|---|
| Time.time | think gate, timers, Chase/Combat schedules, AIPoint `Invoke(ClearUsed, d)` | sim clock |
| **realtimeSinceStartup** | AIThinkManager budget, memory timestamps/Forget, TimeSinceThreat, AIMemoryBank slot times, navigator movement delta, zone ProcessDistances budget | wall clock in vanilla → must be recorded/pinned for replays |
| Think scheduling | AIThinkManager round-robin + 2 ms budget, splice alternate frames; Scarecrow extra 0.1 s invoke | pin "which brain thought on which frame" first |
| Player/brain grids | `PlayerGrid.Query`, `BrainGrid.Query` (2D cells, order) | result order feeds SetKnown order → list order → GetNearest/GetBestTarget ties |
| LOS raycasts | `IsPlayerVisibleToUs` (mask 0x48A12001 = layers 0,13,16,21,23,27,30 + extra), `IsVisible`, Linecast 0x48A12101 (+layer 8) in Chase/GetBestMovePointNear | rsf-physics; `entity/guards.rs` has IsVisibleSpecificLayers |
| Navmesh | `BaseNavigator.SetDestination` (BaseNavigator.cs:487: Base vs NavMesh type via raycast mask 1<<21 + nearest navmesh 1 m, `SampleDestination`, `RustNavMeshHelpers.CalculatePath`, `Agent.SetPath`), `GetNearestNavmeshPosition`, `RustNavMeshAgent` stepping, NavMeshLinks, `ReachedPosition` | rsf-nav (libRustNative) as for Gen2 |
| Base navigation | BaseNavigator.cs:896-935 raycast + SphereCast (mask 0xA10100) on building | inside bases |
| Terrain/biome/topology/water | `IsPositionABiome*/Topology*`, `IsAcceptableWaterDepth`, `WaterSystem.OceanLevel` | roam/flee scoring |
| AIInformationZone | `GetForPoint` (OBB, first non-virtual containing, else nearest), `GetBestMovePointNear`, `GetBestCoverPoint` (uses `distancesToCover` only when `!isDirty`), `GetNearestPath`; zone sleep/wake via WakeAIZ player spheres | data + budgeted path bake |
| AIPoint usage | `SetUsedBy(e, d)` = Invoke timeout; shared across NPCs | cross-NPC coupling |
| Entity state | health, `lastAttackedTime/Attacker`, `lastDealtDamage*`, safe zone, wounded/sleeping, modelState.ducked/aiming, `TimeSinceLastNoise`/`CanLastNoiseBeHeard`, mounts | mostly exists in rsf-server |
| Weapons | AttackEntity effectiveRange/aiOnlyInRange/attackLength*/attackSpacing, `ServerUse` (shots pinned today: npc/shots.rs), reload, ThrownWeapon `DoThrow` coroutine (1.5 s), healing coroutine (1 s/2 s) | |
| Network | `SetDucked` → SendNetworkUpdate, Relaxed flag, Reserved3 flag, gestures, `ClientChangeState` RPC (if SendClientCurrentState) | visible in capdiff |

## 7. Recommended port order (each step vector-probeable)

| # | Piece (engine-free first) | Vector probe |
|---|---|---|
| 1 | Design decode (rsf-proto) + `AIStateContainer.Init`, `BaseAIEvent.Tick/Reset/PostExecute`, `AIEvents.Init/Tick/FindNextEventBlock`, `SwitchToState` order | `AIEvents.Tick` (per-event executeTimer/deltaTime/Result in+out, fired id), `TimerAIEvent.Reset` (rng before/after) |
| 2 | `AIMemoryBank`, `SimpleAIMemory.SetKnown/Forget/SetLOS` (injected realtime clock) | list contents in order |
| 3 | Every `*AIEvent.Execute` (memory + small entity facts) | Result, slot writes |
| 4 | `GetNearest` (keep bug), `IsTargetInVision`, `IsValidSenseType`, `AiCaresAbout` (LOS answered from record), `GetBestTarget`, `EngagementRange` | `AiCaresAbout`, `GetBestTarget` |
| 5 | Truth dump: brain/navigator params, design filenames, zones/points/paths/grid (prereq for 6+) | — |
| 6 | `HumanPathFinder.GetBestRoamPoint`, zone `GetBestMovePointNear`/`GetBestCoverPoint`/`GetMovePointsInRange`/`GetForPoint`, `BasePathFinder.*` (navmesh answered) | args, result, rng |
| 7 | State bodies (ScientistBrain, then Scarecrow): navigator calls, facing, duck, AIPoint claims, draws | StateEnter/Think/Leave |
| 8 | `Senses.Update` gates, `UpdateAgressionTimer`, `Think`, first-think delta; pin AIThinkManager visit frames | per-think snapshot |
| 9 | `BaseNavigator.SetDestination/UpdateMovement`, `NPCPlayerNavigator`, `SetAimDirection`+`ModifyAIAim` over rsf-nav | Gen2-style life oracle (pos/rot per tick) |
| 10 | `TickAttack`, `ShotTest`, `TriggerDown`, `CancelBurst`, Scarecrow `Attack`/beancan → existing pinned npc/shots.rs, npc/throws.rs | burst windows |
