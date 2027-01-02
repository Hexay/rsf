# AI: what is ported where

Part of docs/server/AI.md (oracles, server wiring, navmesh there).

## Gen2 (`crates/rsf-ai`, `crates/rsf-nav`)

| Family | Where | Check |
|---|---|---|
| FSMComponent: hierarchy, tick/end/failure transitions, inherited self, >3 changes deferred, refresh 0.5 s / fast, slow-transition 1 s cache | `fsm/` | life oracle |
| Transitions: And/Or/Not (in-place invert), RandomChance, ElapsedTime(Randomized), Cooldown, Triggerable, TriggeredWithin, Dead, AlwaysValid | `fsm/trans.rs` | life oracle |
| BasicAnimalFsm graph (bear, polar bear, boar, stag, chicken), in add order | `animal/basic.rs` | life oracle |
| CritterAnimalFSM graph (rabbit, squirrel, crabs; patrol off), Deactivate / PlayRandomAnimation / Interested bodies, NoPlayerConnections, RecentlyHurt, IsInterestingLocation guards; prefab fields from its `InitShared` record | `animal/critter{,_states}.rs`, server `brain/critter.rs` | unit (`tests/critter_fsm.rs`), npcw1 poses (rabbit death, critters' deactivated poses) |
| Predator and sea FSM graphs (`Wolf2FSM`, `TigerFSM`, `CrocodileFSM`, `JellyfishFSM`, `SeaTurtleFSM`), `SimpleShark`, `LivestockAnimalFSM` (unwired) | `predator/`, `animal/shark*.rs`, `livestock_fsm/` | unit (`tests/predator.rs`, `tests/livestock_fsm.rs`) |
| State bodies: MontageLoop (Idle/Sleep), Roam (`TrySetRoamDestination`), Bite (`ScheduleDamage`), MoveToTarget + Chase override (no-path turn), Flee (`MoveAway` scoring, attempts, water), Dead (`PlayDeathAnim` clip choice, `StartRagdoll` delay) | `animal/{states,chase,dead,eqs}.rs`, run by `animal/bodies.rs` | life oracle (args of every engine call, `DoDamage`/`StartRagdoll` frame) |
| Agent: SetDestination, path following, speed/acceleration, pause, `isOnNavMesh`, `hasPath`, rotation | `agent/` | life oracle: position, next position, rotation, speed, `followingPath` at every tick |
| Montage clock (`RootMotionPlayer.PlayServerState.Step`) | `montage.rs` | life oracle (`isPlaying`, remaining) |
| Guards: IsHealthBelow, HasTarget, IsAfraidOfTarget, TargetIsInSafeZone, IsTargetInWater (non-players), TargetInRange (no player prediction), IsNavmeshReady | `life/script.rs` (oracle host), `rsf-server animal/brain/host.rs` | life oracle |
| Senses: NPCTeam stances, CanTarget, FindTarget, ShouldRefreshFast, NoteAttacker, TrySetTarget, TickTargeting (score + `BaseEntity.Distance` = OBB closest point) | `senses.rs` | life oracle |
| Sight: `SenseComponent.Tick` (refresh interval, sphere query, `UpdateEntityVisibility` → `IsInAnyRange` cone/rectangle/touch, LOS for players, clarity), `VisibilityStatus` upkeep and forgetting, Dictionary slot order, Hurt's simulated sighting | `vision/` | sight oracle |
| Scientist2FSM, _Shotgun and _Heavy graphs (`InitShared`, `AddTickBranchingTrans`, shared guard instances), State_Patrol (`TrySetPatrolDestination`), State_PatrolIdle, State_ScientistSurprised, State_DogFight, State_MoveToCoverHiddenFromTarget (its cover-point fallback unproven: it never found one in the recording), State_StayInCover, State_MoveToPointWithLosOnTarget, State_ScientistRush with NpcPushHelper, State_Search, State_Flank with NPCFlankSpot, State_ThrowGrenade, the target guards' bodies, `overrideDirectionWS` and `isScientist` eye rotation; `NpcShootingComponent` | `scientist/`, `agent/tick.rs` | unit (`tests/scientist.rs`); server host AI.md § Scientist2, npcw1 poses |
| Blackboard, NPCEncounterTimer | `blackboard.rs`, `encounter.rs` | unit |
| `UnityEngine.Random` (xorshift128) | `rng.rs` | life oracle (state after every call) |
| Navmesh queries, corridors (`RecastWrapper.Corridor*`), runtime tile/door edits, tile builds | `rsf-nav` | nav oracle, `+rsf.navtiles` |

Not ported: the scientists' barks (off by default: `ai.npcbarksenabled`); food/fire detection; the eye transform's matrix → quaternion step
(≤ 2 ulps of clarity); FrogFSM's stopIdle, the critters' patrol branch and hearing
(`Trans_LoudNoiseNearby` false), steering agents' `RotateTowardsFlat`.

## Gen1 NPCs (`crates/rsf-npc`)

| Piece | Where |
|---|---|
| `AIDesign` from the install's `cfg/ai/<Filename>` (rsf-proto codec), containers in file order | `design.rs` (`tests/designs.rs`: all 34 decode) |
| `BaseAIEvent` + all 27 subclasses (rates, Reset draws, Execute) | `event.rs`, `event_input.rs` |
| `AIEvents.Tick` (And blocks, first passing trigger wins), `AIMemory` banks | `events.rs`, `memory.rs` |
| `Think`, `SwitchToState` (both overloads, `OnStateChanged` → Relaxed), aggression timer, blinding | `brain.rs` |
| ScientistBrain states (Chase, Combat, CombatStationary, Cover, TakeCover, Roam, Dismounted, MoveToVector3, Blinded, KillSelf, MountAPC) + base FollowPath / MoveTowards / NavigateHome / Mounted / Flee | `scientist.rs`, `scientist_move.rs`, `base_states.rs` |
| ScarecrowBrain states (Idle, Chase + beancans, Attack, Roam, BaseFlee) | `scarecrow.rs` |
| Senses: `AIBrainSenses` Update/AiCaresAbout (incl. `CanLastNoiseBeHeard`)/known-players LOS, `SimpleAIMemory`, GetNearest* (vanilla's "last in range" bug kept), `HumanNPC.GetBestTarget` | `senses.rs`, `sense_memory.rs`, `sense_query.rs` |
| `BaseNavigator` destination layer: SetDestination (both overloads; NavMesh branch only), SampleDestination, SetCurrentNavigationType, SetNavMeshEnabled, PlaceOnNavMesh, Warp, Stop, over `AgentHost` (rsf-ai's agent on the server) | `navigator.rs` |
| Fire timeline: `HumanNPC.TickAttack`, `NPCPlayer.ShotTest`/`TriggerDown`/`CancelBurst` over `Arms` (the shot = `ServerUse`, engine) | `weapons.rs` |
| `AIInformationZone.GetBestMovePointNear` (returnRandom's 2048-slot buffer bug kept) / `GetBestCoverPoint` (straight distance: `distancesToCover` never filled) over `zone::ZoneHost`; `AIInformationGrid` Init, cells, shared result buffers | `zone.rs`, `zone_grid.rs` |
| `HumanPathFinder.GetBestRoamPoint` over the same `ZoneHost` | `roam_point.rs` |
| `BasePathFinder` GetRandomPositionAround, GetPointOnCircle, GetBestRoamPosition(+FromAnchor), GetBestFleePosition/TestFleeDirection over `path_finder::PathHost` (navmesh sample + terrain/water predicates) | `path_finder.rs` |
| `NPCPlayer.TryUseThrownWeapon` (both overloads), `HasThrownItemCooldown` over `thrown::ThrowHost`; `AttemptReload` + `CanReload` overrides over `reload::ReloadHost`; Random by site: `draws::Draws` | `thrown.rs`, `reload.rs`, `draws.rs` |
| Prefab brain/navigator config from truth `npcs.json` | `prefab.rs` |
| `NPCDoorTriggerBox` OnTriggerEnter / TryOpenDoorFor (no vectors yet) | `crates/rsf-deploy` `doors::npc_trigger` |

## Next

Queue and live-animal leads: research/ai-handover.md § Live queue. Open: players in a sight
capture (LOS, watched/aimed paths); `MoveInternal` steering (`RotateTowardsFlat`).
