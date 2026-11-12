# HumanNPC navigation and weapon use: port recon (build 26139947)

Recon, 2026-11-12. `D = out/decomp/26139947/src/Assembly-CSharp/`; refs are `file:line` under D.
Scope: Gen1 `HumanNPC`/`ScientistNPC` (+ the scarecrow paths they share via `NPCPlayer`). Gen2
`ScientistNPC2` (`scientist2*.prefab`, `NpcShootingComponent`) is a separate FSM path, not covered.
Agent internals: research/ai/locomotion.md § 1 (not repeated here).

## 1. Who drives what, and when

| Clock | Source | Delta | Does |
|---|---|---|---|
| Brain think | `AIThinkManager.ProcessQueue(Human)` per frame (ServerMgr.cs:1349), 2 ms wall budget, round-robin index (AIThinkManager.cs:89) → `HumanNPC.TryThink` → `ServerThink_Internal` (NPCPlayer.cs:360) | `Time.time − lastThinkTime` | `Brain.ShouldServerThink` = `Time.time > lastThinkTime + 0.25` (BaseAIBrain.cs:1339, ScientistBrain.cs:637) → states + AI events (AttackTick is `VeryFast` = 0.1 s, so every think, AttackTickAIEvent.cs:15) |
| Nav movement | `BaseAIBrain.StartMovementTick`: `InvokeRandomized(TickMovement, MovementTickStartDelay=1, 0.1, 0.01)` (BaseAIBrain.cs:1464) → `DoMovementTick` → `Navigator.Think` (:1494–1500) | **`realtimeSinceStartup` diff** (wall clock) | `BaseNavigator.UpdateMovement` (BaseNavigator.cs:769) |
| Agent | `RustNavMeshAgent.TickEnabledComponents` per frame (ServerMgr.cs:1322) | `Time.deltaTime` | advances the Detour corridor only (see § 2) |
| Legacy movement | `NPCPlayer.ServerInit`: `InvokeRandomized(TickMovement, 1, 0.1, 0.01)` (NPCPlayer.cs:143) | wall | **no-op** for HumanNPC (`IsNavRunning()` false, :376/:403) — but each repeat still draws `Random` (InvokeHandlerBase.cs:75) |
| Non-load-balanced think | `InvokeRepeating(ServerThink_Internal, 0, 0.1)` (NPCPlayer.cs:125) | — | skipped: `HumanNPC.IsLoadBalanced` = true (HumanNPC.cs:55); scarecrow uses AIThinkManager too |

Only the brain clock is game-time; both movement clocks are wall-clock deltas → a port/replay must
pin or record them (same issue as Gen2 frame dt).

## 2. BaseNavigator over RustNavMeshAgent

Same `Rust.Ai.Gen2.RustNavMeshAgent` class as our Gen2 port (`crates/rsf-ai/src/agent`). Wiring:
`NPCPlayer.ServerInit` sets `NavAgent.updatePosition = updateRotation = false` and, when
`!LegacyNavigation`, `BaseNavigator.Init(this, NavAgent)` (NPCPlayer.cs:134–141). Init copies
`Acceleration`, `TurnSpeed`→`angularSpeed`, area mask `"Walkable"` (BaseNavigator.cs:246).

**The agent never touches the transform.** With both update flags off, `MoveInternal`'s rotation
write is skipped (RustNavMeshAgent.cs:2106) and `SyncWorldPosWithNavPos` returns before writing
(:2160); the Burst job gets flag byte `8` only (:2390). The navigator copies the agent's nav
position into `ServerPosition` at 10 Hz (wall), so the body lags the corridor by ≤ 0.1 s.

Batched vs unbatched: `TryQueuePathFollowing` (:2385) refuses `canOpenDoors`, `canSwim`, direction
override, independent navmesh, `isScientist` (= `Is<ScientistNPC2>` only, :1401). HumanNPC is
therefore batched (Burst `MovementTransformJob`) **unless its prefab sets `canOpenDoors`** — prefab
field, not yet in truth. Our animals turned out unbatched with "cause not found" (AI.md § Locomotion
boundary); expect the same question here. `npcDoorsWillOpen` = `canOpenDoors || IsNpcPlayer()`
(:461, :1402) → **true for every NPCPlayer**: Detour paths pass NPC door gates.

