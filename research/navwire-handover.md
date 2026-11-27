# navwire handover

Branch fix-navwire (worktree /srv/agents/work/rf-navwire), from origin/master d351b521d.
Goal: census top unported by call weight (RustNavMeshAgent, NPCNetworking, BaseNavigator, BaseAIBrain,
NPCPlayer, SenseComponent, FSMComponent, ResettableFloat).

## Key finding

The census (`porttags unported`, progress.rs `called`) matches tags by exact name: a property tag
`T.Prop` never credits `T.get_Prop`/`T.set_Prop` (rsre's ledger/packet resolves `T.Prop` to both, so
packets show them "ported"). Most of the 85 target methods were already ported under property-name tags.
Fix: verify each against the decompile, retag as `get_X` / `set_X`.

Count script: `<scratchpad>/navwire/targets.py` (census json × `git grep port:` in the worktree).

## Push 1 (tags + one pure refactor)

- Retagged after checking vs decompile: RustNavMeshAgent (21 getters; agent/props.rs, mod.rs, path.rs),
  NPCNetworking LookDirection/DesiredSwimDepth get+set (networking.rs fields), BaseNavigator (rsf-npc
  navigator.rs, move_host.rs, nav_move.rs), BaseAIBrain (rsf-npc brain.rs, brain_life.rs), NPCPlayer
  (npc_player.rs, npc_rules.rs; + ScarecrowNPC corpse getters), SenseComponent (vision/sight.rs,
  sense/query.rs, vision/mod.rs, vision/body.rs, senses.rs), FSMComponent (fsm/mod.rs), ResettableFloat.
- Pure refactor: fsm/run.rs `Fsm::tick` calls `refresh_interval` / `last_tick_time` (were inlined;
  0.5f→f64 is exact).

Commit 935b4483c. ab-needed = ALL: any rsf-ai/rsf-npc hunk, comments included, forces ALL
(select.rs `classify`: a linked crate has no port coverage; only rsf-server hunks skip `//` lines).
A/B plan: A = out/bin/d351b521d…/replay (archived), B = target/sim/replay of this branch
(build log out/navwire/build-b.log), control A vs A first, then `tools/ab-bytes.sh A B ALL`.

## Pushes 2–4

- 02d9ed8c5: porttags select skips comment/doc-only .rs edits outside rsf-server (comments.rs, test
  `comment_only_changes_keep_the_code`).
- 9c2faa356, d5a3db8eb: get_/set_ retags in rsf-ai/npc/nav/farm/io (commit message lists them).
  State_PlayAnimationRM.HasAnimation left: also needs `inPlaceAnimation != null`.
- Push 4: rsf-server retags (SecondsSinceAttacked, grid cell sizes, ConnectionQueue counts, IsAdmin, IsBot,
  desyncTimeRaw, greatFraction, OcclusionEnabled, BasePlayer.ToPlayer); ServerInit tag spelling.
  desyncTimeClamped not retagged: ours clamps to const 0.8, vanilla to the `maxdesync` convar.
  BaseEntity.currentTemperature not retagged: trigger loop unchecked.

- Push 5: `entity/bot_colliders.rs::server_update_bots` (BotColliderWorkQueue.RunJob / ServerUpdateBots), pure
  extract. A/B vs out/bin/e42547c61: 228 entries, only coverage.json differs (the new fn), state 0 diffs.

