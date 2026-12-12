# Gen2 animal AI — senses, blackboard, encounter timer, prefab parameters (build 26139947)

Split from research/ai/brain-map.md (FSMs per species, runtime, states; `G/`, `A/` and census
conventions are in its header). Section numbers are the original ones.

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

Exported since (data/ai/prefabs-26139947.jsonl, livestock-26139947.jsonl; docs/server/AI.md). Per animal
prefab, dump every serialized field of these components (nested `[Serializable]` state and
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
