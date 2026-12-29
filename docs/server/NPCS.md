# NPCs

`crates/rsf-server/src/npc/`. Vanilla (build 26139947): NPCPlayer.cs, ScarecrowNPC.cs,
HumanNPC.cs, NPCPlayerCorpse.cs, BasePlayer.cs (OnAttacked, Hurt, ScaleDamage, OnDied, Save).

Player-type NPCs (`NPCPlayer`: scarecrows, scientists, tunnel dwellers, bandit guards, shopkeepers,
mission providers) are handled as animals are (docs/server/ANIMALS.md): no AI. They carry `Npc`
and `Combat`, never `Player` (no connection, tick, AntiHack or metabolism).

| Piece | Where |
|---|---|
| Saved NPCs (shopkeepers, mission providers; AI NPCs are never saved) restored from the `.sav`, networked as `BasePlayer.Save` for a non-owner (no main, metabolism, life stories); after a disk boot asleep until `DelayedSleepEnd`, 3 s | `entity::saved` → `npc::spawn::{network_player, load_asleep, restored}` |
| An NPC spawned while the server runs: its bot id, name, flags and model state go into the same record (`Restored`, `DiskOnly`) | `npc::player_data` |
| A replay's NPCs and their held entities, spawned at startup with vanilla's uids as their first snapshot showed them (`EquipLoadout` rolls) | `npc::spawn::init` (rsf.pins `npcs`) |
| `mortarCooldown = -GetNetworkTime` per send | `npc::save` |
| Damage: `BasePlayer.OnAttacked` → `ScarecrowNPC.Hurt` (soul release, `scarecrow_body_dmg_modifier`) → `BasePlayer.Hurt` / `ScaleDamage` (worn area protection from its snapshot's wear, else `baseProtection`; weapon `DamageProperties`; `pveBulletDamageMultiplier`), flinch signals, headshot effect | `npc::damage` (from `melee::on_attacked`) |
| Death: `BasePlayer.OnDied` → `NPCPlayer.CreateCorpse` (type's corpse prefab, `Reserved2`/`Reserved5`, clothes kept, `ApplyLoot` = its `LootSpawnSlots`, plus `bonusLootSlots` for a soul-released scarecrow), `SetLootableIn(2)`, `Strip`, the dead snapshot, `KillMessage` next frame (children die with it); `NPCPlayerCorpse.PreDropItems` keeps the clothes out of the drop | `npc::corpse`, `combat::corpse::drop_items` |
| Looting a corpse (player's or NPC's): `LootableCorpse.RPC_LootCorpse` (`IsVisible(3)`, an NPC's once lootable, its main only), MoveItem out, `PlayerStoppedLooting` (Open off, despawn clock restarted) | `combat::corpse_loot` (+ `loot::panel`) |
| The player collider (`EnablePlayerCollider`'s capsule): explosions and LOS find NPCs | `entity::colliders` |
| A projectile hit's bone check (`hitEntity as BasePlayer`): NPCs too | `guns::attack_check` |
| Grenades the AI threw (`ThrownWeapon.ServerThrow`): spawned at vanilla's pose, flown along vanilla's track; fuse draw, blast and damage ours (a scarecrow's explosion on a player × `scarecrow_beancan_vs_player_dmg_modifier` 0.1, `BasePlayer.Hurt`) | pinned: `npc::throws` (`npc_throws`) |
| Gunshots the AI fired (`BaseProjectile.ServerUse`): vanilla's aim, seed, damage scale and accepted hits (entity + point, from each hit's `IsVisible(eyes, point, 300)` probe: our trace met vehicles and mounted players vanilla's did not, hunt-15 s35/s40); `CalculateDamage` × scale, `OnAttacked` + `ServerProjectileHit` on non-players, the Flesh impact on players and NPCs (normal from our collider on that ray; players' damage stays `npc_hits`'), then the forced projectile effect (scale 2, `distanceOverride`). Hits delayed past 0.2 s of flight land at the shot | pinned: `npc::shots` (`npc_shots`) |
| Movement, look, flags, model state, held item, AI signals (`Signal.Attack` swings), strikes on players | pinned: `animal::puppet` (`npcs`), `combat::npc_hits` |

AI: live brains only behind `+rsf.npc.live` (§ Live brains; the decision layer is
`crates/rsf-npc`, docs/server/AI.md § Gen1 NPC brains). Not wired: NPC door triggers
(ported engine-free: `rsf_deploy::doors::npc_trigger`), worn-item condition loss (the
snapshots carry vanilla's wear: `snaps`), `HumanNPC` mounting.

## Live brains (`npc/brain/`, `+rsf.npc.live 1`)

Off by default: replays keep puppeting NPCs. Det runs turn it on (docs/net/replay/DET.md § Pin and run). With the flag, every NPC whose prefab truth
`npcs.json` covers (`+rsf.npcs <file>`, default the truth dir's; designs from
`+rsf.npc.designs <cfg/ai>`, default beside `+rsf.rustnative`'s install; navmesh `+rsf.navmesh`)
gets a `NpcBrain` at its first frame, spawn-group NPCs the frame they spawn (`attach_spawned`,
after the invokes) (`InitializeAI`: senses, home in memory slot 4, default state, then
`InvokeRandomized(TickMovement, MovementTickStartDelay, 0.1, 0.01)`); a replay's pins for it are
dropped. Brains run on lockstep's clock (`determinism::start::time`; their weapons'
cooldowns too: `attack::LockstepAttackClock`). Per frame, in ascending net id, every agent ticks
first, then each brain: think when `ShouldServerThink` on the Human queue's frames only
(`AI.spliceupdates`: odd frames from the det start; no 2 ms budget: under DetClock
`AIThinkManager.DoProcessing`'s realtime is frozen within a frame, so every queued brain thinks —
capture npcw2, `data/vector-probes/npc-think.toml`: `lastIndex` 0 after all 3202 calls), the
trigger repeat, a due throw; the movement tick (invoke under lockstep, else every
0.1 s), for any alive NPC, sets `_desiredSpeed = Speed · fraction`, stops on arrival and writes
`ServerPosition` on a NavMesh move, and `ServerRotation` from `SetAimDirection` (the facing
override, else the move's velocity; `ModifyAIAim` sway, `aim.rs`) — a stopped NPC re-aims too.
The eyes keep vanilla's quaternion (`aim::Eyes`, `StoredRotation` on the transform): HumanNPC
Lerps toward `LookRotation(aim, transform.up)`, so roll accumulates (s1 up to 20°). Vanilla's
census logs the brain's `BaseAIBrain.TickMovement` under its NPC's id (tools/tap InvokeLog since
2026-11-18; older captures log id 0 and `census::log_lines` matches `where`, prefab@position, which
misses the spawn-frame run), so its jitter pairs. `TriggerDown` is an
invoke under lockstep (vanilla's `curList` runs it after the brain's tick in a frame).
Agents: every Gen1 NPC prefab has `letUnityMoveAgentIfPossible` (no steering; Unity braking
inside `2 · agentTypeRadius`, Humanoid 0.25 fitted; acceleration = the navigator's, `BaseNavigator.Init`;
the tick moves the body (only with `HasPath`), then aims from it; rest at `stoppingDistance`); `isStopped` is a flag `SetPath` clears,
not a pause; the body goes to `nextPosition + baseOffset` once; the agent's `OnEnable` moves the
spawn onto its navmesh sample (`sync_spawn_pose`). AI sleep (`sleep.rs`): only a dungeon base's
merged `AIZ` sleeps (SetupAI's WakeAIZ `Init`; tunnel/oil-rig WakeAIZ never init), its brains
register at `InitializeAI` and skip Think until a non-NPC player is in the wake box.
`LoadAIDesign` resets every container's events first (each Timer draws: `AIDesign.Load`), then
enters the default state. `HumanNPC.Hurt` puts the attacker in
memory (`on_hurt`); `BaseCombatEntity.Hurt` keeps `lastAttacker`, `lastDealtDamage*`,
`LastAttackedDir` in `CombatState`.

| Trait | Where |
|---|---|
| `Host`, `FleeNav` (clock, `rand` sites, entity facts, senses queries, scarecrow attack) | `host.rs` |
| `Nav` (navigator, `AIPoint` claims, actions) | `nav.rs` |
| `ZoneHost`, `PathHost`, `Draws`: the world's zones (`GetForPoint`, 5 s zone cache), move/cover/roam/flee pickers, `AIMovePointPath`s | `zones.rs`, `points.rs`, `data.rs` |
| The world's zones: truth monumentzones.json × the map's prefab list, in list order; an underwater lab's are merged into one `AIZ` at the end (`GenerateDungeonBase.SetupAI`) | `world_zones.rs` |
| `ThrowHost` (`TryUseThrownWeapon`, `ServerThrow`, scarecrow beancan delay), `ReloadHost` | `throw.rs`, `arms.rs` |
| Event spawn overrides (pub): `set_virtual_info_zone` / `clear_virtual_info_zone` (`VirtualInfoZone`: points local to a parent entity, posed from its current `Transform` on each lookup; no paths), `set_spawn_override` (`MovementTickStartDelay`; `road_spawned` is inert, RustNative ignores agent type and area mask). Set before the brain attaches | `overrides.rs` |
| Dwelling points (`NPCDwelling.ServerInit` → `AddDynamicAIPoints`): truth npcs.json `dwellings` (prefab-space move/cover points) posed and joined to the zone `GetForPoint` picks, each kept if `ValidateAIPoint`'s CheckSphere (mask 65537, triggers hit, the dwelling's own colliders off) is clear; a saved dwelling's join as its record spawns, so `brain::load` places the zones before `init_restored`; removed on the dwelling's kill (slots kept, marked gone) | `dwelling.rs` |
| Fresh world (no save loaded, free clock): `SpawnHandler.InitialSpawn`'s groups half walks SpawnHandler's list after `tick::install`, re-reading its length each step (dwellings spawned on the way append their groups, as vanilla's `j < Count`); NPCSpawners wait for their navmesh (`LateSpawn`). Vanilla 1000/12345 probe (`out/npc48/fresh/probe.jsonl`): 85 `SpawnGroup` + 22 `NPCSpawner` + 9 `IndividualSpawner` SpawnInitial from `ServerMgr.Initialize`, the NPCSpawners' spawn 10 s later from `LateSpawn` | `spawn_group/tick.rs` `initial_spawn`, `determinism/start.rs` `install_free` |
| Dwelling groups: `SpawnGroup.Awake` registers non-temporary ones in SpawnHandler's walk; the dwelling's kill clears them, then `OnDestroy` swap-removes them (ListHashSet) — npcw1: 5 dwellings die at f128, walk cycle 104 as vanilla | `spawn_group/npc.rs`, `spawn_group/tick.rs` |
| `SenseHost` (grids by distance, cell then net id; `CanSeeTarget` per owner type) | `sense.rs` |
| `AgentHost` (rsf-ai `Agent` on rsf-nav), movement tick; body placement, a parented NPC's pose and eyes | `agent.rs`; `body.rs` |
| A cargo ship spawner's `VirtualInfoZone` and `AStarGraph` (EVENTS.md § Cargo ship), read through the NPC's spawn group; A* destinations (rsf-npc `nav_astar.rs`) and the A* movement tick: `MoveTowards` the path's next node at `Speed · fraction` over the tick's realtime delta | `spawner_nav.rs` |
| `Arms`; the held weapon's `ServerUse` is `held_port::server_use_with` (BaseProjectile's: `guns/server_use.rs`) | `arms.rs` |
| Event entities' calls (Bradley `InitScientist`, recall, `MountAPC` hand-back, `LoadAIDesignAtIndex`) | `events_api.rs` |

Gaps (TODO in code): ducking, gestures, Relaxed, healing, noise, hostility,
Chainsaw attack status/engine, networked `aiming`, `NpcFireManager.Move` (flame aim), a
virtual zone's point grid (static zones have theirs, `brain/world_zones.rs`), the shot's ColliderInfo `Shootable` check and > 0.2 s flight
delay. Navmesh: vanilla's det run builds its `DefaultNavmesh` at boot, then rebuilds tiles at
runtime (`RustNavigation.RebuildTilesInBounds`: loot crates and other DecayEntities spawning or
dying, ores, junk piles, vehicles). The load's ~500 requests land before the det start save; the
det window's spawns (spawn groups, junk piles) rebuild the tunnel tiles TD#5 walks at det frame 32.
Ours builds them itself (`npc/navbuild`, AI.md § Tile builds). The world check loads the capture's
`start.navmesh` (`rsf.navtiles.gate 32`: the load's requests are already in it) and checks each
tile ours lands byte for byte against the recorded `navtiles.jsonl` (`+rsf.navtiles`;
`RSF_NPC_NAVREPLAY=1` / `+rsf.navtiles.replay 1` lands the record instead, a fallback; file from
`navtiles <probe.jsonl> <det.jsonl> <out>` in rsf-nav on a `RSF_TAP_NAV=1` capture whose probes
clock `BackgroundTileBuilder.TickOnMainThread`; `out/vectors/npcw7` = npcw1 rerun, det hashes
equal on all 4801 frames, `RSF_NPC_NAV=<dir>` overrides). Door-gate poly flags
(`RustNavDoorGates`) are unported: builds run without them and the replay's door records are
not applied. Agent radius: truth npcs.json `agentSettings` (`NavMesh.GetSettingsByID`: Humanoid
0.25, -1372625422 0.5). First body divergence: compare det-invokes
`BaseAIBrain.TickMovement` pre-move poses with ours' `npc tick … body` trace lines, paired by frame
(NPCPlayer.TickMovement's in-frame order is not reliable).

World check (`task npc:world`, `tests/npc_world.rs`): data/scenarios/npc-combat.txt on ours vs
vanilla's det run `out/vectors/npcw1` (`rsf.dumpnpc` = tools/tap `ScenarioNpcs.cs`; capture:
`OUT=out/vectors/npcw1 FRAMES=4800 RSF_DET_RANDLOG=1 RSF_DET_INVOKES=0-4800
RSF_SCENARIO=$(realpath data/scenarios/npc-combat.txt) TAP_BIN=out/tap-bin/npc3 SERVER_DIR=<clone>
tools/locked.sh vanilla sh tools/determinism-run.sh`). Tallies per field are printed; it asserts
only the dump count. The harness runs the start invokes and the spawn-group tick, so the save's
spawn-group NPCs (tunnel/underwater dwellers, scarecrows) pair up too. Scenario `Hurt`,
`_health` and `EndSleeping` on NPCs/players: `npc/scenario.rs`.

### Player world check

`task player:world` (`tests/player_world.rs`): data/scenarios/player-world.txt on ours vs vanilla's
det run `out/vectors/playerw1` (capture command in the scenario's header). Connectionless
scenario players, driven by frame-locked scenario steps (`rsf.call`, `rsf.give`, `rsf.input`), so a
player-side clock can be judged under lockstep. Regress replays and the vector bench can't show
this: their `Time.time` is SimTime. Compares every `rsf.call` reply and each `rsf.dumpplayer` line
(tools/tap `ScenarioPlayers.cs`, ours `scenario/player.rs`). The clock fields are raw: a field on
the wrong domain prints its gap, either the boot frames (SimTime vs `Time.time`) or ~3600 s
(`realtimeSinceStartup`/`unscaledTime` = DetClock's). To add a site, put its call/field on both
sides and re-capture.

### Mine dungeon and group spawns

The portal mine dungeon (`minedungeon.prefab`, a `ProceduralDynamicDungeon`) instantiates its
cells at `PostServerLoad` → `DoGeneration`; they are its children, so their colliders are its own
(`spawn_group/dungeon_cells.rs`, `DungeonCells`: physics and the independent navmesh's sources).
Cell positions come from truth spawngroups.json (`spawnedCells`); each cell's prefab is
GenerateGrid's flag match. Names are the open sides (`collapse_x` = the closed side, `exit_x` =
entrance), checked against a vanilla scene dump. Cell prefabs need `assets/prefabs/missions/`
in the bake's `--entity-prefixes`. A brain NPC a group spawns takes the spawn point's 2 m navmesh
sample (`DoesRequireNavmeshToSpawn`), and its agent's `OnEnable` sync runs at `CreateEntity`
(`agent::on_enable`) on the navmesh of that moment (the start list spawns before the boot
rebuilds land), so `attach` skips it. Without a navmesh under it (a ghost ship's before its
build), attach still syncs.

### Fresh boot

Comparing a fresh 1000/12345 boot (cached `.map`) with vanilla's det-mode boot: vanilla's boot
draws come from `Random.InitState(1)` at StartServer, which ours can't reproduce, so the draws that
pick ids and state are pinned. Vanilla records the extra sites with
`RSF_TAP_RAND_SITES=NPCPlayer.EquipLoadout,BasePlayer.StartHealth,DensitySpawnPopulation.SubFill`
(docs/net/TAP-CLOCKS.md). `replay bootpins <vanilla dir> <pins.json> [sites]` turns its rand.jsonl into a
draws-only pins file (outermost calls, untagged). Ours runs with `+rsf.pins <pins.json>`; a
recording with SubFill calls makes the initial fill draw through `populate::rng` (every
draw inside a SubFill call, the call ended at each `enter`) instead of the seeded spawner stream.
Also pin `LootContainer.SpawnLoot,LootContainer.PopulateLoot,LootSpawn.SpawnIntoContainer`.
Compare with `replay spawndiff` and the map-entity flags/health join (mapspawn.json against ours'
`+rsf.watch` frame 1; health there comes from truth's non-det boot, so random health values differ).
Map shopkeepers' `EquipLoadout` pick and `StartHealth` (the network form's `baseCombat.health`)
take vanilla's draws this way. A cursor draw (`range_after_recorded`) advances the cursor only
inside an open SubFill call (window replays' next loot call starts at the old cursor).
Population weights (`PrefabParameters.Count`, era `PrefabWeight.Scale`) come from truth
spawns.json `prefabWeights` (all 1 without it). The static mic stand's speaker order is PhysX's
pruner order, measured into `data/fresh/mic-chains.toml`. ElevatorStatic shafts of a fresh world
carry `StaticFloors`/`StaticOwner` (`deployable/elevator/statics.rs`). The minedungeon grid from
`baseseed` is `spawn_group::dungeon_grid::generate` (checked against a truth layout); wiring it
into the fresh boot is open.

## Pins (`rsf.pins` → `npcs`)

`tools/replay/src/npcs.rs`: every unsaved entity of vanilla's stream with a `basePlayer` whose
prefab is under `assets/prefabs/npc/` or `assets/rust.ai/agents/npcplayer/` (not a corpse), and its
children (held entities), with:

- `snapshot`: its last snapshot before the window opens, else its first (hex `ProtoBuf.Entity`);
- `start` / `track` / `leaves` / `rpcs` as the animals' (`animal::pins`); a destroy followed
  within 0.5 s by a snapshot is a group switch (the snapshot's group reproduces it), not a leave;
  nor is one after which another viewer still gets its poses or RPCs (that viewer left it: ours
  drops it by group subscription, it does not hide);
- `snaps`: later snapshots whose state (not pose) changed — `npc::apply_snapshot` takes vanilla's
  flags, model state and held item, keeping our health and life state.

Left out of `rpcs`: what the server sends itself (`Client_SetJustAttacked`, the flinch signals
5–9) and sends to nobody (`capdiff::session::Pkt::unheard`: an NPC's owner RPCs —
`SetHostileLength`, `UpdateMetabolism`, `HitNotify` — have no connection).

The NPC's children follow its group switches and hiding (`npc::follow`). Gotcha: `EntityPosition`
steps do not regroup to the grid cell (tried: 5× vanilla's NPC and bear destroys); vanilla's group
moves come as snapshot steps.

`npc_throws` (`tools/replay/src/npc_throws.rs`): a `grenade.*.deployed` whose first snapshot lies
within 3 m of a pinned NPC with no client `DoThrow`/`DoDrop` in the second before: uid, prefab,
thrower, pose, group, its later poses, and its `Kill(Gib)` time (`boom`), which sets the fuse.

## Replay status (2026-10-30, botfarm batch-3)

On master fece213 the NPCs cut batch-3 from 6706 to 6657 differing actions (of 14152): missing
`signalfromserverex(other)` 3207 → 2600 (the scarecrows' attack swings). The second pass (on
master e94de79: 5840 → 5825) pins the AI's beancans (s4: the scarecrow it kills drops its corpse,
the blast lands on time), stops treating one viewer's leave as the NPC hiding (extra NPC signals
and `SetJustAttacked` −17/−78), gives NPCs their player collider, rejects a projectile hit on an
NPC with no valid bone as vanilla does (s2 #42: `hitBone` 0 landed in ours), and loots corpses
(the three `RPC_ClientLootCorpse`). Left: a viewer whose AntiHack teleport was refused
keeps NPCs vanilla's lost (net/antihack); the knife's own destroy on some viewer leaves (4).
