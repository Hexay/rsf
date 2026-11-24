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

## Left (5)

- FSMComponent.get_Senses, SenseComponent.get_Observer, SenseComponent.get_Agent: lazy sibling-component
  handles; our hosts hold the component directly (rsf-server animal/brain/mod.rs `Parts.senses/agent`,
  which fix-gen2fsm is editing). Observer caches null too (`observerResolved`), unlike `??`.
- NPCPlayer.ServerInit: spread over rsf-server npc/spawn.rs (pinned snapshots), npc/brain/*; a wiring job.
- FSMComponent.get_workQueue (220 calls): base returns `defaultWorkQueue`; critter_fsm.rs `WorkQueue` has
  only `Critter`.
- Not exact, tagged with notes: IsPaused log text lacks the entity name; nextPosition / isOnNavMesh /
  remainingDistance have no `useUnityNavmesh` branch (boot flag; every server AgentEnv returns false).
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