- Push 6 (05645e671, 9e626e573): extracted + wired AutoTurret.PeacekeeperMode / OfflineTick, MLRS
  get_HasAimingModule / get_IsFiringRockets / CanBeUsed (wires rsf-vehicle air_misc_port `mlrs_can_be_used`),
  MotorRowboat.get_IsDying, PuzzleReset.get_canUseRadiationReset / GetResetSpacing (+ Cfg
  `scaleWithServerPopulation`, false on all 67 truth resets), ModularCarGarage.get_PlayerObstructingLift;
  field tags (garage occupant props, GrowableGene Type/PreviousType, AutoTurret nextShotTime,
  VehicleModuleEngine.IsUsable, DensitySpawnPopulation TargetDensity/GetSpawnPosOverride).
  A/B vs out/bin/3f79bf0d0 (control A/A 0 DIFF): 227 entries differ only in coverage.json + 65 det-spawns
  `site` lines (ai6-roam: animal/mod.rs:42→43, push 1–5's `swim_tick` mod line), state 0 diffs.
  ai9-bears MISSING on both sides: out/regress/ai9-bears re-pinned by the wolf line (95a5302ad, not yet on master).
- Census survey (`<scratchpad>/navwire/live.py` = unported types live in a wave's coverage.json, `real.py` =
  marks names with no snake_case fn / dotted mention): most remaining live rows are ported-but-untagged.
  Genuinely unported and live: BaseEntity.UpdateNetworkGroup's override (regroup.rs ports only the base
  branch: global broadcast, parent inherit, Limbo, RoomOcclusion branches are inlined/approximated),
  PlayerHelicopter VehicleFixedUpdate (body not simulated), BasePlayer.ServerUpdateParallel family.

- Push 7 (965d3cf54, 18718b8ef): BaseEntity.UpdateNetworkGroup's branches in entity/regroup.rs (global
  broadcast → GetGlobalNetworkGroup(behavior); unresolved parent ref → warn + retry in 2 s unless loading;
  inheriting child → parent's group; Limbo; RoomOcclusion stub; base grid), OnNetworkGroupChange children
  (inherit → switch, else their own UpdateNetworkGroup), GhostShip.ShouldChildrenInheritNetworkGroup false,
  EnableGlobalBroadcast through it, kill's `SetParent(null, true)` regroup unparented (`update_unparented_group`).
  A/B vs master f2fc921ee (control A/A 0 DIFF): 21 entries change. L1 (report.json totals): 2 better
  (cassette-stick, inv4-droplos-s21: cassette recorder GroupChange now as vanilla), 7 worse by differ +1/+2
  or state +2, 12 same. Every worse one is a restored entity whose saved group is 0 without GlobalBroadcast
  (ghost-ship hackable crates 14785/14881 in the shared s2 save, supply_drop in ckpt-hunt-r2, confetti
  cannon in deaths4/hang-spread): its unparented regroup leaves 0 for a grid cell, while vanilla already
  regrouped it at load (SaveRestore.Load runs UpdateNetworkGroup per record). Tried: porting that load pass
  (lifecycle.rs TODO) — 228/228 entries worse (Entities −11.., deep-sea/global restored entities hidden):
  our grid/global grouping of restored deep-sea entities isn't vanilla's yet. Reverted (857d72e13 → 5d5f189c7).
  Coordinator held 6731941cd for the 7 worse. Follow-up (0ce6fad82, 28ba6a8ce): kill keeps master's
  grid-only regroup (`regroup::kill_regroup`, TODO(exact)); restored records get their prefab's GlobalBroadcast
  (`regroup::prefab_global_broadcast`; `saved::load` runs before `Prefabs` is a resource, so the Networkable
  hook missed — debug: hook `res=false` on ckpt-hunt-r2 supply_drop 47500). A/B vs master 76eaf9d3d (control
  0 DIFF): 8 entries change; 2 better (cassette-stick, inv4-droplos-s21 state −1), 0 worse, 6 L1 same:
  mount-dpvshallow (cassette parented to a player now joins the player's group: +3 GroupChange, vanilla 0),
  gather8-gaps-s11 (cassette 36105's parented GroupChange moves from 42.35 s to the kill, same count, vanilla
  has neither), clocks3-loot-w8 / combat3-groundwatch-s40 / sja2-firespread-s35 / sja3-npcshots-s25 reorder only.
  Next item (coordinator): load pass + its deep-sea/global grouping + kill's unparented regroup, driven by a
  vanilla UpdateNetworkGroup vector (branch + resulting group per entity).
  Scripts: `<scratchpad>/navwire/l1.py` (A/B L1 from report.json), `idmsgs.py`, `perid.py`, `snapids.py`, `vecgrp.py`
  (group/layer/pos per vector from its saves).
- Load-pass push 1 (unification + vectors): `spawn::create_prefab_with`'s first group goes through
  `regroup::update_world_entity_group` (unspawned: no GroupChange). Vectors data/vectors/server/netgroup-load
  (scenario data/scenarios/netgroup-load.txt): 20 pass, 4 known (save gaps, not the grouping; see its known.txt).
  Gotcha: capture on the bench map 1000/12345; a 2000/2026 capture failed 4 cave/tunnel layer picks on terrain.
  A/B vs master 354d9cea0 (control A/A 0 DIFF): 70 of 230 DIFF, all coverage.json only (pure).
- Load-pass push 2: SaveRestore.Load's per-record UpdateNetworkGroup in lifecycle.rs (skipped when
  `SpawnPins.live_save`: vanilla never ran it on a live snapshot), kill's `SetParent(null, true)` regroup
  unparented (`regroup::update_group`), Layer.PositionToGrid in double, and BaseFirework's EnableGlobalBroadcast
  through `regroup::enable_global_broadcast` (its own copy never cleared the flag, so the kill regroup sent a
  mortar to the global group: sja2-firespread-s35 34277 +3 GroupChange, vanilla none). A/B vs 354d9cea0: 23 non-coverage
  DIFF, L1 23 same, 0 worse. Attribution: a local f32-PositionToGrid build leaves only sja2 (det-spawns call-site
  line), so the rest is f64. Spot traces: ai5-roam boar 26282 x=-96.00018 (f32 cell 253, f64 252: crossing one
  tick later), ai6-roam 26097 x=-64.00009 (same); rtclocks2-contacts 31994 +3 GroupChange at kill, as vanilla.