| Method | Behaviour (BaseNavigator.cs) |
|---|---|
| `SetDestination(pos, NavigationSpeed, updateInterval, sampleDist)` :458 | speed enum → fraction: Slowest .16 / Slow .3 / Normal .5 / Fast 1 (prefab fields :88–94, `GetSpeedFraction` :670) |
| `SetDestination(pos, fraction, …)` :487 | gates `AI.move`, `AI.navthink`; **returns false if `CanUseNavMesh && !Agent.isOnNavMesh`** (:497); `updateInterval` throttle on `Time.time − lastSetDestinationTime` (:501, :661); `ReachedPosition` (dist ≤ `StoppingDistance` 0.5, :964) → true w/o path; nav type: `CanUseBaseNav && CanUseNavMesh` → `DetermineNavigationType` (Raycast down 1 m, mask Construction 2097152, else navmesh sample 1 m, :642) else NavMesh/AStar; NavMesh branch: `SampleDestination(pos, min(d,1))` (:622, second try at 2 m within snap range), `SetCurrentNavigationType(NavMesh)` → `SetNavMeshEnabled(true)` (+`PlaceOnNavMesh(0)`), then `AI.usecalculatepath` (default true): `RustNavMeshHelpers.CalculatePath(transform.position, dest, filter, path, npcDoors)` (fresh nearest-poly, RustNavMeshHelpers.cs:97/135), status must be complete, `Agent.SetPath`; fallback `Agent.SetDestination`. Optional `avoidancePriority = Random(0,21)+⌊f·80⌋` (:615, only `SpeedBasedAvoidancePriority`) |
| AStar `SetDestination(BasePath, node, f)` :419 | used when `!CanUseNavMesh` and `AStarGraph` set (cargo scientists: truth `navmesh: false`); `AStarPath.FindPath`; movement = `MoveTowards(speed·dt)` :872 |
| Base nav :896 | `CanUseBaseNav` (pets); every `baseNavMovementFrameInterval`=2 ticks; Raycast + SphereCast(0.25) mask 10551552, step-up 1.7 |
| `UpdateMovement` :769 | stuck timer (only `TriggerStuckEvent`); target = `Agent.nextPosition + up·baseOffset` (:838); `ValidBounds` else `Kill()`; `UpdateSpeed`: `Agent.speed = Speed·fraction` (low-health cap, swim ×0.25) — writes `_desiredSpeed` directly, no gait table (RustNavMeshAgent.cs:523) |
| `UpdatePositionAndRotation` :868 | NavMesh: `ReachedPosition(Agent.destinationWS)` → `Stop()` (disables agent → leaves `enabledComponents`); `ServerPosition = moveTo` every tick; then `ApplyFacingDirectionOverride` if mode ≠ None |
| `NPCPlayerNavigator.UpdatePositionAndRotation` (NPCPlayerNavigator.cs:46) | no override: `SetAimDirection(Agent.desiredVelocityWS.normalized)` (= last frame's `_velocityNS`) for NavMesh; `Direction2D` for AStar/Base |
| `ApplyFacingDirectionOverride` (NPCPlayerNavigator.cs:61) | Direction mode: aim = stored dir; Entity mode: `GetAimDirection(self, target)`: ≤0.75 m 2D → flat dir; else `(target.eyes − 0.15 up, or +0.1 up if sleeping/wounded, or CenterPoint) − self.eyes.position` normalized (:83–107) |
| `CanUpdateMovement` (NPCPlayerNavigator.cs:27) | alive, not wounded; dormant or `!syncPosition` → `SetDestination(ServerPosition)` and stop |
| `PlaceOnNavMesh(yOff)` :336 / `Warp` :368 | sample 6 m (30 swimming), `Agent.Warp` + `transform.position =` |
| `ForceToGround` :321 | Invoke 0.5 s → Raycast down 1000, mask 10551296 → `ServerPosition` |
| Off-mesh links :969 | dead code: `isOnOffMeshLink` is false without Unity navmesh (RustNavMeshAgent.cs:777) |
| `MaxRoamDistanceFromHome` -1, `BestMovementPointMaxDistance` 10, `BestCoverPointMaxDistance` 20, `BestRoamPointMaxDistance` 20, `FaceTargetChaseDistance` 10, `topologyPreference` | prefab fields (:103–132); consumed by ScientistBrain states (§ 5), topology/biome helpers :1059–1122 (roam scoring only in BasePathFinder, not HumanPathFinder) |

Brain call sites (ScientistBrain.cs): Chase :75–160 (move points, `GetRandomPositionAround`,
Normal/Fast), Combat :204–214 (1-in-3 duck + Stop, else strafe `GetRandomPositionAround(start,1)`),
Cover :275–320 (duck, heal, reload), Dismounted :341, MoveToVector3 :433 (Fast, interval 0.5),
Roam :468 (`GetBestRoamPoint`, Slow), TakeCover :557–605, Blinded :13. Scarecrow chase:
ScarecrowBrain.cs:132–175 (Fast, interval 0.25).

## 3. Body: position, eyes, flags, network

| Item | Vanilla |
|---|---|
| Position | `ServerPosition = agent pos + baseOffset` per nav tick (BaseNavigator.cs:893); no ground raycast on the navmesh path (y is the Detour surface) |
| Inherited velocity | `ApplyInheritedVelocity` → `BaseNpc.GetNewNavPosWithVelocity`: navmesh Raycast to `pos + v·fixedDeltaTime` (NPCPlayer.cs:161, BaseNpc.cs:647) |
| Aim | `HumanNPC.SetAimDirection` (HumanNPC.cs:233): `ModifyAIAim(dir, GetAimSwayScalar())`, then `eyes.rotation = Lerp(eyes.rotation, LookRotation(dir, transform.up), (Time.time − lastAimSetTime)·25)` → snaps when ≥ 40 ms since last set (nav tick is 0.1 s), no-op on a 2nd call in the same frame; `viewAngles = eyes.rotation.euler`; **`ServerRotation = eyes.rotation` (full pitch)**. Parented: lerp in parent space (:258–266); mounted: clamp to seat pitch/yaw, `Slerp(·, ·, dt·70)` (:246–254, :269) |
| Gotchas | `transform.up` is the *pitched* body up (feedback into LookRotation). `eyes.position = pos + transform.rotation·(0,1.5,0)` (PlayerEyes.cs:54,130) → pitch moves the eye/muzzle origin; `viewOffset` (duck) only updates via `eyes.NetworkUpdate`, which NPCs don't get (BasePlayer.cs:16010) → NPC eyes stay at standing height even ducked; only `IsPlayerVisibleToUs` uses `worldCrouchedPosition` |
| `ModifyAIAim` (BaseProjectile.cs:782) | adds `(PerlinNoise(t,t)−.5)·k·deltaTime` to dir.y and `(PerlinNoise(t+.1,t+.2)−.5)·k·deltaTime` to dir.x; `t = Time.time·(aimSwaySpeed+aiAimSwayOffset)`; `k = (aimSway+aiAimSwayOffset)·fade(sin(2·Time.time))·sway`; `GetAimSwayScalar = 1 − InverseLerp(1,3, Time.time − lastGunShotTime)` (HumanNPC.cs:219). Deterministic given `Time.time`, frame `deltaTime` and native `Mathf.PerlinNoise` |
| Duck | `SetDucked` → `modelState.ducked`, `SendNetworkUpdate` (HumanNPC.cs:135) |
| Relaxed | `PlayerFlags.Relaxed` on Idle/Roam/Patrol/FollowPath/Cooldown (ScientistBrain.cs:655) |
| aiming | `modelState.aiming` true for the 1.5 s throw wind-up, no explicit send (NPCPlayer.cs:555–560) |
| Wire | position+rotation by the entity position tick `InvokeRandomized(NetworkPositionTick, 0.1, 0.095, 0.005)` (BaseEntity.cs:3101; `PositionTickRate` 0.1, NPCPlayer.cs:71); `GetNetworkTime` = `lastPositionUpdateTime` unless stale (:392); viewAngles/modelState/flags/held item ride `SendNetworkUpdate` snapshots |

## 4. Weapons

### Equip / loadout
- `ServerInit`: `EquipLoadout` = `Random.Range(0, loadouts.Length)` → `GiveToPlayer` (NPCPlayer.cs:151); `Invoke(EquipTest, 0.25)` → `EquipWeapon(skip=true)`: belt slot 0 active (`UpdateActiveItem` → SendNetworkUpdate, BasePlayer.cs:15557), `ResetAttackCooldown`, `TopUpAmmo` (:327). `OnHeldChanged` → `StartAttackCooldown(deployDelay·0.9)` (AttackEntity.cs:338) — skip resets only if called after it.
- `ScientistNPC.EquipWeapon` (ScientistNPC.cs:136): `Random.Range(0,3)==0` → flashlight + `InvokeRandomized(LightCheck, 0, 30, 5)`, else lasersight lit. Already ported: `npc::equip`.

### Attack decision (HumanNPC.TickAttack, HumanNPC.cs:155)
- `dot(eyes.BodyForward, dir to target.CenterPoint)`; LOS → `targetAimedDuration += delta` if dot > 0.2; no LOS → reset if dot < 0.5, `CancelBurst()`.
- Fire when aimed ≥ 0.2 s, LOS, and `IsTargetInRange` = 3D dist ≤ `EngagementRange` = `effectiveRange·(aiOnlyInRange?1:2)·Brain.AttackRangeMultiplier` (:125, :350); else `CancelBurst`.
- LOS = `Brain.Senses.Memory.IsLOS` (senses use `CanSeeTarget`): `IsPlayerVisibleToUs(p, offset, 1218519041 | 1<<AdditionalLosBlockingLayer)` (HumanNPC.cs:361): from our standing/crouched/mounted eye to {their CenterPoint, feet, eyes} **and** back; each ray is `IsVisible(Ray)` = trace target's world OBB, then `GamePhysics.Trace` (BaseEntity.cs:4315–4360). Mask 1218519041 = Default|VehicleDetailed|World|Construction|Terrain|VehicleLarge|Tree (`ENTITY_LINE_OF_SIGHT_CHECK`).
- `GetBestTarget` scoring (HumanNPC.cs:409).

### Fire cadence (NPCPlayer.ShotTest :227, TriggerDown :312)
- Gun with `contents ≤ 0` → `ServerReload()`, no shot; `NextAttackTime > now` → no shot.
- `attackLengthMin == −1` → single `ServerUse(damageScale, 1)`.
- Else burst: `InvokeRepeating(TriggerDown, 0, 0.01)` + immediate `TriggerDown`; `triggerEndTime = now + Random.Range(min, max·(dist ≤ shortRange 10 ? attackLengthMaxShortRangeScale : 1))` (:269/:273). Each TriggerDown → `ServerUse` (gated by `repeatDelay` cooldown) → shots land on the **first frame** after each cooldown (frame-quantized); past end → cancel, `nextTriggerTime = now + attackSpacing`. `CancelBurst(0.2)` trims the end (:288).
- `ScientistNPC.ShotTest` → `Alert()` (radio chatter type) (ScientistNPC.cs:79).

### BaseProjectile.ServerUse (BaseProjectile.cs:804)
1. cooldown gate; empty → `SignalBroadcast(DryFire)` + raw cooldown 1 s.
2. `ModifyAmmoCount(−1)` (InvalidateNetworkCache + item dirty; no explicit send).
3. mounted/parented NPC → `SetAimDirection(GetAimDirection())` (:828).
4. `StartAttackCooldownRaw(repeatDelay)`; origin `owner.eyes.position`, dir `MuzzlePoint.forward` (or `eyes.BodyForward` if `useOwnerForward`) — MuzzlePoint is a held-model transform: engine dependency.
5. `SignalBroadcast(Attack, "", null, attackEffect, maxAttackEffectDistance)` → `SignalFromServerEx` RPC (or the occlusion/long-distance variant, BaseEntity.cs:3583).
6. per `numProjectiles`: dir = `AimConeUtil.GetModifiedAimConeDirection(projectileSpread + GetAimCone() + aiAimCone·aimConeScale(HumanNPC 2.0), dir)` (`insideUnitCircle`, AimConeUtil.cs); `GamePhysics.TraceAll(ray, thickness, 300, mask 1220225793 = SERVER_BULLET − Water)`; skip non-entities (world geometry does **not** stop the loop — the `IsVisible(eye, hit, 300)` check does), NPC-vs-NPC (non-Horror) hits, non-Shootable colliders; `CalculateDamage` × `damageScale · npcDamageScale`; hit delayed by `Invoke(dist/velocity)` if > 0.2 s; `OnAttacked` + `ServerProjectileHit` + Flesh `ImpactEffect` for players/NPCs; break on blocking entity.
7. `CreateProjectileEffectClientside(..., seed = Random.Range(1,100), forced scale 2, distanceOverride)` → `EffectNetwork.Send` (:937, :1684). Already ported downstream of the pinned aim: `npc::shots`.

`GetAimCone` (:1181) server branch: `(aimCone[·burstScale] [+ recoil curve] + aimconePenalty + stancePenalty·scale)·sightScale + sightOffset` (mods via child hash).

### Reload / ammo
- `ServerReload` (:732): if not reloading, `lastReloadTime = now`, `StartAttackCooldown(reloadTime)`, `Signal.Reload` (weapon if `sendReloadSignalFromServer`, else owner), `SetAmmoCount(capacity)` → infinite ammo.
- Triggers: ShotTest on empty, Cover state `AttemptReload` (ScientistBrain.cs:316, only if `contents < capacity`). `HumanNPC.NeedsToReload/Reload` are stubs (false/true, :375).
- `TopUpAmmo` = `SetAmmoCount(capacity)` (:719).

### Melee (BaseMelee.ServerUse :833)
- HumanNPC: `NPCPlayer.MeleeAttack` (:296) has **no callers** in this build. Scarecrow/gingerbread: `BaseAttackState` → `ScarecrowNPC.StartAttacking` → `ServerRotation = LookRotation(target − self)`, `attackEntity.ServerUse()` (ScarecrowNPC.cs:209).
- ServerUse: cooldown `repeatDelay·2`, owner `SignalBroadcast(Attack)`, `swingEffect` via `Effect.server.Run`, `Invoke(ServerUse_Strike, aiStrikeDelay=0.2)`.
- Strike (:860): from `eyes.position` along `BodyForward`: ray (r 0) then sphere (r `attackRadius`, start −0.2) `TraceAll` len `effectiveRange+0.2`, mask 1220225809 (`SERVER_BULLET`); skip self / same `Categorize()`; `OnAttacked(HitInfo(owner, e, Slash, Σdamage·npcDamageScale))`, `ImpactEffect` (Flesh or collider material). No Random.

### Throw (NPCPlayer.TryUseThrownWeapon :493, ThrownWeapon.ServerThrow :194)
- Gate: 10 s per-NPC cooldown (`lastThrowTime`, also set when no grenade found), 2 < dist < 20, `IsVisible(CenterPoint, target.pos)` (mask 1218519041).
- `UpdateActiveItem(grenade)` → coroutine: `aiming` on, wait 1.5 s, `SetAimDirection(Direction(target, self))`, `ResetAttackCooldown`, `ServerThrow(target.pos)`, aiming off, `Invoke(EquipTest, 0.5)` (:553).
- ServerThrow: `Signal.Throw`; spawn `prefabToThrow` at eyes, rot `LookRotation(−fwd)`; dir `fwd + AngleAxis(10, right)·up` (20° retry), `GetThrowVelocity` ballistic (:239; NaN → 5); tumble `Random.Range(−1,1)×3` (:229); `Spawn`; `UseItemAmount(1)`. Fuse `TimedExplosive.cs:293` Random.
- Scarecrow: chase-state 20 % roll + 0.2–0.5 s delay (ScarecrowBrain.cs:132–133), global `NextBeanCanAllowedTime` (NPCPlayer.cs:528). Already pinned: `npc::throws`.

### Healing
`CoverState`: hp ≤ `HealBelowHealthFraction` and `Random ≤ HealChance` (ScientistBrain.cs:281) → `UseHealingItem` coroutine: 1 s, `MedicalTool.ServerUse`, `Heal(Max)`, 2 s, `EquipWeapon` (HumanNPC.cs:443).

### What a replay compares
| Action | Wire result |
|---|---|
| Equip / held swap | snapshot (`svActiveItemID`, held entity flags) |
| Shot | `SignalFromServerEx(Attack)` on weapon (or occlusion variant), `Effect` Projectile (seed, scale 2, distanceOverride), impacts, victim damage/updates |
| Dry fire / reload | `SignalFromServer(DryFire/Reload)` |
| Melee | owner `SignalFromServerEx(Attack)`, swing Effect, after 0.2 s ImpactEffect + victim |
| Throw | `Signal.Throw`, grenade entity spawn (uid, pose, velocity), item amount, re-equip 0.5 s later |
| Move/aim/duck | position-tick `EntityPosition`, snapshots for viewAngles / modelState / Relaxed |

## 5. NPCDoorTriggerBox (NPCDoorTriggerBox.cs, Door.cs:476–575)

- Created at runtime, not prefab data: `Door.ServerInit` (or `PostServerLoad` on a save) → `InitializeNpcInteraction` (Door.cs:511): a lock slot forces `canNpcOpen = false` (then only navmesh "Not Walkable" modifier volumes); otherwise a child GameObject "NpcTriggerBox", layer 18 (Trigger), trigger `BoxCollider` center 0, size `AI.npc_door_trigger_size` (1.5) cubed, registered in a static `SparseGrid` (`AllDoors`).
- `OnTriggerEnter` (:28): skip if door missing, locked, open (non-security) or closed (security); `(other.layer & 17) > 0` (bitwise AND on layer *numbers*, not a mask — matches Player-Server 17 and layers sharing bits) and `BasePlayer.IsNpc` and not security → `door.SetOpen(true)`. Needs a physics trigger-enter event from the moving NPC collider.
- `TryOpenDoorFor` (:46): called from `RustNavMeshAgent.TryOpenDoors` (:2346) only when the agent's `canOpenDoors`, after unbatched moves: neighbours in the SparseGrid, door unlocked/closed/non-security, within `2·trigger_size` → `SetOpen(true)`.
- No close cooldown here: `SetOpen` → `Flags.Open`, `SendNetworkUpdateImmediate`, blockage checks (Door.cs:1091). Only `ForceOpenNPCDoor` (entity message) auto-closes after 5 s (:569). `RustNavDoorGates` mirror door state into Detour door-gate polys (`npcDoorsWillOpen` paths ignore closed NPC doors).

## 6. AIInformationZone / AICoverPoint / AIMovePoint

- Registry: static `zones` list, added in `Init` on `Start`/`OnEnable` (AIInformationZone.cs:141–180); `areaBox = OBB(transform pos, lossyScale, rot, bounds)`. `GetForPoint` (:545) = first non-virtual zone whose OBB contains the point (list order!), else nearest zone origin. `HumanNPC.GetInformationZone` caches 5 s; `VirtualInfoZone` wins (HumanNPC.cs:111; spawners set it, truth spawngroups.json has `VirtualInfoZone` names).
- Points = child components found at init (`AddInitialPoints` :446: `AICoverPoint`, `AIMovePoint` incl. inactive, `NavMeshLink`, `AIMovePointPath`), plus dynamic: `NPCDwelling` `AddDynamicAIPoints`, `DynamicDungeon`/`GenerateDungeonBase` `Merge`. Optional `AIInformationGrid` (CellSize 10, bounds) used when `AI.usegrid` (default true).
- `SetMovePointTerrainYOnEnable`: raycast down mask 8454144 (World|Terrain), +0.1 (:182).
- Point data: transform position + forward, `AICoverPoint.coverDot` (0.5), `AIMovePoint.radius` (1), `WaitTime`, `LookAtPoints` transforms; path `LoopMode` + ordered Points; usage lock `SetUsedBy(user, dur)` = Invoke clear (AIPoint.cs).
- Cover distances: `BudgetedTick` → `ProcessDistancesAttempt()` returns **true without computing** (:305), so `distancesToCover` stays empty and `GetBestCoverPoint` (:703) always uses straight distance. Scoring is pure arithmetic over points (no physics).
- `GetBestMovePointNear` (:588): score + optional LOS `HumanNPC.CanSeeTarget(target, point − self)` (or Linecast mask 1218519297); `returnRandom` picks `Random.Range(0, array.Length)` — with the grid the array is the 2048-slot buffer (AIInformationGrid.cs:19), so it can return null/stale points.
- Extraction: none today. tools/truth exports per-prefab `navmesh` flag + loadouts (SpawnGroupDump.cs:151) only. Zones live in monument prefabs (FindPrefab does not load them — memory "truth monument triggers"): dump `AIInformationZone.zones` after world load (SceneDump.cs) → per zone: root path, OBB, Virtual/ShouldSleepAI, grid, ordered cover/move points (pos, rot, coverDot, radius, WaitTime, LookAt, parent active), paths. Also add BaseNavigator/NPCPlayer/HumanNPC prefab fields: `LegacyNavigation`, `canOpenDoors`, `baseOffset`, speeds/fractions, `StoppingDistance`, `aimConeScale`, `damageScale`, `shortRange`, brain `AttackRangeMultiplier`/`SenseRange`/`VisionCone`/`HealChance`, weapon `aiAimCone`, `aiAimSwayOffset`, `aimSway(Speed)`, `attackLength*`, `attackSpacing`, `repeatDelay`, `reloadTime`, `effectiveRange`, `aiOnlyInRange`, `npcDamageScale`, `MuzzlePoint` local pose.

## 7. UnityEngine.Random sites (nav + weapon paths)

| Site | Drives |
|---|---|
| NPCPlayer.cs:119 | `randomOffset` (legacy DesiredMoveSpeed, unused by HumanNPC nav) |
| NPCPlayer.cs:143, BaseAIBrain.cs:1464, BaseEntity.cs:3101, ScientistNPC.cs:50/151 | `InvokeRandomized` repeat jitter (InvokeHandlerBase.cs:75), one draw per fire |
| NPCPlayer.cs:155 | loadout pick |
| NPCPlayer.cs:169 | `RandomMove` (no callers found) |
| NPCPlayer.cs:269 / :273 | burst length |
| ScientistNPC.cs:75, :124 | radio chatter delay / effect pick |
| ScientistNPC.cs:107 | death effect pick |
| ScientistNPC.cs:142 | flashlight vs laser |
| HumanNPC.cs:494 | corpse loot slots |
| BaseNavigator.cs:615 | avoidancePriority (prefab-gated) |
| BasePathFinder.cs:44 | `GetRandomPositionAround` insideUnitCircle (ScientistBrain.cs:13, :110, :147, :214) |
| HumanPathFinder.cs:73 | roam point score jitter |
| AIInformationZone.cs:656 | random move point |
| AIMovePoint `GetRandomLookAtPoint` | look-at pick |
| ScientistBrain.cs:93, :127 | chase re-path interval |
| ScientistBrain.cs:204, :206, :212 | combat duck roll + timers |
| ScientistBrain.cs:281 | heal chance |
| ScarecrowBrain.cs:132, :133 | throw delay, 20 % beancan |
| AimConeUtil `GetModifiedAimConeDirection` | per-projectile cone (insideUnitCircle) |
| BaseProjectile.cs:937 | projectile effect seed |
| ThrownWeapon.cs:229 | tumble ×3 |
| TimedExplosive.cs:293 | fuse |

Not Random: `ModifyAIAim` sway (PerlinNoise of Time.time), melee strike, cover/move scoring (except above).

## 8. Engine dependencies

| Kind | Calls |
|---|---|
| Native nav (libRustNative) | `SamplePosition` (1/2/6/30 m), `CalculatePath` (fresh start poly, NPC doors on), corridor set/move/corners (agent), `Raycast` (inherited velocity) |
| Physics | LOS `GamePhysics.Trace` mask 1218519041 + target world OBB; bullets `TraceAll` sphere(thickness) 300 m mask 1220225793 + `IsVisible`; melee `TraceAll` mask 1220225809; nav-type Raycast 2097152; ForceToGround 10551296; base-nav Raycast/SphereCast 10551552; move-point Y 8454144; Linecast 1218519297; door `OnTriggerEnter` |
| Math (native) | `Quaternion.LookRotation/Lerp/Slerp/Euler`, `Mathf.PerlinNoise`, `insideUnitCircle`, `AnimationCurve.Evaluate` (recoil aimcone curve if `overrideAimconeWithCurve`) |
| Time | `Time.time`, `Time.deltaTime` (sway, agent), `realtimeSinceStartup` (nav + think budget), `fixedDeltaTime` |
| Invokes | TriggerDown 0.01 s repeat, ServerUse_Strike 0.2 s, delayed bullet hits, EquipTest 0.25/0.5 s, throw/heal coroutines, AIPoint clears, movement ticks |
| Transforms | `MuzzlePoint` world pose, `transform.up` of the pitched body, parent/mount transforms |

## 9. Port order and offline checks

1. **Data**: truth zone dump + prefab fields (§ 6). Check: zone count/positions vs a bigmap scene dump.
2. **Pure functions, vector-probed** (pre/post state, `data/vector-probes/`): `BaseNavigator.GetSpeedFraction`, `HumanNPC.EngagementRange`, `NPCPlayerNavigator.GetAimDirection`/`TargetAimPositionOffset`, `BaseProjectile.ModifyAIAim` (needs PerlinNoise RE, as Rotate's sincos was), `HumanNPC.SetAimDirection` (unmounted), `AimConeUtil.GetModifiedAimConeDirection` (Random state in/out), `BaseProjectile.GetAimCone`, `ThrownWeapon.GetThrowVelocity`, `BasePathFinder.GetRandomPositionAround`, `HumanPathFinder.GetBestRoamPoint`, `AIInformationZone.GetBestCoverPoint` / `GetForPoint`.
3. **Fire timeline**: `ShotTest`/`TriggerDown`/`CancelBurst`/`ServerReload` as a state machine over (Time.time, cooldowns, burst end); probe-record per call; replays already pin the shots (`npc_shots`) so diff timing first, then let ours aim.
4. **Navigator over our agent**: `SetDestination` (+`SampleDestination`, `DetermineNavigationType`), `UpdateMovement`/`UpdatePositionAndRotation`, `Stop`/enable/disable; agent with update flags off. Probe `BaseNavigator.UpdateMovement` with agent nav pos in/`ServerPosition` out; settle batched vs unbatched by probing `TryQueuePathFollowing`'s result per HumanNPC.
5. **LOS / CanSeeTarget / TickAttack** on rsf-physics (probe pairs of eye/target with the bool result).
6. **Door triggers** (static grid + trigger enter + agent `TryOpenDoors`); probe `Door.SetOpen` callers with NPC positions.
7. **Brain** (ScientistBrain states, AIDesign events) last; the wall-clock movement/think clocks must be pinned from recordings, as Gen2 frame dt is.