## Left

- Open, owner to be assigned: teleport timing. Our teleports land at different times than vanilla's in
  corpse2-ownerpair-s28. Player 37437 lands on x=-608.00006 (f32 cell 237, f64 236), and vanilla never regroups
  there, so with f64 cells push 2 moves 91 Entities and 78 group leaves (L1 same).
- Open, routed to the layer-matrix line: a thrown cassette recorder sticks to its thrower. In mount-dpvshallow,
  33105 is cassetterecorder.deployed: vanilla's window.end.sav has it unparented at (-69.3, 3.05, 387.7), while ours
  parents it to player 32478. Its first body contact is its own eye spawn point. weapons/flight.rs `cast()` skips
  the creator only via `Explosive.creator`, and weapons/thrown.rs `create()` inserts Explosive only for TimedExplosive;
  BODY_MASK (flight.rs:30) is inferred. Vanilla has no creator ignore (ThrownWeapon.DoThrowImpl only sets
  creatorEntity), so the fix is the layer matrix (Physics.GetIgnoreLayerCollision truth), not a guard.
- Open, owner to be assigned: player dead-at-disconnect divergence (`BasePlayer.OnDisconnected` → dead:
  `Invoke(KillMessage, 0)`; the rejoin then spawns a fresh BasePlayer with a new net id). tapclock-loottags-s22:
  vanilla's 33500 dies (`DamageType.Suicide`, ~74.84 s, mounted on the singleplayer pooltable; source not
  isolated) before its 75.09 s disconnect and rejoins as 36019; ours never dies there and keeps 33500.
  combat-kill-s3: ours kills dead 22726 at disconnect (schedule/invokes.rs:33) and rejoins as 32311; vanilla's 22726
  lives on (dies again at 21.0 s); gather8-auto-s6 likewise (ours kills 24035 at persist/sleeper.rs:178, rejoins as
  34104). idmap then pairs one side's sends with the other's new id
  (data/replay-sendcount-known.toml onmodelstate rows).
- Next in this line: one store for
  isCallingUpdateNetworkGroup: `PendingGroupUpdate` (players, network.rs) vs the position_net invoke (others),
  and the two `BaseEntity.TransformChanged` tags (position_net.rs, item_physics/net_position.rs). Tell emit
  agent a1a471feaa49cf832 the fn to bind.

- SwimmingNPC.ServerSwim ported (animal/swim_tick.rs; truth npc_fields `SwimFields`), run only for swimmers
  with a live `animal::brain::Brain`: none today. Sea creatures are predator classes and `prefab_of` gives
  predators no brain (TODO there), and replays puppet the seen ones. Census: ServerSwim 8.9M vs UpdateDirection
  7.9k, so vanilla's unwatched swimmers sit deactivated; running ours without the FSM would move them forever.
- Sea-state wiring scope (read 2026-11-25): rsf-ai has Drift (fsm/states/generic.rs), RoamWater and Deactivate
  (animal/swimming_fsm.rs); SeaTurtleFSM.State_Flee is NOT ported (desiredDistance, diveBias, fleeRetreatSteps...).
  Wiring = Body::{Drift, RoamWater, SwimDeactivate} in predator/bodies.rs `body()` (record keys from the FSM asset),
  dispatch arms, `BodyEnv: SwimFsmEnv + DriftEnv`, and the server `Predator` impls. Host is a world-free snapshot
  (animal/brain/host.rs): needs a `Swim` snapshot + write-back, flags via `Host::flags`, overall depth and
  WaterClamp from `layers`, and `TerrainTexturing.GetCoarseVectorToShore` (no server port found: grep
  coarse_vector_to_shore).
- Next: the sea FSM states (Drift, RoamWater, Deactivate, TurtleFlee) in rsf-ai predator/dispatch.rs `unported()`
  (fix-gen2fsm's file; coordinator cleared the hunk). Bodies need SwimFsmEnv/DriftEnv on the predator host
  (rsf-ai animal/swimming_fsm.rs, fsm/states/generic.rs `Drift`). Inert until predator brains go live.

- NPCPlayer.ServerInit (spawn_group/npc.rs `server_init`): `randomOffset` is drawn and dropped. Only the
  legacy MovementUpdate (DesiredMoveSpeed) reads it, and `NPCPlayer.TickMovement` isn't dispatched
  (invokes.rs falls through). LegacyNavigation is true only on vendors/shopkeepers/Zombie/NPCPlayerTest
  (out/truth entities.json). Storing it changes no bytes until that path is ported; no separate behaviour
  push made. MovementTickStartDelay = 1.0 on all 58 prefabs (checked). spawnPos/finalDestination/NavAgent
  unaudited.
- Not exact, tagged with notes: IsPaused log text lacks the entity name; nextPosition / isOnNavMesh /
  remainingDistance have no `useUnityNavmesh` branch (boot flag; every server AgentEnv returns false).
- Server `animal/brain/sight.rs::me()` never fills `Me.in_combat` (Reserved3) or `override_direction`
  (`agent.override_dir`, set only by the vector harness). Inert today: no Gen2 animal sets Reserved3 on
  itself (DragCorpse/BringFoodBackToWater set it on the food), sci2 doesn't run the sense tick. Wire
  when either changes; sense()/perceive() are fix-gen2fsm hunks.
- Unwired: `Agent::is_navmesh_built` (animal nav_ready.rs approximates `agent && nav`).
- SenseComponent.Tick (vision/mod.rs:151,188) inlines LastTickTime/RefreshInterval: refactor after
  fix-gen2fsm merges (its hunks are at 143/182).

## Files read (path:range → fact)

- decomp Rust.Ai.Gen2/RustNavMeshAgent.cs:421-1080 → all property bodies; :1424 TryBindNavmesh; :2579 OnChange
- decomp Rust.Ai.Gen2.Nav/RustNavigation.cs:130 EnsureNewNavmesh logs + returns !useUnityNavmesh
- decomp NPCNetworking.cs (66 lines) → auto-props; Tick send condition
- decomp BaseNavigator.cs:174-222 auto-props, IsOnNavMeshLink/HasPath; :245 Init derefs Agent
- decomp BaseAIBrain.cs:781-805 auto-props
- decomp NPCPlayer.cs:56-150 IsNpc/IsDormant/PositionTickRate/corpse getters/ServerInit
- decomp Rust.Ai.Gen2/SenseComponent.cs:400-516 properties; FSMComponent.cs:95-140, 260-270
- decomp ResettableFloat.cs (whole)
- ConVar/AI.cs:274 useUnityNavmesh = false
