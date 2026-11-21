# NPC AI port handover, finished checkpoints fix-npc1 … fix-npc67 (live queue: research/npc-handover.md)

Task: port the Gen1 player-NPC decision layer (HumanNPC / ScarecrowNPC `BaseAIBrain`) exactly and
run it live. State, oracle, vector counts and harness gotchas: docs/server/AI.md § Gen1 NPC brains;
the server host: docs/server/NPCS.md § Live brains. Recon: research/ai/human-brain-map.md,
research/ai/human-nav-weapons.md (file:line refs into out/decomp).

## Done

- fix-npc1/2: designs, events, memory, Think/SwitchToState, ScientistBrain + ScarecrowBrain
  states, senses, ServerThink oracle, NpcDump.
- fix-npc3 (merged to master at 2115fd05): senses vectors, navigator NavMesh branch, fire
  timeline, prefab config from truth npcs.json, NPC door trigger.
- fix-npc3 after that merge:
  - `crates/rsf-server/src/npc/brain/`: live brains behind `+rsf.npc.live 1` (puppets stay
    default), npcs.json + designs + zones loader, every engine trait over the ECS, live
    `BaseProjectile.ServerUse`, `rsf.dumpnpc`.
  - World check `task npc:world` (tests/npc_world.rs) vs vanilla det run `out/vectors/npcw1`
    (tap `ScenarioNpcs.cs`, tap bin out/tap-bin/npc3). See § World check numbers.
  - Ports, vector-checked on capture npc8 (6289 pass / 0 fail / 90 skip; checked-in 893 pass):
    `zone.rs` GetBestMovePointNear / GetBestCoverPoint (+ `zone_grid.rs`, untested: no zone in
    npc8 has an AIInformationGrid), `roam_point.rs` GetBestRoamPoint, `path_finder.rs`
    GetRandomPositionAround / GetBestRoamPosition(FromAnchor) / GetBestFleePosition,
    `thrown.rs` TryUseThrownWeapon, `reload.rs` AttemptReload. Engine traits: `draws::Draws`,
    `zone::ZoneHost`, `path_finder::PathHost`, `thrown::ThrowHost`, `reload::ReloadHost`.
  - Not ported: SetDestination's base-nav / A* branches — no vector reaches them (all 313
    SetDestination vectors have CanUseNavMesh; needs pets or cargo scientists in a scenario).
- fix-npc4: the ports above wired into `Live` (`zones.rs`, `points.rs`, `throw.rs`, `arms.rs`);
  Human think queue on spliced frames; spawn-group NPCs' brains attach the frame they spawn;
  HumanNPC.Hurt → memory; lastAttacker / lastDealtDamage* / LastAttackedDir; scenario `Hurt`,
  `_health`, `EndSleeping`; the world check runs the start invokes + spawn-group tick.
  Events API (Bradley/NPCSpawner): `npc/brain/overrides.rs` — virtual info zone posed from a
  parent entity, spawn override for MovementTickStartDelay (events glue: `events_api.rs`, theirs).

## World check numbers (npcw1, 11 dumps, 387 vanilla NPC-dumps)

Before fix-npc4: 66 paired (state 44, pos<1m 18, health 61, target 34). Now 383 paired (the
4 vanilla-only rows are a ScarecrowNPC spawned late, dump 7+): state 290, container 290,
position < 1 m 171, health 383, has-target 309. fix-npc5 (senses LOS = the owner's
`CanSeeTarget`; dump target 0 for destroyed entities, as the tap's Unity-null): state 285,
pos 173, target 331 — tunnel dwellers closer, scarecrows' dump 3 worse.
fix-npc6: state 308, container 308, pos 172, health 383, target 361 (§ fix-npc6).
Junkpile FollowPath: npcs.json `paths` is empty for every zone, so it stays Error on both sides
(vanilla state 20) — not a divergence.

## fix-npc6

- s1-vs-pl idle gap: not the think budget. Under DetClock realtime is frozen within a frame, so
  `DoProcessing`'s budget never trips (capture `out/vectors/npcw2`, probes
  `data/vector-probes/npc-think.toml`: `lastIndex` 0 after all 3202 calls). Cause: the
  `AIDesign.Load` per-container event reset (Timer draws) before the default state was missing;
  ported (`Brain::load_design`). s1 senses pl f113, Combat f123, as vanilla.
- Dead targets clear by f600 as vanilla once pl dies on time (~f285): ServerUse hit loop is now
  vanilla's (pass-through, non-Horror NPC skip, IsVisible, ShouldBlockProjectiles).
- Movement tick re-aims every alive NPC (`aim.rs`: facing override, ModifyAIAim Perlin sway,
  TargetAimPositionOffset). AttackRangeMultiplier (scarecrow 1.5) in IsTargetInRange: neutral.
- Tried, worse, not committed: think order as `AIThinkManager._processQueue` (ServerInit order
  approximated by uid sort, swap-remove: 304/350) and census site keys renamed to the tap's
  nested-class names (`ChaseState.StateEnter` …: 301/359). Probe `AIThinkManager.Add` order
  before retrying either.
- Ducking (`SetDucked`) is network-only for NPCs: eyes use the `ducking` float, not the flag.
- Open: ScarecrowNPC#3 Chase vs vanilla Attack at dump 1; TunnelDwellers Roam/Combat vs Idle;
  TickMovement f64 phase; NPCS.md gaps (gestures, safe zones, healing, live scarecrow melee
  strike, aiming flag, ColliderInfo Shootable / > 0.2 s flight delay).

## fix-npc7 (not gated; ungated push at handover)

npcw1: state 308, container 308, pos 171, health 383, target 365 (fix-npc6: 308/172/383/361).
- ScarecrowNPC is not load balanced: `NPCPlayer.ServerInit` adds `InvokeRepeating(ServerThink_Internal,
  0, 0.1)` besides the Human queue, so scarecrows think on even frames too (`brain/think.rs`).
  Fixes dump 1's Chase vs Attack.
- Unarmed `EngagementRange` = SenseRange. Live scarecrow melee (`brain/strike.rs`):
  `ScarecrowNPC.CanAttack` / `Attack` → `BaseMelee.ServerUse` → `ServerUse_Strike` invoke. p8's
  `_health 1e6` clamps to max on the first hit, so vanilla's chainsaw kills it ~f300 and `sa`
  forgets it (dump 3 now matches). TODO: Chainsaw `SetAttackStatus` / engine, safe zones.
- Think-queue order probed (capture npcw2 TryThink sequence): ascending net id every frame, no
  removals in the run. So uid order is right; the earlier 304/350 drop came from elsewhere.
- Tried, not committed: brain clock = `determinism::start::time` instead of `SimTime.seconds()`
  (ours runs 1 ms ahead, so 8-frame gaps pass `> lastThinkTime + 0.25`). Scarecrow think frames
  then equal vanilla's exactly (32, 41, 51, 61, 71, 80, 89…), but the tally fell to 304 / health
  375 / target 366 — likely `AttackCooldown` still on SimTime. Next: move every brain-side clock
  (cooldowns, `has_attack_cooldown`) to the lockstep clock together, then rescore.
- Next: ScarecrowNPC#2 (`sd`) Roam timing (vanilla Roam f407, Chase f483 on p5); tunnel
  dweller #4 Idle/Roam; TickMovement first fire (vanilla f64: compare `det-invokes.txt`).

## fix-npc8

Merge of origin/master gated at a7e9d3c3 (regress 165/165). Merged base npcw1: state 309,
container 309, pos 171, health 383, target 365. Now: state 299, container 299, pos 180, health 383,
target 365 (fix-npc7's ungated clock try was 304/375/366).
- Brain clock = `determinism::start::time` (`Live::now`); combat stamps (`lastAttackedTime`,
  `lastDealtDamageTime`) are read on it (`host.rs` `on_brain_clock`); weapons of a live brain run their
  `nextAttackTime` on it (`attack::LockstepAttackClock` on the NPC, `attack_time`).
- `CalculateCooldownTime`: an NPC owner's `desyncTimeClamped` is 0 (ours used the ownerless 0.1).
  sa's chainsaw `ServerUse_Strike` frames now equal vanilla's (126, 135, 154, 164 … 424; p8 dies
  f424 vs f425).
- NPC `eyes.BodyForward` = its `ServerRotation` (`body_facing::rotation` without `Player`; was
  identity +z for every NPC: senses cone, roam point, throws, melee). `DoThrow` sets the full
  `SetAimDirection` (pitch too): sc's beancan no longer lands on itself.
- Brains run in ascending net id; agent ticks first (PreUpdate.AIUpdate), then think/fire/throw.
- Open (state −10 vs base): TunnelDweller#7 picks a roam point ~60 m off with the real forward
  (vanilla stays within 2 m; check its eyes rotation from SpawnInitial / the first SetAimDirection,
  roam-forward identity gives +3 state); UnderwaterDweller Idle/Roam flips per run; sc dump 3:
  vanilla's p0 dies f383 (KillMessage), ours later — scenario players' wounded phase vs
  scientist kill timing. Bradley crew: ours draws `ScientistNPC.EquipWeapon` where vanilla doesn't
  (coordinator, fix-events14; `task bradley:world` crew case).
- World check runs ~1 min when nothing rebuilds: run `cargo test … npc_world` directly, not via
  locked.sh (it queues behind merges for 30+ min).

## fix-npc9

Gated bdb68353 (regress 165/165). npcw1 after the master merge: state 300, container 300, pos 186,
health 383, target 367 (fix-npc8: 299/299/180/383/365; pre-merge this branch scored 306/306/177/383/371,
so the merged master moved −6 state). Bisected to ea243393 (fix-events14: the event world harness
boots on the m2 map; restored trees get decor scales; static-box sweeps). Decor scales alone: −2
(302 without them). The other −4 arrives with booting on the m2 map: ours' net ids shift +27
(uid-order dependence), and ScientistNPC#1 picks up a target at dump 2. A more faithful world, not a
bug to revert.
- Dwelling AI points (`npc/brain/dwelling.rs`, NPCS.md § Live brains): TD#7's far roam point was
  zone 4 missing 25 dwelling move points (81 vs vanilla's 106), not its rotation. Now 106.
- TD#7 still stalls in Roam: its target is off ours' navmesh (NPCS.md § Live brains, Navmesh).
- Event world harness: end-of-frame invoke adds (spawns, WaitForEndOfFrame) apply at the next
  LateUpdate as vanilla; `apply_adds_now` after each step scheduled them a frame early. Fixes the
  Bradley crew `EquipWeapon` draw (crew now 39/733; next unmatched: f250
  `ChaseState.StateThink`); other event/vehicle world checks unchanged.
- UnderwaterDweller flip: not reproduced (two runs identical). Ours draws GetBestRoamPoint far more
  than vanilla (UD timer/roam cadence); vanilla's TickMovement invokes log id 0, so jitter keys don't pair.
- p0/pl kill timing: `NPCPlayer`'s ServerUse keeps `useBulletThickness` (default true), so its
  TraceAll is a sphere sweep of `projectile.thickness`; ours cast a ray. The crawling pl stands in a
  World-layer mesh (layer 16, 0.3 m in front), so the ray's hit point failed `IsVisible`. Now pl
  wounds at ours f170 (vanilla 168+2) and p0 dies at f385 (383+2); pl still dies early (ours 250 vs
  285). npcw1 300 → 304 state.
- Draw sites: the census names a draw by `DeclaringType.Name` (tools/tap RandTap), so nested states
  are `ChaseState.StateThink`, never `ScientistBrain+ChaseState…`. Ours' `+` sites never matched and
  kept the stream as it was. Renamed in rsf-npc (Chase/Combat/Cover/BaseFlee). Crew 39 → 68/733
  identical with no unmatched draws; npcw1 state 304, target 367 → 359 (knock-on). Same mismatch,
  not ours to fix: rsf-farm `GrowableEntity+GrowableEntityUpdateQueue.RunJob` and rsf-deploy
  `BaseOven+BaseOvenWorkQueue.RunJob` (tell their owners).
- Latest npcw1: state 304, container 304, pos 177, health 383, target 359.

## fix-npc10

npcw1 unchanged at 304/304/177/383/359 (the master merge moved nothing). Tools: `RUST_LOG=…,rsf_server::npc=debug`
traces every brain state switch (`npc state f<frame> <id> <Type>: s cC -> s cC target`) and every live
shot hit (`npc hit f<frame> <shooter> -> <id> <point> dmg`). Census records (`det-rand.jsonl`) are per
*call* (s0→s1 spans every draw, nested ones included); ours' randlog is per draw — count xorshift
steps before comparing counts.
- Ported `ScarecrowNPC.RoamAroundHomePoint` (truth entities.json; true only on Scarecrow_Dungeon):
  dungeon scarecrows roam `GetBestRoamPositionFromAnchor`, as vanilla's census (f407). Score-neutral.
- Target 367 → 359 after the site rename: all 8 rows are ScarecrowNPC#2 (`sd`), dumps 3–10, target
  p5 vs ours 0 (plus TD#8 pos). Not a draw bug: the rename only moves which census state later
  unmatched draws start from. Root: sd never senses p5. sd faces p5 (dot 0.7, 11 m, range 30), but
  its centre-to-centre `IsVisible` is blocked by `rock_formation_small_c` (World layer, static 5679,
  map placement #285) the whole roam; p5 (terrain y 36.99) sits under `rock_formation_medium_d`
  (#605). Vanilla's sd chases at f483 and ends at (37.53, 37.87, −52.79), on that rock's top. So
  either vanilla's rock colliders differ from ours (scale/LOD/convex) or its sd walks a different
  path. Next: `rsf-physics probe --from 33.40,39.40,−58.27 --dir 4.60,−1.51,6.27 --len 8 --mask
  1218519041` against a vanilla physics oracle (docs/physics/PHYSICS.md) for those two placements.
- pl's early death: after the wound (ours f170 = vanilla), ours lands s2's 4.22 at f183 and s3's 7.59
  at f250 (crawl health 7). Vanilla's census has no impact-effect draws (an `EffectDictionary.LookupEffect`
  pair per player hit) at census 181 and 248: both missed in vanilla; its hits are 247 and the kill at 283.
  Crawl collider (sphere r 0.5 at 0.5), aim (feet + 0.1), damage and `IsVisible` match the decompile.
  Next: probe `BaseProjectile.ServerUse`'s TraceAll hits on a crawling player (vector probe).
- Dwellers (goals 3/4): vanilla's TDs and UDs are Idle at every dump (TDs Roam never shows) and its
  `GetBestRoamPoint` calls draw 3–9; ours' UDs call it every ~30 frames with 23–25 draws (all 72
  underwater-lab zone points in clamp range) and sit in Roam ~10 frames before Error → Idle.
  Decompile (subagent read): no separate tunnel navmesh in default mode — tunnels are DefaultNavmesh
  tiles kept by `RustNavigation.AddTunnelRegion` (DungeonNavmesh.RegisterTunnelRegions) against the
  `RustNav.maxShoreDistance` cull at `RustNavmesh.Load` (`FailTile`, unported in rsf-nav); underwater labs
  get one `IndependantNavmesh` each (GenerateDungeonBase.SetupNavmesh, forceHiRes, never saved),
  looked up by `IndependantNavmesh.FindNavmeshAtPosition` (RustNavMeshHelpers). Plan: tap saves each
  `IndependantNavmesh.Navmesh` + its bounds at `RSF_TAP_NAVSAVE`; ours loads them beside the default and
  picks by position. Check first whether vanilla UDs ever enter Roam (probe `ScientistBrain+RoamState.StateEnter`).

## fix-npc11

npcw1 304/304/177/383/359 → 330/330/223/383/374 (state/container/pos/health/target).
- 1fed4df9 agents as `letUnityMoveAgentIfPossible`, isStopped flag, base offset once, spawn pose
  sync (NPCS.md § Live brains). sd's LOS: vanilla physics oracle agreed bit-exact on 200 probes
  (blocker = `rock_formation_small_a`; `rsf-physics probe`'s placement labels ignore destroys, so
  fix-npc10's names were wrong) — the cause was movement. sd now senses p5 at f476 (vanilla 474);
  pl's post-wound hits land f249/f285 (vanilla 247/283 — ours' frame = census frame + 2).
- 5c139279 AI sleep (`npc/brain/sleep.rs`): UDs sleep (vanilla never enters their Roam, npcw4),
  TDs stay awake. TODO: TickWakeAIZ's jitter draws, 3 s active rate, coarse-grid cancel.
- Remaining rows (npcw1): 113 ScientistNPC = deep-sea `scientistnpc_rhib` crews on AI-driven
  rhibs (BoatAI RunThink/state unported, `spawn_group/boat_tick.rs`) — vehicle work, not brains.
  ScientistNPC#1 (s1): vanilla TakeCover from f395 via AmmoBelow(0.2); ours fires TargetLost at
  f385 because p0 died: ours' s1 lands a hit at f337 vanilla misses → p0 wounded 4 census frames
  early (f349 vs 353) → GoToCrawling misses the census (crawl health 10 vs 8) → killed at f381.
  The miss: ours' s1 eyes ~7 cm off and aim forward up to 0.025 off vanilla's per shot (npcw5
  probe: `ServerUse` eyes, `GetModifiedAimConeDirection` input) — next: probe
  `HumanNPC.SetAimDirection` / `ModifyAIAim` / eyes rotation per movement tick.
  Also vanilla's cone is 0.0004–0.0007° under ours (e.g. 10.49945 vs 10.5) on every weapon:
  likely `RecoilProperties.overrideAimconeWithCurve` (`aimconeCurve.Evaluate(0)·scale`, the server
  never counts `numShotsFired`); truth has only the recoil asset's name — dump it in the extractor.
  TDs: combat with tunnel players (targets differ from dump 2).
- Captures: out/vectors/npcw4 (sight probes), npcw5 (+ `BaseAIBrain.EventTriggeredStateChange`:
  every design switch with its source event; clk frame − 56058 = census frame).

## fix-npc12

Merged base npcw1: 339/339/225/383/380 (master moved 330→339). Now 343/343/221/383/370.
- 5dd5b4c1 aim: eyes as vanilla's quaternion with roll (`SetAimDirection` Lerp over `transform.up`;
  scarecrows `NPCPlayer.SetAimDirection`); s1's first shot pose is bit-equal. Census: brain
  TickMovement jitter keyed by owner (`census::log_lines`), s1–s3/sc tick frames now equal npcw1's.
  `TriggerDown` as an invoke (shots after the tick, as `curList`). s1 now TakeCover at dumps 3–10
  (+7 state). Lost: pl dies late (vanilla 283): s2's hit at census 139 misses (vanilla's census has
  3 hits there, ours 1) → pl wounds at 177 not 168 → sc/s2/s3 targets at dumps 2–3 (−10 target).
  s2's body lags vanilla by ~1 movement tick early on (5–8 cm): agent start, next lead.
- f66e43c4 `GetAimCone` + recoil `aimconeCurve(0)·scale` (`truth/recoil.rs`): s1's cone 10.499451 =
  vanilla. Score-neutral on npcw1. Needs the staged entities.json (below); until then the term is 0.
- Tools: `RUST_LOG=…,rsf_server::npc=trace` adds `npc tick` / `npc aim` lines; `npc shot` (debug)
  has eyes, fwd, cone, pose. `RSF_WORLD_TRUTH=<dir>` runs the world check on a staged truth.
- Not done: goal TD combat targets (TD rows mixed ±, ids untagged so their jitter can mis-pair);
  WakeAIZ jitter/3 s rate: vanilla ticks it only 5 times in npcw1 (coarse-grid cancel + `Dirty`
  re-arm via `SubscribePlayerChanges`); low value until a player enters a lab.

## fix-npc13

npcw1 base (fix-npc12 + master): 343/343/221/383/370. Now 335/335/211/383/358 (state/container/pos/
health/target). Every port below is checked against vanilla (npcw1 det-invokes poses, npcw5 probes);
the tallies fell anyway because downstream timing chains moved (scarecrow sc loses p2 at dumps 8–10;
TD rows reshuffled).
- Movement (s2 bit-equal through c153, s3 through all 9 poses): `BaseNavigator.Init` writes the
  navigator's `Acceleration` (8; scarecrows 12) and `TurnSpeed` to the agent (`agent::new_agent`;
  `set_acceleration` writes deceleration too under letUnityMove, `ResetPath` keeps both then);
  `UpdateSpeed` on every tick, not only on NavMesh moves; the facing override aims from the moved
  body (vanilla moves, then `ApplyFacingDirectionOverride`); no `HasPath` → the body stays; Humanoid
  (`_agentTypeID` 0) agent radius 0.25 (slowdown radius 0.5), fitted to s2's braking (TODO: dump
  `NavMesh.GetSettingsByID` in the extractor; −1372625422 stays 0.5, a guess).
- Aim cone: `GetAimCone` applies the weapon mods' `sightAimCone` (`guns::attachments`); lights'
  `On` via `BaseProjectile.UpdateAttachmentsState` (SetLightsOn, OnHeldChanged). s2/s3 lit
  lasersights: cones 10.399561 / 4.799451 = vanilla.
- World check pairs untagged NPCs (dwellers, dungeon scarecrows) with vanilla's ids by type and
  creation order (`determinism::census_pairs`), so their jitter keys pair (TD#5 tick frames = vanilla).
- Census-139 still lost: vanilla fires three shots there (weapons 3802 = TD#5, 3669, 3587 = s2); ours
  lacks TD#5's, so s2 takes the second AimCone draw and misses. TD#5 (vanilla 3797, ours 3809) enters
  combat at c123 vanilla / c143 ours. Its roam path to the same destination (64.57, −43.50, 107.58)
  turns a corner and stops at (66.46, 107.93) on vanilla; ours walks straight on. Vanilla also snaps
  y −2.4 cm at c106. So the tunnel navmesh differs (IndependantNavmesh/tunnel tiles, § fix-npc10).
  Next divergences: s2 at c154 (vanilla stops after the c150 tick at r 0.32 from the path end; ours
  takes one more step), s1 at c150, td2 at c123, sd at c486.
- Tool: `scratchpad npc/firstdiv.py`-style compare (vanilla `NPCPlayer.TickMovement` poses vs ours'
  `npc agent` next at `npc tick` frames) finds an NPC's first pose divergence; worth a tools/ script.

## fix-npc14

npcw1 base (fix-npc13 + master): 335/335/211/383/358. Now 339/339/229/383/370.
- Tunnel navmesh: no separate tunnel navmesh. Vanilla's det run builds `DefaultNavmesh` at boot
  (cache file deleted per run), then ~500 boot `RebuildTilesInBounds` requests (save entities:
  DecayEntity kills, vehicles, ore, junkpiles) park behind the start save and land at det frame 32,
  among them tiles (52–53, 56–57) under TD#5. Their rebuilt polys make the corner at (66.33, 107.75);
  ours' map cache (`out/nav/…navmesh`, map-sav boot) and vanilla's frame-0 save both lack it.
  Fix: `+rsf.navtiles` replays a capture's recorded tile/door-flag changes at their det frame on the
  NPC navmesh; the world check loads `out/vectors/npcw7` (npcw1 rerun with `RSF_TAP_NAV=1`, det hashes
  equal on all 4801 frames) `start.navmesh` + `navtiles.jsonl` (rsf-nav `navtiles` bin). TD#5's path
  is vanilla's corner for corner (CalculatePath probe), combat at c123, SetDestinations equal through
  c363. Live servers still need the `BackgroundTileBuilder` port (collect colliders by
  `OverlapBounds` mask 1629585665 + terrain, native `CreateNavData`, hi-res in tunnel regions):
  without it any runtime rebuild (crate kills, vehicles) diverges.
- Agent radius: truth npcs.json `agentSettings` (GetSettingsByID): Humanoid 0.25, -1372625422 0.5 —
  the fit and the guess were right; prefab.rs reads it.
- Next divergences: `firstdiv.py` compares ours' agent `next` with vanilla's body, so after a stop it
  reports false positives: s1 (c150) and s2 (c154) bodies equal vanilla's (their next SetDestination
  starts at vanilla's pose). Open: vanilla's s2 agent stops moving after the f152 pose (3D remaining
  0.325 > stoppingDistance 0.25; navigator ReachedPosition 0.5 only at the next tick), ours' agent
  walks 2 more frames before its arrival reset; harmless while ours' paths start from the body —
  check `plan_from(self.next)` vs vanilla's start (vanilla starts at the body pose). td2 (ours
  3676 = vanilla 3664): SetDestinations equal through c133 (combat move to (145.77, 98.29)); the
  c373 one starts from ours' body (145.95, 98.11) vs vanilla's (146.05, 98.01), so the body splits
  in Combat between c133 and c373 (compare bodies, not agent `next`). sd (c486), sc dumps 8–10 not
  looked at.

## fix-npc15

npcw1 base (fix-npc14 + master, replay): 339/339/229/383/370. Now, ours' own tile builds:
344/344/227/383/377. `RSF_NPC_NAVREPLAY=1` reproduces the base exactly.
- Ported `BackgroundTileBuilder` (AI.md § Tile builds): rsf-nav `build` (payload, grid, terrain
  samplers, native Recast chain); rsf-server `npc/navbuild` (static index, entity colliders,
  hooks, end-of-frame queue, checker). Offline: `navbuild_statics` (ignored) builds npcw7's boot
  tiles from terrain + statics alone: 5/31 byte-equal, hi/lo-res right on all 31, ours always
  fewer polys (entities missing there by design).
- World check: 25 of ours' landings byte-equal, 19 differ, 25 vanilla never landed, of 516
  recorded. Landing frames match vanilla's (f32–39, f160) since the tick runs at end of frame.
- Model: `rsf.navtiles.gate 32` = det-start navmesh: the load's ~500 requests already landed in
  `start.navmesh` (vanilla's -305-frame requests), so ours drops them; the det window's spawns
  (crates = DecayEntity, junk piles, spawn groups) are vanilla's f32 burst.
- Open, ranked: (1) f1932–2002: vanilla lands 310 tiles + 977 sea FailTiles from 8–48 requests
  per frame; ours requests none (vehicle settle rebuilds `BaseVehicle.CheckNavmeshSettled`?
  unidentified source with ~100 m bounds). (2) `IsTileFarFromShore` (ours adds (93,8)/(93,12) at
  f128, vanilla fails them). (3) Door rules in collect (`Door.IsNavGate`/`IsNpcOpenable`) and
  `RustNavDoorGates` (bake volumes + poly flags): unported, so builder mode drops the replay's
  door-flag writes. (4) The 19 differing tiles: dump one with vanilla's `DumpGeometryRequest`
  (geometry of a tile build) to split geometry from matrix/ulp causes.
- Goal 2, tool only: `tools/npc-firstdiv.py <det-invokes> <trace> <vanilla id> <ours id> [cm]`
  pairs vanilla TickMovement bodies with ours' `npc tick f… <uid> body [..]` lines (trace:
  `RUST_LOG=warn,rsf_server::npc=trace`, grep `npc tick` into out/, 53k lines) within ±1 frame,
  auto frame offset. First run (builder mode, ours ids s1 3587 / s2 3596): s2's first body
  divergence c126 (vanilla moves on its c126 tick, ours ticked at c125: tick phase), with ticks
  vanilla has and ours lacks at c107/c117; s1 c124 missing tick, c153 body d 11 cm. Next: the
  tick-phase (invoke jitter) for s2 before c126, then td2/sd/sc per § fix-npc14.

## fix-npc16

npcw1 base (fix-npc15): 344/344/227/383/377; tiles 25 equal / 19 differ / 25 ours-only of 516.
- f1932–2002 source: vanilla's 60 s `SpawnTick` (dive sites f1932 → the 977 sea FailTiles; junk
  piles f1936 → 310 adds; workcarts f2002). The world check never ran populations; it now does
  (`npc_world.rs` `populations`). DiveSite is a JunkPile (`RebuildTilesUnder`).
- Det captures build synchronously (tools/tap DetMode patches `synchronous = true`): each request
  builds and lands inside the requesting ServerInit, duplicates included. `rsf.navtiles.sync`.
- Ported `IsTileFarFromShore` (FailTiles 1171/1173 match), `BaseVehicle` settle rebuilds (ours'
  idle rowboat/bike never move in the harness, so vanilla's f171–573 settles, 44 adds, stay
  missing: vehicle physics), OverlapBounds narrow phase.
- Now: 157 equal / 263 differ / 34 ours-only; npcw1 336/336/230/383/370. Every tally change sits
  in TunnelDweller rows (pairing by creation order; dump 8's TD#8 now pairs at 2 cm).
- Differing tiles (`RSF_NAVTILES_DUMP`, scratch `tilecmp.py` header compare): 239 have other
  poly/vert counts (geometry), 16 only the header's y extent, 8 detail-mesh only. One
  (33,38) built hi-res on ours. Next: a vanilla `DumpGeometryRequest` of one f1936 tile.
- Goal 2 was a tool artifact: NPCPlayer.TickMovement moves nothing (LegacyNavigation off), it only
  samples the body; the body moves in BaseAIBrain.TickMovement (det sender id 0). Ours' brain
  dues equal vanilla's. `tools/npc-firstdiv.py` now compares the sample with ours' body as of that
  frame: s2's first divergence is c253 (10 cm), s1's c137 (one move ahead, 6 cm).
- Door gates not ported: needs extractor data per door (navGateIsGate, moving colliders, aperture,
  leaf rest slabs: `Door.InitializeNavGate` measures animated leaves at runtime).

## fix-npc17 (the list as given, from 2211e3c7)

1. s2 stop (c253): ours' trace shows the body still at (-47.5086, 39.4043, -43.1352) through f255,
   then the f256 path starts from the agent's `next` (-47.6049, 39.4768, -43.0800) and the body
   snaps there. Vanilla's body leaves from its body pose. s2's tile (≈42,42) is never rebuilt, so
   it's the agent: ours' agent walked on after vanilla's stop (§ fix-npc14, remaining 0.325 >
   stopping 0.25), or `plan_from(self.next)` (`rsf-ai/src/agent/tick.rs`) should start at the body.
2. RustNavDoorGates + collect door rules (`BackgroundTileBuilder.DoInitialWorkOnMainThread`: a nav
   gate's moving colliders and NPC-openable non-gate doors are not sources; gate doors add
   `GetBakeVolumes` (leaf slabs area 6, doorway area 3) to the build; `SetDoorPolyFlags` after
   builds). Extractor: per live door, `navGateIsGate`, moving colliders, `navGateApertureLocal`,
   leaf rest slabs, the bake volumes (lo/hi res); stage under out/truth-stage/npc17.
3. The 239 geometry diffs: dump one f1936 tile's sources from vanilla (`DumpGeometryRequest`)
   against ours (`RSF_NAVTILES_DUMP`); tile (33,38) builds hi-res on ours, lo-res on vanilla.
4. Settle adds (vanilla f171–573, 44 tiles): ours' rowboat 2547 and bike 2543 never move in the
   world check (vehicle physics in the harness); `settle.rs` fires once they do.
5. Goal 3: td2's Combat split (bodies between c133 and c373), sd at c486, sc losing its target
   in dumps 8–10.

## fix-npc17 done

npcw1 base (fix-npc16): 336/336/230/383/370. Now 363/363/247/379/383.
- s2 stop: vanilla's arrival `Stop` reads the agent's `destination`, which without a path is
  `_nextPositionNS` (ours returned the zero vector, so ours never stopped: the agent kept ticking
  and decayed its speed). Stop disables the agent (no ticks, `currentSpeed` kept); the next
  `SetDestination` re-enables it and `OnEnable` rebinds at the body (`Agent::enable`). s1 and s2
  now equal vanilla on every brain tick (`npc-firstdiv.py`: 1451 / 1448).
- `tools/npc-firstdiv.py` compares `BaseAIBrain.TickMovement` pre-move poses (NPCPlayer samples
  sit before or after the brain tick in a frame; s1's "c137" was that).
- Health 383 → 379: ScarecrowNPC#3 (dumps 7–10) is at 172.6 on vanilla, 200 on ours (something
  hits it on vanilla only; goal 3).
- Door gates: extractor `DoorNavDump` → staged `out/truth-stage/npc17/doornav.json` (m2 world,
  80 Door prefabs, 63 gates; 89 world doors, 71 gates). `rsf-nav build/doors.rs` bake volumes
  bit-exact on all 142 (ignored `bake_volumes_match_vanilla`). Not wired into collect yet.
- Geometry: capture `out/vectors/npcw8` = npcw7 + `RSF_TAP_NAVGEO` (vanilla's Recast input for
  every det-window build, `geo/`); ours `RSF_NAVGEO_DUMP`; `tools/navgeo-cmp.py`.
  Tiles 157 equal / 264 differ (unchanged). Survey of the 138 differing pairs with both dumps
  (scratch `survey.py`: pair by frame + tile, triangle multisets at 1e-4):
  - ~90 (most f1936 tunnel-side tiles, e.g. (30,39)): the same triangle set (equal at 1e-2), sources
    in another order (vanilla = `OverlapBounds` collider order, ours = net-id sort), plus a sparse
    set of terrain vertices with y off by ~5e-5 (both signs; tile corners off the heightmap texel
    grid, so `ExtractTerrainGeometry`'s interpolation rounds differently): check `terrain::extract`.
  - 31 pairs: other `params` bytes = hi/lo-res choice differs (e.g. (32,43), (33,36), (34,36)).
  - 19 pairs: vanilla marks source triangles area 62 (`forceUnwalkable`: collider under a
    `RustNavmeshModifierVolume`); ours never does. Needs extractor data (which prefab/static
    colliders sit under one).
  - (53,57) f32: ours adds two door-leaf boxes at (75–76, 5–7, 113) vanilla leaves out (door
    collect rule) + 126 unwalkable tris.

## fix-npc18 done

Base (fix-npc17): tiles 157 equal / 263 differ / 34 ours-only; npcw1 363/363/247/379/383.
Now (with origin/master e591d0ec merged): tiles 182 / 238 / 34; npcw1 362/362/279/379/383. The
merge brings the RHIB boat pins into `npc_world.rs` (`boat_pins`), so the pos/state moves are not
the tile fix's alone.
- Hi/lo-res (all 31 ours-hi pairs, now 0): the Prevent_Building monument markers lost their shape
  (`Kind::HiRes`), so the narrow phase passed them on AABB alone; two ~500 m volumes' AABBs cover
  the f1936 tunnel-side tiles. Items now keep their shape plus a `hi_res` flag; spheres/capsules
  overlap as swept spheres (`statics::Round`, `overlap::swept`), not as their box source.
- Terrain: `navbuild_terrain` (ignored test, tests.rs) compares `terrain::extract` with the leading
  vertices of every npcw8 vanilla dump: 7528 / 122638 vertices (470 / 1339 dumps) have y off by
  1e-5–6e-5 (both signs; x/z equal). Not fixed: the rounding model in `height_row` (Mono double
  per statement, narrowed at locals) is off somewhere; try f32-per-op and other narrowing points
  until the test passes. `rsf_nav::build::geo::read` reads dumps.
- Remaining differing pairs (scratch `npc18/survey.py vanilla_geo ours_geo tiles_dir`): 109 same
  params with triangles only one side has (terrain y, source order, doors), 19 with area-62
  triangles (modifier volumes), 9 vanilla never dumped.

## fix-npc19 done (not gated; ungated push at handover)

Base (fix-npc18): tiles 182 / 238 / 34; npcw1 362/362/279/379/383. Now: tiles 202 equal / 218 differ / 34 ours-only; npcw1
unchanged (the tile fixes reach no NPC yet). World runs need `RSF_WORLD_TRUTH=out/truth-stage/npc19/full`
(shared truth + doornav.json + modvol.json) until both are installed.
- Terrain: `navbuild_terrain` passes (0 / 122638). Mono keeps `SampleRow`'s local `num` in double;
  found by sweeping every narrowing combination (rsf-nav terrain.rs). Tiles 182 → 184.
- Source order alone changes tile bytes: (30,42) f1936 has the exact same vertex set and params on
  both sides and still differs. Vanilla = `GamePhysics.OverlapBounds` = PhysX scene-query order
  (static `BVHPruner`, then dynamics); docs/physics/PHYSICS.md § Pruner order has the static tree
  dump and the sweep/raycast walk, not the overlap walk. Most remaining "vanilla-only+ours-only"
  pairs are this plus 1-ulp vertex diffs from `localToWorldMatrix` (e.g. (30,39): 27 verts off by
  one ulp, a native matrix product ours' `matrix::chain` rounds differently).
- Area 62: tools/truth `ModVolDump` → staged `out/truth-stage/npc19/modvol.json` (m2 save; 482
  static mesh colliders in monuments, 106 entity prefabs). `navbuild/modvol.rs`; tiles → 196.
  Left: (1936,34/35,38/39) an entity under a volume sits elsewhere on ours (pose, not area).
- Door gates in collect: `navbuild/gates.rs` (moving colliders / NPC-openable doors out, gate set,
  `CollectGateDoorsReaching`, bake volumes into `build_tile`). Monument-nested doors' colliders are
  in the monument's baked parts: dropped by the dumped world doors' matrices
  (`is_world_door_part`). (53,57) f32 now equal to vanilla's input; tiles 196 → 202.
- Not done: `SetDoorPolyFlags` (RustNavDoorGates.cs 393–940: `ReassertAll` when the default navmesh
  is set, `OnTileBuilt` → `FlushTileReasserts(complete:false)` 24/tick from the tile tick, owners
  via `doorGrid` +12, ref cache `apertureRefs`; vanilla's writes are in npcw7's navtiles.jsonl for
  a check), settle adds, goal 3.

## fix-npc20 done (not gated; ungated push at handover; 580428db merged)

- `SetDoorPolyFlags` ported: `navbuild/doorflags.rs` (registry in `Register` order, `doorGrid`,
  owners + neighbour lists, `OnDoorToggled`, `with_nav`) and `doorapply.rs` (`ApplyDoors`,
  `ApplyGroupToNavmesh`, `SetDoorObbFlags` with the aperture ref cache, `OnTileBuilt`,
  `FlushTileReasserts` 24/tick or complete after a sync request, `ReassertAll` once on the
  builder's first tick, unchecked). Hooks: `door_model::server_init` → register,
  `on_flags_changed` (Open bit) → toggled. Check: `navbuild/doorcheck.rs` against navtiles.jsonl's
  default-navmesh writes (frame, area, state, centre/half/axis/owner bits, owners, out count);
  summary line `door writes: …` in the world test, `differ:` debug lines show vanilla's vs ours' key.
- Probed: native out count = polys matched, not changed (boot's 145 writes replayed on npcw7
  start.navmesh give vanilla's counts), so re-running ReassertAll on start.navmesh rebuilds
  vanilla's ref cache.
- First run (before the overlap order): tiles 202/218/34 (unchanged), npcw1 362/362/279/379/383
  (unchanged); `door writes: 6 equal, 8 differ, 2 ours-only, 599 vanilla-only, of 613`. Ours
  writes only at f32: vanilla's big batches (f128 ×172, f160 ×343, then 2–4 per toggle from
  f1013) are missing — find why (no OnTileBuilt reach? toggles not hooked? tunnel doors' reasserts
  queued by independent navmeshes). At f32 doors 1163/1221 equal, 1062/1188 differ (the reworked
  doorcheck prints both keys: not yet run). Underwater-lab doors (y −43, f9/f10/f32):
  vanilla queues them from IndependantNavmesh tile landings; ours builds no independent navmeshes
  (TODO in doorflags.rs; their default writes change 0 polys).
- Overlap order: `BVHPruner::overlap` = UnityPlayer.so 0x1f90f10 (vtable 0x221f428), shape type
  at ShapeData+0x62, box case 0x1f914aa, isOBB +0x60, AABB walk 0x1f9172f: stack DFS, child1
  descended first, child2 pushed — a leaf's order = preorder rank. `navbuild/prune_order.rs`
  sorts the map statics by matched leaf rank (kind + centre ≤ 2 cm, one per leaf) from
  `pruner.<size>.<seed>.txt`; unmatched after. Not yet scored (built, not run).

## fix-npc21 done (not gated; ungated push at handover; 580428db not yet on master)

- 0716cc55: porttags lint clean, build ok. World runs need an ABSOLUTE `RSF_WORLD_TRUTH`
  (`$PWD/out/truth-stage/npc19/full`; cargo test's cwd is the crate dir).
- Pruner order was never applied in the world test: `cfg.colliders` was relative, so
  `physics::tree_path` missed. event_world now sets it absolute. With it: 8696 of 8777 statics in
  pruner order; tiles 202/218/34 → 204/216/34 (f1936 [32,44], f32 [56,56] now equal, no tile
  regressed; per-tile diff of the two runs). Kept.
- Door writes: `DoorHalfExtents` uses `Transform.lossyScale` (rsf-physics `lossy_scale`, 1-ulp
  x/z on rotated doors): 8 differ → 0, now 14 equal. `PlayerBoat.IsPartOfPlayerBoat` ported
  (Register skips, OnDoorToggled unregisters; `IsBuiltOntoAnUnfinishedBoat` TODO, no
  BoatBuildingStation). Summary now counts vanilla-only writes that change no polys.
- Why the 599 vanilla-only: all are underwater-lab (y −43) or oil-rig (off-map x≈830) doors, all
  `outRefCount` 0. `RustNavigation.RebuildTilesInBounds` rebuilds each `IndependantNavmesh` in
  bounds first (synchronous: its `AddTile` → `OnTileBuilt` queues the doors, then
  `FlushTileReasserts()` complete), and `IndependantNavmesh.Rebuild` → `ReassertInBounds` (f9/f10).
  Late pairs (f1013, f1073, …) are door 821.6/36.3/−431.7 on the oil rig toggling. Porting needs
  an `IndependantNavmesh` dump (position, rotation, `size`, `canMove`, `forceHiRes`; none in
  truth) and their tile builds (AddTile vs FailTile decides `OnTileBuilt`).
- The 2 ours-only writes (door 1034, industrial_a_c, a real gate) come from ours-only tile
  landings at f1936 ((57,46..49), (58..60,49)): ours' rebuild bounds are one row/column larger
  there. Fix the tiles; the door writes follow.
- ScarecrowNPC#3 (sa): it is OURS at 172.6, vanilla stays 200 (the old note had it backwards).
  Ours: its own beancan (thrown det f1904, as vanilla's 4957) explodes at f2017 and hits it for
  115 raw. Vanilla: fuse ends f1945, draws the dud roll (0.168 < 0.4 → dud, no damage). Ours' draw
  log (`RSF_NPC_RANDLOG`): ours' state at the f1904 `GetRandomTimerTime` is one draw ahead of
  vanilla's (ours 3 draws → ×1 fuse; vanilla 2 → ×0.334); the extra draw is ours' dud roll at
  f486 for the f369 grenade, which vanilla skips (NPC creator). Ported
  `DudTimedExplosive.Explode`'s NPC-creator branch (dud.rs), but the world run still showed the
  f2017 hit: not yet confirmed whether the f486 draw is gone (rerun with `RSF_NPC_RANDLOG`).
  Open: vanilla DOES draw the dud roll at f1945, so its creator there is not a live NPC; find
  why (thrower destroyed? creator unset?) before ours can match.

## fix-npc22 done (not gated; ungated push at handover; 4e9bb871 not yet on master)

- 305c7a72 merged (coordinator's 4e9bb871 + origin/master). porttags lint clean; clippy not run
  (the merge runs it). `navbuild/indnav.rs` and its `navbuild::start` hook were never compiled
  (written after the last world run's build); scores above predate them.
  `RSF_WORLD_TRUTH` still needed until 305c7a72 is on master.

- sa's grenade solved. Vanilla's f1945 `DudTimedExplosive.Explode` draw is NOT a dud roll: the
  explosion effect (beancan_grenade_explosion, tap t=…764.366) is sent, and det-rand nests
  `TreeEntity.DoBirds` (same s0) inside it: the blast hit a tree. The NPC-creator branch (dud.rs)
  is right; ours' f486 dud draw is gone (randlog). Real cause: ours keyed all three fuse draws
  `DudTimedExplosive.GetRandomTimerTime`, but the census keys the base draw by its innermost
  method `TimedExplosive.GetRandomTimerTime`, so the lockstep seek started one draw late (×1 fuse
  instead of ×0.334). Fixed (`random_timer_time`: `range_as`). npcw1 362/362/279/379/383 →
  366/366/281/383/383; sa 200 = vanilla. Tiles/doors unchanged (204/216/34, 14/0/2/599).
- Not ported: `ThrownWeapon.ServerThrow`'s tumble (3 draws, `tumbleVelocity` 40 on beancans;
  the census has no key for them, ours' `Body` has no spin).
- Ours-only tiles at f1936: the request is junkpile_e (net 5346, prefab 2264041007 at
  132.3/3.0/7.2), `RebuildTilesUnder` bounds [118.2,-1.0,-6.9]..[146.4,7.0,21.3] → tiles
  (57..60, 46..49); junkpile_h/_g's requests land on (58..62, 44..48), which vanilla has. So
  vanilla's _e bounds are smaller on −x and +z. Layer mask matches (SOURCE_MASK = 0x41218101).
  Suspect `Collider.bounds` (PhysX world bounds of a rotated mesh collider) vs ours' transformed
  local AABB (`hooks::under`); dump the pile's collider bounds next. Debug line
  `navbuild tiles f… [first]..[last] for min..max` (queue.rs) shows each request's tiles.
- Independent navmeshes: vanilla builds oil rigs (324, 289 tiles), lab (40), minedungeon (64)
  just after the det start; npcw7 probe.jsonl (not navtiles.jsonl, filtered to default) holds
  their AddTile/FailTile. Big door batches f128/f160 line up with default FailTiles of off-map
  requests (clamped edge tiles): those requests reach the rig navmeshes first, whose AddTiles
  queue rig doors, flushed complete. Added: tools/truth `IndNavDump` (indnav.json), registry
  `navbuild/indnav.rs` (GetBounds, rcCalcTileNum, FindNavmeshesInBounds; loaded at
  `navbuild::start`, not yet used), AI.md § Independent navmeshes. Staged dump: 4 active (rigs
  324/289 tiles, lab 40, minedungeon 64 = vanilla's log), 8 inactive (deep-sea islands,
  ghostships `canMove`); the dump runs before their tiles land (`built` 0, `withData` empty), so
  the AddTile oracle is npcw7 probe.jsonl. Next: queue.rs builds per
  navmesh (`Built` gets a navmesh index, grid per navmesh, ForceHiRes), `RebuildTilesInBounds`
  independents first, `OnTileBuilt` with the independent's grid, boot `Rebuild` +
  `ReassertInBounds`; check against probe.jsonl's per-navmesh AddTiles.

## fix-npc23 done (not gated; ungated push at handover; 305c7a72 not yet on master)

- indnav.rs + `navbuild::start` hook compile clean (check + clippy). At 133c9218 as is: npcw1
  366/366/354/383/382 (pos 281→354, target 383→382 vs the pre-305c7a72-merge numbers; no
  baseline rerun), tiles 204/216/34, doors 14/0/2/599.
- Independent navmeshes routed (`queue.rs`/`indnav.rs`, AI.md § Independent navmeshes): boot
  `Rebuild` queues all 717 tiles, requests hit independents first, a built independent tile only
  feeds `OnTileBuilt` (no native navmesh yet). Doors 14/0/2/599 → 369 equal / 81 differ / 53
  ours-only / 163 vanilla-only of 613; npcw1 and tiles unchanged. Next: where the remaining
  door mismatches sit (`RUST_LOG=rsf_server::navbuild=debug`); likely boot tiles landing all on
  tick 0 vs vanilla's ticks 0–10 (npcw7 probe.jsonl per-nav AddTile ticks: rigs 0–9, lab 9–10,
  minedungeon 10), and FailTiles (lab/minedungeon) vs ours' results.
- junkpile_e bounds hypothesis refuted. Tap: `NavTileTap.Under` (`RSF_TAP_NAV=1`) records
  `RebuildTilesUnder`'s pose, `WorldSpaceBounds` and every collider's `bounds`; capture
  `out/vectors/npc23u` (1990 frames; NOT npcw7's run: boot took 347502 frames, det hashes differ
  from f0 on, no junkpile_e at f1936). Its junkpile_e (seq 24826) at the same pose in ours
  (`navbuild_under_bounds`, ignored test): mesh and box AABBs equal vanilla's to 1e-4 (PhysX =
  transformed cooked local AABB, as ours); capsules ~0.1 m looser (ours a box) but enclosed by
  mesh 76's. So ours' f1936 extra row is the pile's pose: ours' request is 8.0 m tall, an upright
  junkpile_e is 6.48 m (vanilla's piles are all yaw-only) → ours' pile is tilted or scaled.
  Next: log ours' junkpile_e rotation at spawn (spawn_group/spawn.rs `random_rotation`/align).

## fix-npc24 done (not gated; ungated push at handover; c5611340 not yet on master)

- Base c5611340 (8803b07b + plugins test fix). Baseline there: npcw1 366/366/354/383/382, tiles
  204/216/34 (FailTile 1171/0/2), doors 369/81/53/163. `tools/npc-world.sh <tag>` (nice, log to
  out/npc-world/<tag>.log, prints score lines); world runs still need `RSF_WORLD_TRUTH` and now
  `RSF_NPC_NAV=$PWD/out/vectors/npc24nav` until its navtiles.jsonl is installed (§ Install at merge).
- Boot tile timing (goal 3): vanilla's per-tick budgets are wall-clock, so it is a pin (AI.md
  § Independent navmeshes): navtiles.jsonl carries independents' landing frames, the gate holds
  only the default. Doors 369/81/53/163 → 375/85/2/153; npcw1, tiles unchanged. Left: f128
  vanilla 172 writes vs ours 47 (vanilla lands oilrig_1 (9,7) six times at f128, one per request;
  count ours with the `navbuild ind land` debug line), f10 4 short, f193 2, f1013+ one pair each.
- junkpile_e (goal 2): NOT a pose port. Ours' pile is yaw-only (345.77°); the 8.0 m height is an
  upright _e (npc23u's piles are 7.65–9.78 m; the 6.48 m figure was wrong). The yaw is RNG drift:
  vanilla's matching Sample (det-rand f1936 s0 [3374699254,…]) draws x .65243, z .25771, dither
  .96048/.73179, yaw .74548 = 268.37°; ours' attempt starts 2 draws early and takes .96048.
  Sample run lengths split at run 109 of the f1936 fill (scratch runs.py: vanilla's det-rand
  vs ours' randlog). Vanilla has no `DensitySpawnPopulation.SubFill` draws there (ours draws
  `Range(ClusterSizeMin, ClusterSizeMax+1)` = Range(1,2) per node); check where vanilla keys that
  draw and the Sample/TryTake interleave before touching spawn code.
- Goal 4 groundwork: `rsf_nav::NavMesh::empty` (CreateEmptyNavMesh), compiles, unused.

## fix-npc25 done (not gated; ungated push at handover)

- Base fc6418a3 + fix-npc24-pin (cda2a852). Baseline there unchanged: npcw1 366/366/354/383/382,
  tiles 204/216/34, doors 375/85/2/153.
- junkpile_e drift (goal 1): the npc24 premise was wrong. Vanilla does draw `SubFill`'s
  `Range(1,2)`: det-rand records nest (a method's record spans its callees; `SubFill` shows once,
  frame-wide), and there is exactly one unrecorded draw before every `Sample` record. Per-attempt
  Sample draw counts match ours through attempt 217 of the f1936 fill; attempt 218 (node 165,125)
  is the first split: vanilla accepts try 7 (29 draws), ours rejects it and all later tries (60).
  Ours' try 7 at (144.6485, -9.0136) hits layer 0 at y 6.456 in `placement_cast` (PlacementCheckMask
  includes 0, PlacementMask = terrain only). That is ours' halloween-bone-collectable (id 5126, spawned
  at sim f1925 at (144.659, 5.773, -9.345), population collectable-resource-stone, `AlignToNormal`; capsule
  r 0.33, h 1.08, center y 0.36, layer 0). The ray is 0.3318 m from the pivot horizontally, so the
  hit depends on the capsule's tilt to within about 2 mm. Next: log ours' rotation and normal for that
  spawn (a trace in `distribution::sample` on success). Then check `HeightMap.GetNormal`,
  `LookRotationForcedUp` and the ray-capsule test against vanilla, or probe vanilla's collectable
  pose. The trace run failed to link: an rlib went missing from the shared build dir.
  Scratch scripts (scratchpad npc24/): gaps.py (unrecorded draws between records), attempts.py
  (per-attempt counts, vanilla vs ours' randlog), findtry.py (find an attempt in `spawn_try`
  traces), draws.py, vruns.py.
- Independent navmeshes (goal 2): `IndNavs::meshes` makes a native `RustNavmesh` per registered
  navmesh (`NavMesh::empty` over `GetBounds()`, lo-res params; moving ones still world-space, TODO).
  They are held in `NpcAi.ind`. Landings AddTile/FailTile into them (`IndMesh::land`, `IsBuilt` via
  wasBuiltOnce). With a gate and pin, the non-pinned boot tiles build and land silently on the
  first tick (vanilla landed them before the start save), with no `OnTileBuilt`. `indnav::find_at`
  (FindNavmeshAtPosition) feeds `events_api::sample_navmesh` (RustNavMeshHelpers.SamplePosition).
  Not wired: agent binding (`RustNavMeshAgent.BindNavmeshAt`: Body would carry the bound mesh and
  `Live` would pick it), Raycast/CalculatePath helpers, the animal `nav_sample` in plugins.
  World check (ind25): every logged independent landing adds natively (826 `native true`, 0
  false). Scores unchanged: npcw1 366/366/354/383/382, tiles 204/216/34, doors 375/85/2/153.
- Goal 3 (door diffs) not started.

## fix-npc26 done (not gated; ungated push at handover)

- Base fix-npc25 e3dd2fde (fix-npc24-pin not yet on master at push). Scores (npc26a, with
  `RSF_WORLD_TRUTH=out/truth-stage/npc23/full RSF_NPC_NAV=out/vectors/npc24nav`): npcw1
  367/367/352/383/383 (was 366/366/354/383/382), tiles 365/95/0 (was 204/216/34), doors
  442/18/0/153 (was 375/85/2/153). pos_1m −2 = late tunnel-dweller dumps 8–10 reshuffled (chaotic).
- Bone (attempt 218): not tilt math. Vanilla's pose equals ours (probe `SpawnHandler.Validate`,
  capture `out/vectors/npc26spawn`, det hashes = npcw1 to f2000): `CollectibleEntity.PreProcess`
  removes the root collider serverside. Ported: `ColliderLibrary::remove_root_collider`
  (rsf-physics `library/preprocess.rs`), applied by `Physics::server_preprocess` in `Sim::new`.
  Junkpile fill (vanilla f1936 = ours' randlog frame 1938) now matches through attempt 231.
- Doors: `transform.right`/`lossyScale` read the store-normalised rotation (`doorflags::door`).
  Left: 18 writes of one lab door (504.85, −396.62; Euler with x/z ≈ 1e-4): no candidate matches.
- Agent binding: `agent::bind_at` (BindNavmeshAt: independent mesh at the spawn when built, else
  the default), `Body.bound`, `agent::mesh` feeds `Live.nav`. Underwater dwellers already matched,
  scores unmoved. TODO: OnEnable/anchor-loss rebinds stay on the bound mesh.
- `spawn_try` trace (`rsf_server::spawn=trace`) in `distribution::sample`; scratchpad npc26/
  try_at.py finds an attempt's tries from its first Sample draw's s0 (junkpiles: dithering 0).

## fix-npc27 done (not gated; ungated push at handover; origin/master a25a56a2 merged)

- Triggers (attempt 232's bush): `m_QueriesHitTriggers` = 1 in the install's globalgamemanagers
  (scratchpad npc27/ggm.py). Port: PHYSICS.md § Semantics, Triggers (`.trig` sidecar; main
  `colliders5.bin` rebakes byte-identical, `cmp` checked). `RSF_WORLD_COLLIDERS` in npc_world.
  Junkpile fill: per-attempt Sample draws equal over all 12500 attempts / 118500 draws (attempts
  1655–56, 2463–69 split 13+5 vs 9+9: same draws, attempt boundary only; s0 realigns). Control
  without the sidecar: first split at 232. Scores unmoved (npcw1 367/367/352/383/383, tiles
  365/95/0, doors 442/18/0/153), f1936 tile diffs not shrunk.
- Regress (staged bake, filtered): corpse-gather-s1, deaths-helispawn-s21, deaths-npchits-s14,
  itemphys-poses-s10/s40, frames-mutate-r1, frames-siege-r2, siege-spawn-r7, siege-explosive-r2,
  netids-spawnpins-s15, spawns-unsaved-s4, ai9-bears: all pass (siege-explosive-r2 failed 52>48
  on the pre-merge base with or without the sidecar; passes after the merge).
- Trigger query audit (vanilla QTI × mask vs trigger layers; only Sample opts in so far). Vanilla
  hits triggers, ranked by triggers on the overlapping layers: BoatAI feelers
  (`boat_ai/avoid.rs:43`, QueryParameters default, layer 18: 6414); PlayerHelicopter.IsGrounded
  (`vehicle/engine/ground.rs:41`, bare Raycast, all layers); BatteringRam.GetRamImpactEffect (47);
  Ballistics.GetBulletHitPoint / heli+Bradley gun traces / FireProjectile / SV_Launch /
  ThrownWeapon.DoDrop / Vis.Entities (Collide) splash+radius callers (24); ValidDismountPosition
  (23); AutoTurret.ObjectVisible, heli PlayerVisible, BoatAI spawn CheckSphere, FlameThrower,
  LiquidWeapon (22); CH47 casts, WaterCatcher (21); then ≤ 19: IsVisible, GetGroundInfo,
  SunRaycast, heli terrain casts, Snowmobile, NPCDwelling, ComputerStation, IsOutside, small Vis
  callers. `GamePhysics` wrappers (`game.rs`) still ignore triggers though vanilla's Trace*/Check*
  default to UseGlobal: opt in per site with a regress run each. Ignore in vanilla (keep): every
  LineOfSight*, ServerFall, IsSeatClipping, SettleOnGround, ServerProjectile, Catapult, BaseBoat
  drift, TriggerParent checks, OverlapSphere users.
- Trigger gaps: map-nested entities' triggers are not rerooted (`reroot_level`); body-rooted
  entities place triggers in Entity form; entity triggers don't follow `ColliderStage`.
- Agent rebind: `indnav::Navs` (default + independent meshes, borrowed per brain tick);
  `BindNavmeshAt` on spawn, OnEnable (`set_agent_enabled`) and an unanchored `isOnNavMesh`. TODO:
  rsf-ai's own anchor-loss `try_bind` (`EnsureAnchorValidAfterTileRebuild`, path.rs) stays on the
  bound mesh (needs the agent API to take a mesh resolver).
- Lab door (18 writes, 504.85 −396.62): only axis.x differs, 1 ulp. Vanilla's quaternion has `w`
  2 ulp higher (search over ±2 ulp per component: every hit is w+2, y+0; ours' managed rotate and
  Normalize reproduce ours'). Ours' rotation comes from the save's Euler; vanilla's runtime
  transform is the monument hierarchy's composition. Fix = compose map-entity world rotations as
  the hierarchy does (or pin it). Trace: `door right` (navbuild=trace), scratchpad npc27/door2.py.

## fix-npc28 done (not gated; ungated push at handover; origin/master 71fe610c merged)

- Scores (staged `.root`, `RSF_WORLD_COLLIDERS=out/physics-stage/npc28/colliders5.bin`): tiles
  365/95/0 → 380/80/0; npcw1 367/367/352/383/383 and doors 442/18/0/153 unmoved. Bradley crew
  260/676 unmoved. Filtered regress (12 entries incl. corpse-gather-s1, itemphys-poses-s10,
  deaths-npchits-s14, sja3-npcshots-s25, ai9-bears, quarry-run, physics-corpse-settle): all pass.
- Tiles, cause 1 (ported): prefab root scale. `Instantiate` keeps the prefab root's `localScale`
  (cacti 1.495) and `ResourceEntity.InitShared` multiplies the decor scale into it; ours started
  from one, so restored cacti were 1/1.495 too small. PHYSICS.md § Prefab root scale.
  Staging a bake for a world check: copy `colliders5.bv4` and `pruner.1000.12345.txt` beside it
  (the pruner is read from beside the colliders; without it the statics lose vanilla's order).
- Tiles, cause 2 (open, first divergence): collectable-resource-stone's repeating fill (vanilla
  det f1923 = ours randlog f1925) makes one attempt more than vanilla (3 trailing draws). Ours
  rejects a halloween-metal collectable at (−193.27, 26.84, −48.48) on `BoundsCheck` against
  4-module car 2584 (layer 15); vanilla places it (its tile (29,42) has the box). Every later
  density/count decision then shifts: the halloween/wood collectable diffs at f1936–1970 (tiles
  27–31 × 42–45, 33,39, 58,38, 60,36, 60,41). Car 2584's root barely moves in vanilla
  (det-invokes poses), so ours' car colliders differ: also seen at cars 2568 (2-module) and 2610
  (3-module): vanilla has 8/4 boxes where ours has 6/3, extents shifted ~0.7 m (tiles 34–35 ×
  38–39, 58,46–47). Next: dump a modular car's colliders (modules are child entities) vs the
  prefab chain; vehicle line may own it. Tools: scratchpad npc28/seqdiv.py (vanilla census calls
  vs ours' per-draw randlog: missing states, trailing extra draws), vdiff.py (vertex-order diffs),
  `RSF_NAVSRC_AT`-style probe (removed; re-add in `collect::collect` to name a source).
- Safe zones wired: `safe_zone_trigger::entity_in_safe_zone` (BaseNPC2: `IsBoundsInsideSafeZone(
  WorldSpaceBounds())`, else `BaseEntity.InSafeZone`) in the NPC host/senses and animal sight.
- Bradley crew (first diff dump 25): vanilla's f217 scientist fires a 4-shot burst at det f227
  (ShotTest + 4 ServerUse, census); ours' first ShotTest is vanilla's second (f289 = ours f291),
  first ServerUse at ours f459. EquipWeapon draws now match (f217/f226 = ours f219/f228). So
  ours' brain misses the f227 burst: target/LOS/facing (`targetAimedDuration`) at its first
  thinks after spawn. crew1 has no NPC probes: next is a crew capture with
  `data/vector-probes/npc.toml` (SenseComponent/AttackTick state) to see the first-think inputs.
  `RSF_NPC_RANDLOG` now works for the crew check.

## fix-npc29 done (not gated; ungated push at handover; origin/master f9957ba2 merged)

- Scores on the merged tree: npcw1 367/367/352/383/383 and tiles 380/80/0 unmoved; doors not
  re-run (no door code touched). Filtered regress (combat5-flame-s26, combat6-fire-s28,
  sja2-flamepin-s10, sja2-firespread-s35, attacked-fireball, sja3-npcshots-s25, hurt-fire-s33,
  deaths-npchits-s14, deaths2-npchits-s9, ai9-bears): 10/10 pass, attacked-fireball better
  (96 → 94 differ).

- New crew capture `out/vectors/crew29` (bradley-crew.txt + `data/vector-probes/npc.toml`,
  det-invokes, det-rand; same run as crew1, byte-identical Bradley dumps). Its `probe.jsonl` was
  deleted (769 MB), and the world check reads `BradleyPins` from it, so crew29 is NOT a world-check
  reference (9/637, Bradley static); its `vec/` still serves the rsf-npc oracle. Scores are vs the
  default crew1: 260/676 → 339/637 (first diff dump 25 → 44).
- Ported: `NPCPlayer.EquipWeapon(skipDeployDelay)` → `AttackEntity.ResetAttackCooldown` (the
  f227 burst); NPC FlameThrower (`weapons/flame_npc.rs`: ServerUse/StopFlameState 1.25 s,
  ServerReload, ammo top-up; FlameTick 0.4 s first fireball, 0.25 s cadence, npcDamageScale, no
  0x800, ignoreNPC fireballs, no condition loss); FlameTick/StopFlameState in LateUpdate's slot;
  FireBall merge (`weapons/fireball_merge.rs`, canMerge from entities.json); fireballs'
  ignoreNPC covers NPCPlayer/RidableHorse; `RustNavMeshAgent` starts at the prefab's
  `_desiredSpeed` (Gen1 via npcs.json; rsf-ai's oracle `loco.rs` still 0, TODO).
- Crew check pairs event NPCs with vanilla ids by prefab (`NpcPairs::from_invokes`, under
  `/npcplayer/`): TriggerDown's curList slot and census jitter.
- Open, first diff dump 44 (vanilla FireBall#1 at (9.00, 17.79, −117.76) ours lacks): fireball
  physics. Ours' 1189 comes to rest (Think's `|Δpos/dt| < 0.05`, same as vanilla) at ours f353 =
  det 351 and merges 1190/1191; vanilla's 4865 rests two thinks later (det 383, out at 415).
  Fireballs ride the shared `item_physics` sphere (Coulomb friction 0.6, no rolling, sleep after
  0.4 s); vanilla's flamethrower_fireball is a BoxCollider Rigidbody (mass 0.1, damping 0/0.05,
  ContinuousDynamic) that tumbles ~0.7 m downslope after landing and rocks back (crew tap
  poses, dumps 37–42), where ours sticks at its landing point. Ported: PhysX `Kind::FireBall`
  (prefab library box). The crew check runs it under `--features physx` (m2 map for the scene):
  fireballs rest within ~5 cm of vanilla's, the merge lands at det 383 as vanilla's, first diff
  dump 44 → 63 (FireBall#1/#5 vanilla-only, score still 339/637). Default (sphere) builds keep
  dump 44. Next: dump 63's fireballs, then whatever moves the score.
- Trigger opt-ins (goal 3): FlameThrower's flame `SphereCast` and its fireball-spawn
  `GamePhysics.CheckSphere` (`GamePhysics::check_sphere_global`) now hit triggers; combat5-flame-s26
  and sja2-flamepin-s10 pass (state≠ 360 → 359). The NPC shot's `TraceAll` passes `Ignore`
  (no change). Run filtered regress directly (`target/sim/replay regress run -j 2 …`), not through
  locked.sh: merge waves hold the gate lock for the whole batch. Lab-door rotation and the rsf-ai
  anchor-loss rebind are untouched. Also scientist 3689 poses drift
  from det 272 (0.9 cm → 11 cm; scratchpad pose.py compares TickMovement poses vs "npc tick").
- rsf-npc vectors on crew29 (`RSF_NPC_VECTORS=…/crew29/vec`): 2583 pass, 4 fail — AttackTick /
  TriggerDown write flamethrower `ammo` (149), not modelled in rsf-npc.
- Vanilla bug kept: FireBall merge's `fireBall.Invoke(Extinguish, 1f)` binds the merging one's
  own Extinguish (fireball_merge.rs header).

## fix-npc30 done (not gated; ungated push at handover; origin/master 107381ca merged)

- Bradley crew 339/637 → 636/637 (default and `--features physx`). Cause of scientist 3689's
  det-272 drift: `SpawnScientist` makes road-spawned crews "Animal" agents, and
  `agentTypeRadius` = `NavMesh.GetSettingsByID(Animal).agentRadius` = 0.5 (globalgamemanagers
  NavMeshProjectSettings; Humanoid 0.25, Vehicle 2, New Agent 0.5) → Unity-braking
  `slowDownRadius` 1.0 (`overrides::agent_type`). Fit from vanilla's TickMovement poses first.
- `BaseNavigator.SetBrakingEnabled` now sets the agent's `autoBraking` (was a dead brain field).
  npcw1 367/367/352/383/383 → 368/368/354/383/383. Tiles/doors not re-run (no navbuild change).
- PhysX FireBall interpolation (`item_physics/physx/interp.rs`, PHYSX.md § Interpolation): crew
  fireballs 4864/4865 bit-exact through free fall; split at the first terrain contact (4864 one
  step after it, 4865 at it) = PHYSX.md stage-10 scene history. Dump 63 (physx) unchanged:
  vanilla 4865 rests 1.15 mm/think (< 0.05·dt = 1.56 mm, stationary at det 383, merges 4864);
  ours 1192 lands 6 cm off, moves 1.66 mm, so 1191 merges first. Also in-frame order: vanilla
  thinks 4865 (list slot 550) before 4864 (555); fireballs have no census pairing (`NpcPairs`
  covers `/npcplayer/` only; ours' 6th fireball spawns elsewhere than vanilla's 4876, so
  creation-order pairing would mispair from #6).
- rsf-npc oracle on crew29: 2587 pass / 0 fail (`GetHeldEntity().ammo` = the shot's/reload's
  write, UNMODELLED like the magazine).
- Left, dump 296: ours mounts 3689 at det 2399, vanilla 4821 ~2409. Poses exact to det 1500;
  from there vanilla starts each Cover → Combat → TakeCover move later (7 frames at det 1510,
  22 at 1672). Cover's exit is a `Timer` 2.5–4 s accumulated from think deltas: vanilla's think
  frames come from AIThinkManager's wall-clock budget (no think in det-invokes). Next: probe
  `BaseAIBrain.Think` / `TimerAIEvent` (elapsed, currentDuration) on a new crew capture to tell
  the draw from the delta.
- Debug traces added: `fireball think` (rsf_server::weapons trace), `bradley mount`
  (rsf_server::events debug), `interp` (physx_trace trace). Scratchpad npc30/: fb.py (vanilla
  fireball dumps), vthink.py, traj.py (vanilla NPT/Think vs ours' interp trace).

## fix-npc31 done (not gated; ungated push at handover; origin/master 05117df1 merged)

- Bradley crew 636/637 → 637/637 on the new reference `out/vectors/crew34` (crew1 stays 636).
  Not the think cadence: vanilla thinks every 0.3125 s in det mode, as ours. Three harness causes:
  1. Census ownership: the world's tunnel dwellers think in vanilla (not in the crew world) and draw
     `TimerAIEvent.Reset` in the crew's frames; at det 1367 dweller 3637's Range(40, 40) drew before
     4821's, ours' 3689 took it (cover 3.54 s vs 3.99). tools/tap RandCensus now writes `"ent"` for
     Gen1 brain parts (BaseAIEvent, BaseAIBrain, states, senses, navigator); ours' brains take only
     their NPC's draw (`rand::shared::with_owner`, vanilla id via `census_pairs::owner_id`).
  2. Brain invokes: InvokeLog logged `BaseAIBrain.TickMovement` with id 0, and `log_lines`' where
     match misses the spawn-frame run, so 4835's TickMovement jitter went unlabelled and its dues
     drifted (stop point 4 cm off at det 776, cover cycle one think late from 1489). InvokeLog now
     names the brain's NPC.
  3. Dump timing: both mount at det 2409; the tap dumps in ServerMgr.Update's postfix (after the
     think queue), ours before the thinks. `events::dump::AfterThinks` (crew check only) defers
     `rsf.dumpev` to after `npc::brain::frame`. Deferring every check's dumps lost 5 checks;
     moving `npc::brain::frame` before `scenario::frame` lost npcw1 state 368 → 364. Both reverted.
- Captures: crew31 (npc.toml + TimerAIEvent/DoProcessing probes, probe.jsonl kept), crew32 (census
  ent), crew33 (1000 frames, `data/vector-probes/npc-move.toml` per-frame agent Tick), crew34
  (ent + brain invoke ids; the reference). Scratchpad npc31/: owners.py (census draw → owner via
  probe rng), vtick.py (det-invokes rows), jit.py (DoTick walk values), vstates.py, vrec.py.
- Traces added: `invoke jitter` (rsf_server::invoke trace), `label: no draw` (lockstep trace).
- Event world baseline on this base: 12 pass, 2 fail before and after (the 2072/2660 and 192/197
  checks), unchanged by this branch.
- Not done: lab-door hierarchy rotation; rsf-ai anchor-loss rebind (only the non-following branch
  rebinds, which uses no mesh after: a post-tick rebind is still inexact, since `try_bind` moves
  `next`/`prev` before the speed smoothing); trigger opt-ins.

## fix-npc32 (not gated; ungated push at handover)

- Scientist2FSM (rsf-ai `scientist/`): `InitShared` graph in add order (`Fsm::branch_to` =
  `AddTickBranchingTrans`; shared guard instances are one `TransId`), Patrol
  (`TrySetPatrolDestination`: Range, `SampleConnectedPositions`, a value per candidate only within
  `homeRadius`, zone/water/path checks, end-direction trace) and PatrolIdle over `ScientistEnv`
  (`EqsEnv` + humanoid reads). Unit-checked (`tests/scientist.rs`). Target states and guards'
  bodies are not ported (AI.md § Ported).
- Found: scientist2 also patrols both oil rigs (static independent meshes, already in
  indnav.json): 41 of deepsea-npc32's first agent ticks are oil rig ones, and npcw1 itself has 41
  ScientistNPC2 with `NetworkPositionTick` poses in det-invokes.txt (col 7 = id, `@x,y,z` hex).
  So the server wiring does not wait on the deep sea: next, a Scientist2 brain host (attach on
  `ScientistNPC2`, mesh via `indnav::Navs::bind_at`, its own `fsm::Host` over
  `scientist::graph`, HasTarget from senses), scored on npcw1's oil rig poses; the ghost ships
  follow once events33 lands (it registers their navmeshes: don't duplicate).
- Prefab values (deepsea-npc32 `scientist-slim.jsonl`): state names `WaitForNavMesh`, `Patrol`,
  `Idle`; Patrol distanceRange 4–6, homeRadius 10, speed gait 1; agent speeds 1.7/1.7/2.8/5.5/5.5/
  5.5, accel 10, decel 2, emergency 10, angular 120, maxTurnRadius 2, baseOffset 0, canSteer
  false, canOpenDoors true, stopping 0.25, `isScientist` true; team NPCTeam_Scientist,
  timeToForgetSightings 300.
- Agent nav space (`agent/space.rs`): `IndependantNavmesh.Transform*` for `canMove` meshes
  (ghost ships), applied to the body position, look direction, `TryBindNavmesh` and
  `nextPosition` off-mesh. TODO: native `Matrix4x4.inverse` / `worldToLocalMatrix` bits; the host
  must supply the matrices each tick.
- `overrideDirectionWS` (`Agent.override_dir`): Tick's RotateTowards and MoveInternal's skip.
  TODO: `isScientist` eye-facing rotation.
- Anchor-loss rebind (`agent/bind.rs`): with `defer_rebind`, the tick's
  `EnsureAnchorValidAfterTileRebuild` → `TryBindNavmesh` stops at vanilla's point
  (`rebind_pending`); the host runs `BindNavmeshAt` at the body and `resume_tick` finishes on that
  mesh (then the no-path speed decay, `prev = next`), so the bind happens before the smoothing as
  vanilla's. Gen1 NPCs opt in (`npc/brain/agent.rs`, body moved by the sync).
- Deep sea scientist capture: `out/vectors/deepsea-npc32` (data/scenarios/deepsea-cycle.txt from
  events33; probes: FSM tick, agent tick, state enters, `TrySetPatrolDestination` — `cap` was
  ignored, 3.2 GB probe.jsonl slimmed to scientist-slim.jsonl (all patrol/idle records, first
  3000 agent / 2000 FSM ticks of scientist2, its state enters) and deleted; tap bin
  out/tap-bin/npc32; clone rust-builds/26139947-npc32). deepsea3 alone already has every ScientistNPC2's
  `NetworkPositionTick` pose in det-invokes.txt (100 scientists, f164–7599) and the patrol draws
  in det-rand.jsonl.
- Trigger opt-ins (goal 3): AutoTurret.ObjectVisible's eye `CheckSphere` (UseGlobal) →
  `check_sphere_global` (sentries and player turrets share `object_visible_from`). Next: its
  `TraceAll` (UseGlobal; a trigger hit without an entity breaks the ray).

## fix-npc55 (in progress; base origin/master 5fc3d7f2)

- Loop: `tmp-npc55/fresh.sh <name>` = build + `tmp-npc53/ours-fresh.sh out/npc55/<name> 20 +rsf.pins
  out/npc53/bootpins3.json` + `replay spawndiff out/npc53/vfresh` → `out/npc55/<name>.diff`.
- Goal 1, 2037 divesite: vanilla's spawn inside SubFill draws from the same global stream
  (JunkPile.ServerInit StartTimeout, Spawn's Invoke(KillIfOnSleepingBag, 4, 2), SpawnGroup.Awake
  LocalClock, TreeEntity.ServerInit, tree addition). Ours drew them on their own sites, and the
  initial fill skipped `junk::spawned` (install did it later, with no draws). Fix:
  `rand::with_nested(SUB_FILL)` around the fill's spawn: a draw of a site the recording lacks
  comes from the open SubFill call (recorded nested sites, e.g. loot, still replay their own).
  `junk::spawned` runs in the initial fill too (`Started` marker; install skips those).
  JunkPileWater.Spawn's water-surface y ported (`junk::spawn_position`). Result: **1025–2555**
  (9dd5c8fa). Next: 2556 pedalbike, the vehicle convar populations (pedalbike, rowboat, 2 horses,
  3 modular cars, HAB), then halloweenportalentry (2642: HalloweenDungeon → minedungeon → exit
  portal), scarecrow, 35 metal detector sources, animals.
- Guard (filtered regress, `tools/replay-at.sh f0ed5a1e`): ai7-roam, combat-kill-s3, ballista-r2,
  join-metab-alive, clocks-s5, vehicles3-deepsea, spawns-unsaved-s4, netids-spawnpins-s15 all pass
  (clocks-s5 385 state≠ as before).
- Not on the id stream: DiveSiteBuoy.ServerInit's UpdateMovement (buoy y to the wave surface;
  ours keeps the prefab's -513 m local offset).
- Vehicles: BaseVehicle in populate SIMULATED (1025–2585). ModularCar.SpawnPreassignedModules
  ported (`vehicle/modular_preset.rs`: preset roll, per-socket item + health, module entity at the
  socket, then the DecayTick draw); presets from truth vehiclemodules.json `presets` (staged:
  out/truth-stage/npc55/vehiclemodules.json, `RSF_VEHICLEMODULES_JSON`). 1025–2603.
- 2599+ is a position divergence, not the presets: from 2556 (pedalbike) every vehicle sits
  elsewhere. Draw counts per SubFill call (scratchpad steps.py: s0→s1 xorshift steps vs ours'
  pinned draws) match vanilla for calls 62–71, and PedalBikes_World's base map matches vanilla
  row for row (truth `RSF_TRUTH_BASEMAPS=1` → spawns.json `baseMapRows`/`baseMapCols`; ours
  `LOG=basemap=debug`). Ours takes the 3rd sample at node 115,97 (-48.3,-117.3); the first two hit
  placement layer 16 at y≈16.0. Vanilla's bike is at node 141,94, so vanilla rejected that
  sample too.
- Not physics: the vanilla oracle (`tools/physics-oracle.sh`, out/npc55/l16 and l16b) agrees
  bit-exact with ours on 428 placement rays over the spot and on the RadiusCheck/placement
  sphere casts. The layer-16 hit is lighthouse's `Road 0/Road Mesh`, the same on both sides, and
  vanilla has no entity within 10 m.
- Cause: call misalignment. `Draws::draw` moves on to the next recorded call when ours exhausts
  one, which hides it. Ours' per-call site pattern (8 RandChild values, then rng.rs:51 = a
  population start) shows spills: ours' call 56 population (jungle-plant-berry-blue) runs into
  call 57, and call 60's (berry-yellow) runs into 61 and 62. Each spill comes after that
  population's last spawn, so ids and positions still match until the next population. From
  then on every later population (collectable-hqm, then PedalBikes_World …) sits 2 calls late,
  and the "matching" draw counts for 62–71 were spilled tails, not the same populations.
  Correction (spill log, below): ours' spills are RidableHorse (call 55 → 56, 57) and Scarecrow
  (60 → 61, 62). Vanilla's call 53 (300 draws) is not ours' pedalbike call, so before
  PedalBikes_World vanilla opens 2 SubFill calls ours never opens. The horse spill happens to
  re-sync the later calls, which is why counts match from 62 on. Candidates for those two
  populations, in truth spawns.json order: Tugboat, v3_ores_jungle, shore_crate, ore_hqm,
  ore_hqm_jungle (ours' fill 0 or not run). Next: name each vanilla call's population, then make
  ours open those calls (or end_call past them) and stop at each call's end.
- Spill log (8c3aa2b1, `rand/draws.rs`): `Draws` takes a label (`rand::set_label(site,
  name)`; the population sets it through `SpawnRng::label`). Drawing a labelled site's call to
  its end and opening the next warns `rsf_server::rand: spill: <site> call N (<pop>) …` and
  counts `Draws::spills`. The fill logs the total ("N SubFill calls spilled").
- Portal dungeon (`spawn_group/dungeon_fresh.rs`, HalloweenDungeon in SIMULATED): ServerInit's
  timeAlive draw → TryFindFreeNetworkGroup (`VisibilityGrid::dungeon_cells`) → minedungeon at
  (-292,1025,-292) as vanilla → seed draw → generate (cells, cell groups awake, colliders, the
  `SpawnGroups::dungeons` record so InitSpawnGroups runs at +1 s) → exit portal at the entrance
  cell's exitPointHack (matches vanilla's -292,1025,-328) → cells' nested entities
  (hobobarrel_static_alwayson). `children::spawn_for` skips both types. The barrels sit in other
  cells than vanilla's because the seed comes from the misaligned stream above. Truth:
  SpawnGroupDump cell `entities`/`exitPoint`, dungeon `prefab`/`exitPortalPrefab`/`cellPrefabs`
  (staged out/truth-stage/npc55b/spawngroups.1000.12345.json). TODO: mapOffset, portal links,
  Update lifetime, CheckBlocked.
- HAB.Population (HotAirBalloon) is still skipped (not in SIMULATED); vanilla runs it.
- Resolved (fix-npc55b, 2c42fed0): vanilla's calls 53/54 are Motorbikes_/PedalBikes_Monuments
  (ConvarControlledSpawnPointPopulation, ahead of PedalBikes_World in convarPopulations). Ours
  dropped that type (`is_density`); it now runs SubFill with `spawn_point_override` rejecting each
  sample (no BaseSpawnPoint modelled; TODO the points). Call→pop map: `LOG=info,subfill=debug`
  "open … call N for <pop>". Per-call steps, ours vs vanilla: scratchpad `oursteps.py` /
  `steps.py` (vfresh); ours from first s0 to last s1 of `site == SubFill` pins.
- decayVariance: `privilege::decay::draw_variance` drew only under lockstep (`Shared`), but a
  fresh fill spawns cars whose engine/fuel storages draw it inside vanilla's SubFill call. Now
  also while `rand::nested_open`. Call 58 = vanilla's 91 steps; car 2599 placed as vanilla.
  Ids 1025–2620 match. Calls still short of vanilla: 0 (1102/1106), 55 (16/17).
- **Whole fresh boot matches vanilla: ids 1025–3486** (f-1). Loop now: `PINS=out/npc55/bootpins4.json
  LOG=info RSF_VEHICLEMODULES_JSON=out/truth-stage/npc55/vehiclemodules.json tmp-npc55/fresh.sh <name>
  +rsf.truth out/truth-stage/npc55-full`. bootpins4 = `replay bootpins out/npc53/vfresh … NPCPlayer.EquipLoadout,
  BasePlayer.StartHealth,DensitySpawnPopulation.SubFill,LootContainer.SpawnLoot,LootContainer.PopulateLoot,
  LootSpawn.SpawnIntoContainer,SpawnGroup.SpawnInitial`. Steps, in order:
  - 2621 runtime prefab id: 2module_car_spawned's baked prefabID is car_chassis_2module's.
    Truth entities.json `loadedPrefabID`/`loadedName`; the installed io13 dump works (the reader
    ignores equal ids). PrefabDump now emits them only when ids differ; don't install npc55e (truth-bin
    predates io13's baseRate inlining). Restage from merged master at the next truth boot. `Prefabs::runtime_id` is the one
    mapping; `create_prefab_with` sets the runtime id and adds `PrefabTemplate(path id)`;
    children/presets/conditionals key by `entity::spawn::template_id`. Wire, save, attributes: runtime id.
  - HAB + rail: `ConvarControlledSpawnPopulationRail` joins `is_density`; it and the spawn-point type
    `rejecting_override()` (each sample returned; TODO points/sidings). HotAirBalloon, SnakeHazard in FILL_ONLY.
  - Spawn groups on a fresh boot register in truth `$handlerIndex` order (map order), a loaded save in key
    order (`spawn_group/tick.rs` install). Each group's InitialSpawn opens a `SpawnGroup.SpawnInitial`
    call with nested draws.
  - Loot spans: a call is recorded only if its span drew, so `rand::with_span` (lazy: `Draws::pending`,
    opened at the span's first draw) wraps PopulateLoot and each SpawnIntoContainer; `calls::nested()`
    opens the outer's next call when none is live. Eager opening moved the divergence earlier.
  - NPCSpawners wait in InitialSpawn on a fresh boot (`deep_sea_nav::DefaultNavBuilding` while the
    initial walk runs), as vanilla's default navmesh isn't built yet.
  - `determinism/important.rs`: CreateImportantEntities in vanilla's order; the deep-sea manager's
    ServerInit spawns the portals (an explicit portal spawn duplicated them).
- Post-boot needs lockstep on vanilla's 1/32 grid (`+rsf.lockstep 0.03125`; free-clock ids after 3474
  match by count only). Lockstep's fresh install now runs install_free's `start::boot_world`, then the
  start-frame reseed: boot matches through 3486 under lockstep too. `with_span` and `nested()`'s
  open-next are gated on `boots_fresh` (they leaked into windows: batch 89, 7 entries worse).
- Measured (tap InvokeRegLog now logs pre-start adds `@frameCount`, ApplyAdds dues `A`, and
  InvokeOrder's normalized list `N`; out/npc55/vfresh3): boot adds all land at Time.time 0 (det
  timeScale 0), and InvokeOrder re-dues every repeat at `Phase(site) × repeat`. Vending Refill at
  f1/f30 came from the site string: vanilla's `Where` is the GameObject hierarchy, and a map
  entity's GameObject keeps its scene name (`/Shopkeeper_VM_Invis (4)`, all 399 differ from
  `/`+prefab path). Truth mapspawn.json `goPath` (+ `vendingOrders` where a monument's machine
  overrides the prefab's: fishing village's Fishing_Village / BoatVendor) → `map_spawn::SceneFields`;
  `start::boot_invokes` uses the goPath, `vending_defs::of` the orders. Staged
  out/truth-stage/npc55g (mapspawn + entities, merged-master truth-bin). Invoke dues: scratchpad
  invcmp.py (vanilla N lines vs ours `LOG=lockstep=debug` "start invoke"): 111 shared, all equal.
- Lockstep fresh now matches through 3544 (vending refills/installs, fishing rod/paddle held
  entities, the tunnel dwellers' LateSpawn at f32).
- 3545 fixed (now through 4064, `+rsf.detfill out/npc55/vfresh4`, census det boot on the npc55
  clone): f32's group order. A pile's/dwelling's groups (`Live::owner`) key their SpawnInitial as
  tools/tap does: place `/<prefab path>/<group path>@<world pos>`, id = owner's net id, and
  JunkpileNPCSpawner's method is `NPCSpawner.SpawnInitial`. The census logs those one-shots with
  id 0, so `census::log_lines` keys them by `place_id(place)` and ours' sender carries the same
  (`census::CensusId`); `visit_order` then runs each in its own vanilla slot (vanilla's swap-removes
  had moved divesite_f's sharks ahead of the dungeon).
- 4065 fixed (now through 4330, f128): `rand::range_int(_as)`/`unpinned_range_int` with min == max
  return min without a draw, as Unity's RandomRangeInt. Census evidence (out/npc55/vfresh4 f32;
  call order from the SpawnInitial probe out/npc55/vfresh5 + out/npc55/probes-pilegroups.toml):
  the Range(2,2) group (module_900x900_1way_ladder DwellingSpawner, min 2 max 1) runs between
  Spawn slots 39 and 40, and slot 39's s1 is slot 40's s0 with no record between. vanilla 81 f32
  count draws = 71 calls − the waiting station Spawner − that group + 12 dungeon groups.
  Guard 16/16 unchanged; randdiff A/B (master d6a76004 vs this) identical on ai7-roam,
  combat-kill-s3, deaths3-prevlives-s3.
- The f128 rhib was past the vanilla reference's window (out/npc53/vfresh logs spawns to f40).
  New reference: out/npc55/vfresh6 (640 frames, census; `VREF=out/npc55/vfresh6 tmp-npc55/fresh.sh`,
  `+rsf.detfill out/npc55/vfresh6`). Two fixes, then no divergence over all 640 frames (3683 takes):
  - The rhib came from an oilrig puzzle reset at f128: ElectricGenerator.ServerInit queues
    ForcePuzzleReset only when `!enableSaving` (PostServerLoad always), so a fresh boot's start
    list skips it for saved generators (`start::boot_invokes`).
  - f320's 29 NPCSpawner.LateSpawn ran in ours' queue order: they log id 0 like SpawnInitial, so
    they're place-keyed too (`census::PLACE_KEYED`), and `deep_sea_nav::invoke_late_spawn`'s sender
    carries `spawn_group::census_id`.
- Kills 4/4 (2665, 2659, 2667 by KillIfNoSources at vanilla f28/f35/f36): a fresh boot has no
  InvokeHandler during the fill, so every invoke queued there went nowhere. `determinism::boot_queue`
  holds them from `boot_world` until `start_invokes`, which carries every one TABLE lacks, keyed
  by `determinism::place::entity_place` (scene name / `#id` / prefab path, as boot_invokes). The
  70 MetalDetectorSource dues already equalled vanilla's (det-invokereg, out/npc55/vfresh7 with
  the MetalDetectorSource sites): SubFill's nested pin supplies the draws. Now in the start list
  as vanilla's (mds5 vs vfresh6 det-invokes frame 0): JunkPile.TimeOut/KillIfOnSleepingBag ×33
  (actions unported: no-ops), NPCPlayer.EquipTest/ServerThink_Internal ×5 (the map NPCs and a
  scarecrow; before, they never thought under lockstep).
- Repeats queued after `install_start_invokes` (`initial_spawn`, `create_important_entities`)
  now join the list at phase × repeat (`boot_queue::phase_queued_repeats`); one-shots stay
  queued (the start frame's ApplyAdds at 0 gives `initial`, LateSpawn's as matched). TrainCar
  UpdateClients/DecayTick ×2 now in the list with vanilla's dues (mds7). TABLE's
  BasePlayer.OfflineMetabolism skipped on a fresh boot (StartSleeping's; vanilla's fresh list
  has none, DelayedSleepEnd ×4 kept).
- fix-npc55c gate: fresh mds14 3683/3683 takes, kills 4/4, no divergence; guard
  (`tmp-npc55/guard.sh <replay> <tag>`, 16 entries) 16/16, differ counts equal master's; server
  vectors 0 fail. SwimmingNPC vectors: data/vectors/server/swimming-npc (ServerInit 8, WaterClamp
  24; capture line in data/scenarios/swimming-npc.txt).
- fix-npc55d, navmesh snap: `animal::brain::boot_pose::snap_fresh` (after `initial_fill`, before
  `install_start_invokes` takes the rows) moves live Gen2 animals onto their bound agent pose.
  AI loop: append `+rsf.ai data/ai/prefabs-26139947.jsonl +rsf.navmesh out/npc55/vnav1/boot.navmesh
  +rsf.rustnative /srv/agents/work/rust-builds/26139947/RustDedicated_Data/Plugins/libRustNative.so
  +rsf.ai.live 1` (and `+rsf.npc.live 1` for NPC brains). vnav1/boot.navmesh = vanilla's det-boot
  navmesh (`OUT=out/npc55/vnav1 FRAMES=4 RSF_DET_NAVCACHE=save tools/locked.sh vanilla
  tmp-npc55/vanilla-det-fresh.sh`): all 7 animal rows bit-exact (mds19, both 312); out/nav's map
  navmesh (another boot) only 2 of 7. Boot stays 3683/3683 with AI on.
- Next: scarecrow 2648. With `+rsf.npc.live 1` ours' OnEnable snaps it to y 15.171 (0x4172bc7c),
  vanilla 15.116 (0x4171dc43), already in vanilla's spawn record: vanilla's OnEnable sampled the
  navmesh as it stood at SpawnGroup time, vnav1 is the start frame's (after the boot rebuilds).
- Start list (fix-npc55c; mds12 vs vfresh6 frame 0, scratchpad `startcmp.py` keys by (method,
  place), `startrows.py <log> <det-invokes> <method>` lists one method's unmatched rows):
  - Fixed: ItemPickups' place is `/<shortname> (world)` (WorldItem.InitializeItem renames the
    GameObject; `place::entity_place`). Jellyfish/sea turtle y: SwimmingNPC.ServerInit's WaterClamp
    (`animal::swimming`; vanilla's spawn record is already clamped, +0.2 over ours' raw sample).
  - Not gaps: PuzzleReset.ResetTick 24, SpawnGroup.SpawnInitial 27, NPCSpawner.SpawnInitial 8
    equal vanilla's counts; the old compare keyed them by id (vanilla logs owner 0).
  - Bears/boars/polar bear (spawn record = ours bit-exact; start row moved ≤0.2 m y, ≤3 mm xz) and
    scarecrow 2648 (spawn record already moved, OnEnable): vanilla's navmesh snap
    (RustNavMeshAgent OnEnable / TryBindNavmesh + TrySyncWorldPosWithNavPos before the start).
    The fresh loop runs without `+rsf.ai`/`rsf.navmesh` (no `ai: … animal classes` line), so
    ours has no navmesh to snap to. Next: the fresh loop with the AI navmesh, then sync each
    Gen2 animal to its bound nav pose before `phase_queued_repeats`.
  - Vehicles: compare artefact. Ours logs the key's `#id` place, det-invokes logs Where (prefab
    path), so they show as only-vanilla and only-ours; their dues matched (mds7).
  - LootContainer.SpawnLoot ×156: moved onto the InvokeHandler in fix-npc56 (below).
    Architecture item: `entity::invoke` (entity/invoke.rs, its own one-shot and repeat clock,
    ~30 `Invoke` variants) has 41 `invoke::schedule` sites in 25 files; each moved variant needs
    an InvokeHandler action, its start-list place/key, and the boot carry. One family per push,
    the gate as measurement over the whole regress set (every window's invoke order moves).
- fix-npc56, loot refresh clock (`loot/refresh_clock.rs`): under lockstep `Invoke(c.action,
  length)` is a handler one-shot (repeat −1, LateUpdate slot); the `Invoke::SpawnLoot(Countdown)`
  entry stays as the countdown record (`refresh::running`, save, GetLootCountdownTimeRemaining)
  parked at ∞, ended when the handler runs it. Countdowns ours' clock holds at
  `install_start_invokes` (fresh fill, loaded saves) become start-list rows (`take_start_rows`,
  due = at − now); spawn-group containers queue and land at the start frame's ApplyAdds.
  `Countdown.action` names the method, so io13's RespawnableLootFridge
  (`RespawnableLootFridge.OnLootRefreshElapsed`) reuses it with its own route in
  `entity::invoke_actions` / `schedule::invokes`. `boot_queue` now logs the queued one-shots as
  `start invoke` lines too, so `startcmp.py` sees them.
  Fresh lc2 vs vfresh6: 3683/3683 takes, kills 4/4, no divergence; start list both 328 → 458,
  due≠ 0. SpawnLoot 156/156 rows present with vanilla's dues; 154 keyed-matched, 2 differ in place
  by 1 ulp of the container's pose (loot-barrel-1 z 41ae2dd3/d4, crate_normal_2 x
  4231851d/1e): spawn pose, not the clock. NPCSpawner.LateSpawn ×29 still only-vanilla with the
  queued one-shots logged: next look.
- Only-vanilla triage (fresh lc3; ours spawns every sender, counts equal vanilla's):
  NPCSpawner.LateSpawn ×29 was a log gap (group senders lack Networkable; `spawn_group::
  sender_site`), now 29/29. Vehicle NetworkPositionTick ×9 and TrainSignal.RefreshLightState ×10
  → vehicles47; IOEntity.MarkDirtyForceUpdateOutputs ×21 → io13; animal/scarecrow NPT ×9 =
  no AI snap in this loop (fix-npc55d). Remaining mine: MonumentBlocker HealthSync →
  SendPackedSyncVarQueue ×17 (+ DeepSeaManager 1; ours' sync_vars is on `entity::invoke`).
- fix-npc57: `MonumentBlocker.DecayTick` TABLE row (60/60/0, cadence only; grace timer on
  recorded ticks). lc4: 17/17, start list 487 → 504.
- fix-npc58: `WorldItem.SendItemUpdate` on the handler (`entity::invoke_lockstep`: the handled
  kinds and the shared start-list carry, loot's included); fresh pickups queue it under lockstep
  without players. lc5: 10/10, start list 532 (master's vehicle rows included), due≠ 0. Guard
  16/16 identical to fix-npc57's binary; fixgate ok.
- fix-npc59: `monument_blocker.rs` (ServerInit `HealthSync = health` from `Resource.health`:
  MonumentBlocker is a StagedResourceEntity, not a combat entity); `sync_vars::queue` →
  `invoke_lockstep::send_sync_vars` (handler one-shot 0.0333 under lockstep). A fresh
  DeepSeaManager's record had no syncVars, so SetTimeToNextOpening (and ServerTick's countdown)
  dropped silently on fresh worlds: its 12 bytes now start at 0. Vectors
  data/vectors/server/monument-blocker 2/2. lc7: 18/18, start list 550, due≠ 0. Guard 16/16
  identical to master. Every blocker prefab has CanDecay true (entities.json), so the DecayTick
  TABLE row needs no per-prefab check.
- fix-npc60, entity::invoke families onto the handler, one commit each (`invoke_lockstep::{invoke,
  cancel, pending}`; `method()` maps a kind to its vanilla method): UpdatedVisibleHolsteredItems,
  UpdateNetworkStage (keeps_first kept: vanilla's OnHealthChanged has no IsInvoking guard),
  IdleDestroy, Kill (now `Kill(&'static str)`, names in `invoke_lockstep::kill`; pins' unknown
  `Kill("")` stays on ours' clock). No fresh-boot rows move (start list 550): ours skips a
  player's first holdables snapshot, so vanilla's 3 boot UpdatedVisibleHolsteredItems rows stay
  only-vanilla. Guard 16/16 identical to master for each step.
- fix-npc61: `loadout::give_item` → `holster::on_given_before_watch` queues
  UpdatedVisibleHolsteredItems per given holdable (OnItemAddedOrRemoved; watch_holdables still
  only records a first snapshot). lc9: both MissionProvider_Fishing rows match at 0.1; the
  scarecrow's differs only in place y (its start-y divergence). Hackable crates: RefreshDecay
  honours `shouldDecay` (false for the Oilrig and GhostShip prefabs, `BaseFields.hackable_no_decay`);
  ours killed those crates at 7200 s. lc10: start list 571 of 673, the 2 ours-only oil-rig
  DelayedDestroy rows gone. Guard 16/16 identical to master. Not ported yet:
  OnItemAddedOrRemoved's DisplaySash for a loadout's hostile item (own measured commit).
- fix-npc62: Invoke::KillMessage (sleeper death), RemoveCorpse, DropRemoveMe onto the handler,
  one commit each; `kill::KILL_MESSAGE` is `BaseNetworkable.KillMessage` (vanilla's declaring type).
  Measured with `data/scenarios/removal-timers.txt`: vanilla det `out/npc55/vrt1`
  (det-invokereg.txt 'A' rows) vs ours `out/npc55/rt1` (`rsf_server::invoke=trace` "invoke add"):
  all 6 rows equal in method, sender, due, add order (RemoveMe 9601/31; RemoveCorpse 302/602;
  KillMessage 2 ×2). Regress doesn't install the handler, so the guard (16/16 = master) only
  covers the off-handler path. `vehicle/engine/train_car.rs` KillMessage sites: vehicles47's.
- Resolved: rt1's scientist loadout (mp5 where vanilla had lr300 3498) was the A/B, not ours:
  bootpins4 came from a scenario-less boot, and EquipLoadout pins are keyed by call index. Pin a
  scenario A/B from its own vanilla run (`replay bootpins out/npc55/<vrun> …`); rt3 then matches
  ids through f319 (lr300 3498, corpses 4358/4362).
- fix-npc63 (stacked on npc62): `rsf.hit … [gather]` sets CanGather (tap + ours; TreeEntity's
  bonus game needs it). StopBonusGame, RespawnBonus onto the handler, one commit each. A/B
  `data/scenarios/gather-timers.txt` (vanilla `out/npc55/vgt2`, ours `out/npc55/gt2`, pins
  `bootpins-gt2.json`): f256 RespawnBonus 3493 due 8.25, StopBonusGame 3494 due 68, same order.
  Seen in vgt2, not ported: the TreeMarker's `BaseNetworkable.SendGlobalNetworkUpdate` one-shot.
- fix-npc64 (stacked on npc63): SetFullySpun, StopMainTrigger onto the handler (names in
  `autoturret::spin`). A/B `data/scenarios/turret-weapons.txt` (vanilla `out/npc55/vtw1`, ours
  `out/npc55/tw1`, pins `bootpins-tw1.json`): all 12 rows equal (SetFullySpun 5.84375/7.4375/9.03125,
  StopMainTrigger ×9 6.0475…7.64125). Next on fix-npc65: the bow's per-hit closures
  (`<>c__DisplayClass97_1.<ServerUse>b__0`, +0.246; needs a per-add instance key) and a
  held-minigun scenario for SpinConditionLoss (a turret's gun never runs it).
- fix-npc65: **scenario::frame moved post-ServerMgr.Update** (after `autoturret::update`,
  `deployable::sam::update`), where the tap's `Scenario.Frame` runs (TapMod `ServerMgr.Update`
  postfix). Det scenario A/Bs taken before it may shift by that phase. It fixes the 4378 kill:
  ours' crossbow turret ammo job saw the f60 give and reloaded; vanilla's ran first (totalAmmo 0,
  never fires). tw8: takes 3777/3777, kills 10/10, no divergence (was 3789, 13). rt8/gt8: rows
  unchanged.
- fix-npc66 (stacked on npc65): `invoke_handler::Key.seq`. Named methods use `Key::named` (seq 0);
  `invoke_closure` gives each closure add its own key, as vanilla's per-delegate InvokeAction
  equality does. The turret gun's delayed ProcessHit (`autoturret::fire::PROCESS_HIT`) uses it.
  A/B `data/scenarios/turret-closures.txt` (vtc3/tc3): its ladder lane puts 2 closures in flight
  per shot, and 65 rows are equal in gun and order. `data/scenarios/spin-condition.txt`
  (vsc1/sc1): the held minigun's UpdateConditionLoss is on the handler, rows 1.5/8.125 equal.
  A turret's fire interval (~0.41 s) exceeds its flight (~0.25 s): two in flight only via
  a non-blocking obstacle (ladder, twig) more than 20.4 m out.
- fix-npc67 (stacked on npc66): a loaded dungeon regenerates its grid from the saved
  `proceduralDungeon.seed` (`dungeon_fresh::post_server_load`, run at the end of
  `spawn_group::load`; the seed is read from `Restored`, with no new resource or component, see
  the bevy-order gotcha). Truth's cells only stand in when a dungeon has no seed. Before, ours
  used the truth boot's cells (seed 11422336; m2's is 7382075). Supply-timers A/B on m2
  (vanilla rf-ev36m/out/ev1/vsup2, pins out/npc55/pins-vsup2.json, ours out/npc55/sg3,
  scenario copy out/npc55/supply-timers.txt):
  - The dungeon spawns are 7 scarecrow_dungeon + 2 at vanilla's positions (were 5 + 2 others).
  - Every underground prefab count at f30-34 equals vanilla's, tunnel dwellers 11/11.
  - The tunnel-loot draw shift was this: groups 85/57/36 always spawned (generic points don't
    log), their draws were offset by the dungeon's.
  - Open: the boot id gap. The first divergence is f-1 burlap.gloves
    (PlayerInventoryProperties.GiveToPlayer during load), ours 3594 vs vanilla 3549. Takes
    1359/2350, kills 50/55. Tools: `tmp-npc55/under.py` (underground diff),
    `tmp-npc55/idgap.py`.
- Next (main, entity/): port
  `transform.hasChanged` as a component set on every transform write and cleared in
  BaseEntity.NetworkPositionTick (BaseEntity.cs:3116; also WaterVolume.UpdateCachedTransform
  :212, MagnetSnap.FixedUpdate :18). It replaces the position-compare gotcha in
  entity/position_tick_vector.rs; check the regress position-send counts. When next in nav code:
  register static `Rust.Ai.Gen2.Nav.RustNavDoorGates.gatesEnabled` (vanilla's value) as a vector
  Static; BaseEntity.BroadcastEntityMessage vectors skip on it (events1). Then weapons/, liquid/,
  base/building/entity/item_physics/, farming ProcessResources (main's split). Relayed by main: vehicle/ → vehicles47, events/ + spawn_group/ →
  events1, deployable Deployable(...) → deploy1.
- Queued (from io13): `determinism::place` child-hierarchy keys. The microphone stand's IO child is
  keyed `/microphonestand.deployed.static (1)/…` in vanilla; ours doesn't prefix the parent scene GO.
  Measure what else moves before changing the key scheme.
- Vanilla boot navmesh by default (asked by main): not recommended. vnav1 moves only the fresh
  loop's 7 Gen2 animal start rows (304 → 312) and the scarecrow's snap source; it is one boot's
  artifact (seed/build/boot-time tiles), and replays keep out/nav. Which regress entries it would
  move: not measured; the window replays load saves and don't run `snap_fresh`, so expected none.
  - Unported only-vanilla rows: IOEntity.MarkDirtyForceUpdateOutputs ×21,
    SendPackedSyncVarQueue ×18, MonumentBlocker.DecayTick ×17, WorldItem.SendItemUpdate ×10, ….
- MetalDetectorSource vectors: data/vector-probes/metal-detector.toml (hand-written; probes-gen
  misses the auto-property fields `<SpawnRadius>k__BackingField`/`<SpawnLocations>k__BackingField`,
  which its packet reads only through the getters), scenario data/scenarios/metal-detector.txt,
  data/vectors/server/metal-detector/ (ServerInit ×2, SpawnSources ×3: 3 spots, killed, re-run).
  All 5 pass (harness4's bench colliders: spots bit-exact; harness5: the kill pairs), none known. fix-harness5's probes-gen now covers the backing
  fields; its generated server/metal-detector.toml lacks SpawnSources `invokes = true` (the kept
  Timeout), so the hand file stays until that's merged into it.
- Truth: npc55g installed in out/truth/26139947 (batch 99); no overlay needed (installed run = same).
- SubFill calls still short of vanilla (ids unaffected): 0 (1102/1106), 55 (16/17), 60 (21/22), 62 (34/35).
- Next divergence, post-boot f30: vanilla 3487 fishing_rod.entity, then f32 paddle/fishing_rod
  3491/3500 (ItemModEntity.OnItemCreated). Vanilla's dwellers (NPCSpawner LateSpawn) come at f32,
  ours at f240/241.

## fix-npc54 (not gated; ungated push; base fix-npc53, origin/master 881f30de merged)

- Goal 0 (npc53's wave, 6 save-loading windows worse): `range_after_recorded`'s cursor
  advance. `replay randdiff` master vs npc53 parted in all 6 at the first loot pin after a
  StartLootRefreshCountdown cursor draw; vanilla's next call starts at the old cursor (deepsea
  SpawnIntoContainer call 19), so vanilla drew nothing there. Fix: advance only inside an open
  SubFill call (`Draws::advance_within_live`; "any open call" failed: stale unfinished calls of
  other sites hold every later state). The 6 back to master's exact scores; not io11-specific.
- 1: ore pick = weights. Vanilla probe (`tmp-npc54/ore.toml`, out/npc54/vprobe) `ores`
  numToSpawn [9,18,9]: stone-ore `PrefabParameters.Count` 2; ours had all 1. Truth spawns.json
  now carries `prefabWeights` (WorldDataDump); staged out/truth-stage/npc54/spawns.json (main
  installs it after the pin). With it (`+rsf.truth out/truth-stage/npc54-full`) the fresh boot
  matches **1025–2036**; next: id 2037 divesite_d out of order (ours 2045). Windows unchanged
  (fills are pinned): 8 entries equal with the staged truth.
- 2: mic stand order is PhysX's pruner traversal (not computable); measured into
  `data/fresh/mic-chains.toml` from det-end.sav (`replay sav near … --prefab speaker` `out=`).
  The truth boot (not key-ordered) has another order, so mapspawn.json's speaker wires don't
  apply. Chain now equals vanilla. The 7 speaker wires link since io11's typeChain fallback
  (06cbbfb5): 157/166.
- 3: ElevatorStatic ported for fresh shafts (`deployable/elevator/statics.rs`): CallElevator via
  ownerElevator, floor positions from floorPositions, OpenDoorsAtFloor, OnMoveBegin/ClearBusy,
  the 10 s Reserved3 pulse. Not exercised against vanilla (no player on a fresh boot; a repro at
  a monument shaft would). Loaded saves: PostServerLoad's UpdateFloorPositions is a TODO, they
  keep the old path.
- 4: `spawn_group::dungeon_grid::generate(baseseed, 6)` = GenerateGrid, test against a truth
  layout (SpawnGroupDump now writes baseseed/gridResolution/gridSpacing/cell prefab; staged
  out/truth-stage/npc54-sg). Open: fresh ServerInit's seed is `Random.Range(0, 12345567)` (pin
  site `ProceduralDynamicDungeon.ServerInit`), the cells → DungeonCells/colliders, the cells'
  spawn groups for a new layout (truth lists groups by the truth boot's positions: dump
  per-cell-prefab group offsets), `Invoke(InitSpawnGroups, 1f)` (vanilla's scarecrow_dungeon at f32).
- Tools: randdiff named Goal 0's cause directly; `replay probes` read numToSpawn arrays;
  `replay sav near` gave the chain. Missing: `regress run` prunes per entry to 3 runs, so A/B dirs
  need copying out; a scratch dir under the shared scratchpad vanished mid-session.

## fix-npc53 (not gated; ungated push; base origin/master a65ca729)

- Reference: vanilla det fresh boot with boot rand sites `out/npc53/vfresh`
  (`tmp-npc53/vanilla-det-fresh.sh`; its spawn stream equals npc51's vfresh). Pins:
  `replay bootpins out/npc53/vfresh out/npc53/bootpins3.json NPCPlayer.EquipLoadout,BasePlayer.StartHealth,DensitySpawnPopulation.SubFill,LootContainer.SpawnLoot,LootContainer.PopulateLoot,LootSpawn.SpawnIntoContainer`;
  ours `tmp-npc53/ours-fresh.sh out/npc53/ours7 20 +rsf.pins out/npc53/bootpins3.json`.
  NPCS.md § Fresh boot.
- Goal 1: the kit was right. Vanilla's EquipLoadout pick (2 sets) differed from ours'
  (unpinned boot draws). With boot pins, ids 1025–1514 match. Pinning the fill (SubFill draws
  through `populate::rng`, `range_after_recorded` now advances the cursor) gets **1025–1630**.
  Next divergence: id 1631, an ore population's TryTakeRandomPrefab pick (vanilla stone-ore,
  ours metal-ore, same position; positions keep matching after it). Probe
  `DensitySpawnPopulation.TryTakeRandomPrefab` with `numToSpawn`/`sumToSpawn` on both sides.
- Goal 2: map shopkeepers did go through `npc::spawn::spawned`; the network form (`Restored`)
  kept the prefab's 10000. `spawned` now mirrors it (`set_health`). The randlog shows ours'
  StartHealth draws at vanilla's states. mapspawn.json's health comes from truth's non-det boot,
  so cmpstate still lists 4 health diffs; det's own values aren't readable from `replay sav`.
- Goal 3: Recycler Reserved11 fixed (`io::grid::recycler_required_stage` reads
  powergridstages.json before the grid installs). DoorManipulator: vanilla probe
  (`out/npc53/vprobe`, `tmp-npc53/doorman.toml`) shows Init at IOEntity.Spawn with
  `targetDoor` already set from the scene, no FindDoor and no SetTargetDoor, so no On. Ours
  presets `target_door` for `SceneSpawned` map entities (`io::door::scene_target_door`, the
  door FindDoor finds). +rsf.trace FindDoor: 25/25 equal vanilla's targetDoor ids. No flag diffs left.
- Goal 4: ElevatorStatic is an IO node now (`of_type("ElevatorStatic")` → `Kind::Elevator
  { is_static }`, passthrough = Reserved3). 150/166 scene wires link. Its CallElevator is a TODO
  (`deployable::elevator::call_elevator` returns for statics). Mic stand chain ported
  (`io::map_wires::chain_speakers`), but the order differs. Vanilla (same in 2 boots):
  1506→1496→1497→1498→1494→1495→1499→1501→1500 (PhysX overlap order). Ours: 1506→1494…1501 (id
  order). The 7 speaker scene wires still don't link in `wire_map` (cause not found); the chain
  overwrites all of them, so the final wiring differs only in order.
- Goal 5 not started.
- Guard: all 5 pass, unchanged from npc52 (clocks-s5 385 state≠).

## fix-npc52 (not gated; ungated push; base origin/master 2c152874)

- Goal 1, spawn order, done. The fresh fill moved out of `Sim::new`: `populate::initial_fill`
  runs after `map_spawn::spawn_fresh` in `install_free` (and in lockstep `install` for a fresh
  world). Population children now spawn at Spawn (`fill::place(…, true)`). CreateImportantEntities
  (`start::create_important_entities`: net_global, then the powergrid manager and powerlines) runs
  after InitialSpawn on a fresh world (`start::boots_fresh`); `Sim::new` still makes them otherwise.
- Verified: vanilla det fresh boot `out/npc51/vfresh` vs ours `tmp-npc52/ours-fresh.sh` →
  `out/npc52/ours3` with `replay spawndiff`. Ids 1025–1468 now match (444 takes; before this branch
  ours' map ids started at 2120). The first divergence is at 1469: the bandit shopkeeper's
  `PlayerInventoryProperties.GiveToPlayer` gives 5 kit items in vanilla (shirt.collared, pants,
  shoes.boots, burlap.gloves, mask.bandana) and 4 in ours (no burlap.gloves). After that ours runs
  2 ids behind until PostMapEntitySpawn. Also: the boat_shopkeeper takes an id in ours where
  vanilla has a kit item. The population fill then diverges on RNG (drift +3…+26 from 1515).
- PostMapEntitySpawn (`entity/map_post.rs`; part of goal 3): ElevatorStatic gets its floors
  (`update_floor_positions`, ElevatorStatics straight below a top floor, bottom first) and the top
  floor's lift (3 lifts, same positions as vanilla). ElevatorStatic's template child is no longer
  spawned at ServerInit (`children::spawn_for`). The static MicrophoneStand's IO child spawns at
  stand + (0, 0.02, 0), parented on the stand. Order matches vanilla: 3 lifts then the mic IO (ours
  1501–1504, vanilla 1503–1506).
- Goal 2 (post-spawn flags/health), partly done. Tool: scratch `cmpstate.sh` (mapspawn.json vs
  ours' `+rsf.watch` frame 1, joined by prefab + position; `replay watch --field
  baseEntity.flags,baseCombat.health`). Fixed (`entity/init_flags.rs`): CardReader access level
  (scene `accessLevel` is only in mapspawn's flags: `scene_access_level`, also sets the save's
  `accessLevel`), NPCAutoTurret On|Reserved1, ElevatorStatic Reserved8|Reserved1=StaticTop,
  InvisibleVendingMachine Reserved11 (`attach_shopkeepers`, NPCShopKeeper.PostInitShared).
  ElevatorStatic and MicrophoneStand joined `events::RAW_FIELD_TYPES`, so their prefab fields are
  readable. Still open:
  - DoorManipulator: vanilla 0 (also at det-end), ours On. Vanilla's `FindDoor` (Vis 1 m, layer
    2097152) finds no door for the 25 map manipulators. Probe `DoorManipulator.FindDoor` with
    callees on a vanilla fresh boot before changing ours' `io::door::find_door`.
  - Recycler (static, Green): vanilla Reserved11, ours 0. `io::grid_queue::server_init` returns
    before `recycler_refresh` when the prefab has no `recycler_type` (truth has "Green" as a
    string) or the target check fails. `+rsf.trace` `Recycler.Server_RefreshPowergridState`.
  - Shopkeeper health: vanilla Random.Range(50, 60) (BasePlayer.StartHealth; HumanNPC/Scarecrow/
    BasePet override it). Ported in `npc::spawn::start_health`, but map shopkeepers don't go
    through `npc::spawn::spawned` (ours still 10000): find their Combat insert.
  - OilSwitchBroadcast health 0 vs none (no Combat in ours).
- Goal 3 (IO): ConnectedSpeaker already has a node (`Kind::Plain`). Its 7 scene wires stay
  unlinked, and so do the 14 ElevatorStatic ones (no `of_type` kind) and the 2 TimerSwitch →
  alarmsound ones: 143/166. The mic stand's speaker chain (`MicrophoneStand.PostMapEntitySpawn`:
  OverlapSphere 128 m, each speaker's nearest stand, mic IO → speakers in overlap order) is not
  ported. To read vanilla's actual chain, `replay sav near <det-end.sav> 498 -394 130 --prefab
  speaker` now prints `out=[id:slot…]`. ElevatorStatic node: `Kind::Elevator` with 2 inputs,
  passthrough = Reserved3, and CallElevator through the top floor's `floorPositions`. Not done.
- Goal 4 (fresh minedungeon) not started.
- Guard (filtered regress): all 5 pass. ai7-roam, combat-kill-s3, ballista-r2 and
  join-metab-alive are unchanged. clocks-s5 is better by one (state≠ 385 vs 386; not
  `--update`d). Harness worlds (no spawn populations in Content) still make net_global in
  `Sim::new`: the tests' fixed player ids rely on it.

## fix-npc51 (not gated; ungated push; base origin/master a4b53a94)

- Fresh-world map entities (npc50 gap 1) ported: `entity::map_spawn::spawn_fresh` from
  `install_free` (fresh only, before junk/invokes/spawn tick), data = new truth `mapspawn.json`
  (tools/truth `MapSpawnDump`: SpawnMapEntities prefix/postfix; per entity prefab/pose/scale/
  `kept`/`skip`, post-spawn uid/flags/health, scene IO wires by map key; `spawned` = every uid the
  call took). `truth-run.sh MAP=` = fresh boot from the cached .map. Staged
  `out/truth-stage/npc51/mapspawn.json` (1000/12345): install into `out/truth/26139947/` at merge;
  without it ours logs `fresh map entities off` and behaves as before.
- Verified (vanilla det-mode fresh boot `tmp-npc51/vanilla-det-fresh.sh` → `out/npc51/vfresh`,
  ours `tmp-npc51/ours-fresh.sh` → `out/npc51/ours-fresh`, `replay spawndiff` + jq on
  det-spawns): all 399 spawn on both sides, same prefabs and f32 positions, same relative order
  (vanilla's = the dump's key order); bandit_shopkeeper, boat_shopkeeper,
  missionprovider_fishing_a/b 1/1 each. Map phase takes 479 ids (ours) vs 478 (vanilla).
- Not matched: ours fills spawn populations (`populate::init` → `fill::initial`, in `Sim::new`)
  before the map entities, vanilla's InitialSpawn after: ours' map ids start at 2120, not 1025.
  Moving the fill into `install_free` after `spawn_fresh` needs its population children spawned at
  Spawn (now `children::spawn_for_restored` makes them in Sim::new). IO wires: 143/166 linked;
  ElevatorStatic and ConnectedSpeaker have no rsf-io node, 2 TimerSwitch → alarmsound (non-map
  child) not linked. ElevatorStatic lift and static MicrophoneStand child (PostMapEntitySpawn)
  not ported. Post-spawn flags/health per entity are in the dump but not compared yet.
- Gap 2 (fresh minedungeon) not started.

## fix-npc50 (not gated; ungated push; base fix-npc49-pin bd5f281e)

- Fresh boot 1000/12345, vanilla vs ours, NPCs after the NPCSpawner LateSpawn (~16 s).
  Vanilla probes `tmp-npc50/probes-initial.toml` (rf-npc3; `this.` paths: bare `name` reads
  null), watch prefab list `tmp-npc50/npc-prefabs.txt`, runs `tmp-npc50/vanilla-fresh.sh`
  (`MAP=` = cached map) / `tmp-npc50/ours-fresh.sh` (`+rsf.npc.live 1 +rsf.rustnative …
  +rsf.navmesh out/nav/proceduralmap.1000.12345.289.navmesh`). Out: `out/npc50/{fresh*,mapfresh,
  ours-fresh,ours-live}`.
- Compare against vanilla booted from the cached `.map` (`tools/tap-run.sh MAP=`, new), never a
  procedural first boot: ours always loads the `.map` (World.Cached). Procedurally generated,
  `GenerateDungeonBase.SetupNavmesh` sizes the underwater lab's `LabNavmesh` before its links
  register (18.8 × 18.2 m, 2×2 tiles), every lab NPCSpawner's 2 m sample fails and no
  underwater dweller spawns; from the cached map it is 45.8 × 83.4 (truth indnav.json's, ours').
- Oil rigs: the 7 rig NPCSpawners (L1–L6, DockSpawner per rig) spawn `scientist2`, not
  `scientistnpc_oilrig`: 42 on both sides, none killed. No gap.
- InitialSpawn pairing (names + root positions, `tmp-npc50/{vanilla,ours}-initial.txt`; ours'
  per-entry `spawn groups: initial N …` debug line): vanilla 84 SpawnGroup + 22 NPCSpawner (incl.
  junkpile) + 9 IndividualSpawner, ours 83 + 19 + 9. All named groups pair; the rest are random
  per boot: junk piles (9 vs 6 junkpile `ScientistSpawner`s) and lab dwelling picks (crate
  spawners 7 vs 6). Not a port gap.
- Counts (vanilla mapfresh vs ours-live): scientist2 42/42, tunneldweller 9–11/10–11,
  underwaterdweller 3/4 (dwelling rolls), junkpile scientist 1/0 (random), scarecrow_dungeon 3–9/0,
  bandit_shopkeeper 1/0, boat_shopkeeper 1/0, missionprovider_fishing_a 1/0.
- Gap 1 (not ported, large): fresh-world `SaveRestore.SpawnMapEntities`. Vanilla spawns all 399
  map entities (`Spawning 399 entities from map`; shopkeepers via `SpawnAsMapEntity`, boat one
  under `VehicleVendor.ServerInit`); ours spawns only truth `mapentities.json`'s 32 save-kept
  ones and only after a save (`sim/mod.rs`, `MapEntityBase` from `saved::load`). Needs a truth
  dump of every root map entity for the world (MapEntityDump without the DisableSave filter) and
  a fresh-boot spawn path with their ServerInits.
- Gap 2 (not ported): fresh-world minedungeon (`ProceduralDynamicDungeon.DoGeneration`'s random
  layout, then `InitSpawnGroups` at +1 s → scarecrow_dungeon). Ours only restores truth's one
  layout after a save (`dungeon_cells::post_server_load`).
- Goal 2 (panther brain), not started beyond data: panther (`Panther : BaseNPC2`) runs
  `TigerFSM` (decompile `Rust.Ai.Gen2/TigerFSM.cs`: ~20 states, 12 state kinds rsf-ai lacks —
  CircleDynamic, FastSneak, Roar, Growl, Observe, DeadlyAttack, Circle, HurtWithAdditive,
  FleeToHide, ApproachFood, EatFood, PlayAnimLoop, AttackUnreachableWarped, DragCorpse,
  MoveToLastReachablePointNearTarget — and leaves IsWatchedByTarget, IsInTargetViewCone,
  TargetIsNearFire, BlackboardCounterGte, HasBlackboardBool, ElapsedTime(Randomized),
  RandomChance, Cooldown, IsTargetDown, SeesFood). Prefab fields: new truth `gen2.json`
  (tools/truth `Gen2Dump.cs`: per FSM prefab its FSM/senses/agent/encounter/blackboard fields +
  referenced clip lengths); staged `out/truth-stage/npc50/gen2.json` (SEED=12345, 27 prefabs:
  Panther and Tiger → TigerFSM, Wolf2FSM, CrocodileFSM, CowFSM, Scientist2FSM*, …). Panther
  `attack` = State_DeadlyAttack Damage 60 Bite range 4, `charge.speed` FullSprint. State
  animations are `RootMotionData:` refs (their lengths not dumped yet: inline RootMotionData).
  Not consumed by any code yet; install with the port. ai12-critters' `rand_bites` pin stays.
- Tools: `replay probes --fn` + `replay watch` answered everything. Missing: `replay watch` prints
  prefab ids only (name via truth prefabs.json by hand); probe `ret` of a Unity Object is always
  null (`GetSpawnPoint`); a `when = { prefab }` filter did not narrow `BaseNetworkable.Spawn`.

## fix-npc49 (not gated; ungated push; base origin/master e6eedd69)

- ai5-roam-warm chicken 26276's late first leg = navmesh, not a port: the capture predates
  `window.navmesh`, so the entry runs `out/nav/proceduralmap.2000.2026.289.navmesh` (another
  boot's). Its tile bends the path (+0.8 m; restored dest y 12.650347 vs vanilla's 12.652552).
  With `RSF_REGRESS_SERVER="+rsf.navmesh out/botfarm/npc47/r5/window.navmesh"` the dest y is
  vanilla's bit for bit and Idle/Roam land at 4.0/14.0 (vanilla 3.9/13.9); its 2nd roam dest is
  still 0.63 m off (that boot's tile differs there too). Navmesh tiles differ boot to boot near
  activity: only the capture's own file is exact. Not installed (another boot's file).
- Same entry, bear 26242: restored Roam drew another destination (capture has no `home`, so
  ours scored "not away"). Restore now keeps vanilla's recorded `target` for home-less Roam
  records (`Agent::retarget`): 26242 0/11 → 11/11 states ±0.5 s, aicmp 97 → 106/163. Its kill
  now pairs with vanilla's chicken corpse 31259 (pos 0.8 m off): state≠ 25 → 30 (Regress-Accept).
- ai12-critters rabbit 12673 −45 at 210.37 = panther 28906's bite (unbrained, never seen by the
  bot): rand.jsonl gen2_state 28906 `charge` 208.75 → `attack` 209.76 other=12673, the rabbit's
  `SenseComponent.Hurt` draw at the hit; 60 (panther, `species_bite`) × (1 − critter_protection
  Bite 0.25) = 45. Pin: tools/replay `rand_bites.rs` (multi.rs, after the probe pins): hurt draw +
  attack state ≤ 3 s before + biter's species bite from the pinned world. Ours' rabbit hits 55
  at vt 210.3684 (vanilla 210.36876). No vanilla Hurt probe run (the event can't be re-staged);
  the panther brain itself (FSM data absent from data/ai) is the real port, not started.
- Scores (branch): ai12-critters 50 → 49, ai8-hunt 33 → 29, ai5-roam-warm 25 → 30 (accept);
  ai5-roam 51, ai8-herd 34, ai8-roam 53, ai8-roam2 33, ai9-bears 50, ai12-hunt 41 unchanged.
- Waves 20261119-062410/-064809: ai7-roam 30 → 31, drop-loot-r2 13 → 18 are rand_bites and are
  context-free (alone on the branch binary: 18). wave-attrib's "base numbers" were stale (branch
  run a 0.1 s cache hit; merged runs logged no `rand bites`). drop-loot-r2: bear 26326's 3 bites
  (vanilla Hurt+Dead on chickens 26341, 26361) now make vanilla's corpse 32012 (7 cm, unpinned
  settle rot); ai7-roam: wolf 28883's 3 bites kill bear 28806 as in vanilla, corpse id 31406 vs
  vanilla 31525 (missing + extra). Accepted in the follow-up commit.
- Goal 3 (oil rig fresh-boot NPC count, InitialSpawn 116 vs 111 pairing) not started: probes
  with group `name` + `transform.position` (Getter resolves Unity properties) staged in
  `tmp-npc49/probes-initial.toml` of rf-npc3; count NPCs with tap-run `RSF_WATCH='prefab=…;every=1000'`
  (short names: truth prefabs.json npcplayer + prefabs/npc). Fresh boot = tap-run.sh SEED=12345
  SIZE=1000, no SAVE.
- Tools: aitrace + `aicmp` + `statediff --ab` answered goal 1; rand.jsonl gen2_state (read raw:
  `replay probes` doesn't read clock lines) + `replay watch` answered goal 2. Missing: no tool
  maps an unsaved net id to its prefab (pins.json world entries did); restore's frame walk is
  not in aitrace.

## fix-npc48 (not gated; ungated push; base fix-npc46 d84a0689)

- Batch 33's ai5-roam-warm 24 → 25: master's binary reads only `spawngroups.json` (drops it on
  2000/2026), so the installed `spawngroups.2000.2026.json` only acts on the branch; not the
  cause here. `statediff --ab` master vs branch: one extra `chicken.corpse` 31653 (518.57, 11.47,
  −534.12, tt 184.77) — live predator 26242 kills chicken 26276. Vanilla kills the same chicken
  earlier elsewhere (rand.jsonl `SenseComponent.Hurt` + `State_Dead.StartRagdoll`, gen2_state
  Dead tt 158.09 at 527.99, 12.29, −534.26); window.end.sav holds 4 chicken corpses (26270/72/73/
  76 hurt) that neither binary makes. Both binaries' chickens are off before the hunt: at
  vanilla's Idle entry of 26276 (tt 123.04, x 539.304) ours (both) still walk at x ≈ 538.89 and
  stop at 539.293 ~0.8 s later (watch A/B series). The branch's ~7 mm lead over master then
  picks another roam destination at window t 57.5 (508.0 vs master's 546.1, −532/−540), and the
  chicken walks into 26242 (Chase/Attack in the branch's aitrace only). Regress-Accept (chaotic
  live-hunt outcome). Next for chickens: why the restored roam leg arrives 0.8 s late.
- Goal 2 (InitialSpawn): vanilla fresh 1000/12345 probe (`out/npc48/fresh/probe.jsonl`, probes
  in `tmp-npc48/probes-initial.toml` of rf-npc3): `ServerMgr.Initialize → SpawnHandler.
  InitialSpawn` → 85 `SpawnGroup` + 22 `NPCSpawner` + 9 `IndividualSpawner` SpawnInitial; the
  NPCSpawners wait (`WaitingForNavMesh`) and spawn from `LateSpawn` 13–14 s later (33 calls);
  `NPCDwelling.ServerInit` runs its own groups (11). Port: `spawn_group::tick::initial_spawn`
  from `install_free` when `Persist.loaded` is false. Ours fresh (`out/npc48/ours-fresh`): walks
  111 entries (vanilla 116: unpaired, the probe records carry no group identity — add a `watch`
  of `$name` that resolves on MonoBehaviours), 42 oil rig + 36 other NPC spawn attempts.
  Not measured: vanilla's NPC count after the boot (needs a watch static or an RCON count).
- Merge of origin/master 3b1a160b: `entity/close_connections.rs` = master's GetCloseConnections
  (bounds `SqrDistance`, dedupe) + ours' GetGroupForSubscriberChecks / HasCloseConnections, now
  both on `subscriber_check_group` and the bounds distance (vanilla's `SqrDistance`).

## fix-npc47 (not gated; ungated push; base fix-npc46 f49f0d24)

- `frame grid:` does install on ai8-roam2/ai10/ai11 (npc46 grepped the wrong log). The ~5 ms
  drift was the window clock: the replay holds the window shut by both save gaps, so ours' clock
  runs `open − origin + lag` (~70 ms) ahead of vanilla's from the opening, grid frames included.
  `clocks::vanilla::time` (own commit) = vanilla's Time.time; brains and watch `tt` read it; a
  brain makes one pass per vanilla instant (`brain::Pass`). Other lines may need it (main told).
- Critter wake one frame apart (ai11: 12668 then 12669): `TickFSMWorkQueue.RunList`'s
  wall-clock budget (critters 0.2 ms) stops after a costly tick; probe wall times 12 ms apart.
  Pin: tap `FsmQueueTap` → `fsm_skip` ids per frame, `brain/queue.rs` skips them (AI.md § Server).
- `Trans_IsInterestingLocationInRange`: `TimeSinceLastInterest` (InitShared, NonSerialized) now
  in Gen2PhaseTap (`interest`), restored in `restore::enter`.
- New entries ai12-critters (r5, no frame grid) and ai12-hunt (r6), captures with both records;
  watch in `out/botfarm/npc47/r5/watch.jsonl`. Live (RSF_LIVE_CRITTERS=1) ai12-critters: every
  critter state on vanilla's frame; first divergence 12668 rot.y 1 ulp at 142.348 (recovers),
  then pos 1 ulp at 142.423 → agent steering numerics (MoveInternal/RotateTowards), next.
  12673 health 55 vs 100 at 210.37: unknown hurt source, not looked at.
- Live vs pinned: ai12-critters 0/16 49 vs 50; ai10 =; ai11 85 vs 86; ai5/ai8-herd/ai9 =;
  ai8-roam 60>56, ai8-roam2 37>33, ai8-hunt 10/40 vs 9/33, ai12-hunt 10/47 vs 11/42 (old
  captures lack fsm_skip/interest). Critter pin stays; `RSF_LIVE_CRITTERS` not in the regress
  cache key: bust with `RSF_WATCH='ids=N;frames=0-0'`.
- Spawngroups per world: truth writes `spawngroups.<size>.<seed>.json`, ours falls back to
  `spawngroups.json`. Staged 2000/2026: `out/truth-stage/npc47/spawngroups.2000.2026.json`
  (trial dir `out/truth-stage/npc47/full`): animal entries unchanged.
- Install at merge: that file into out/truth/26139947/; rebuild shared tap-bin (FsmQueueTap,
  Gen2PhaseTap interest).
- Goal 3 not started beyond recon: SpawnHandler.InitialSpawn (fresh worlds only,
  `ServerMgr.Initialize`, skipped when the save loaded) = populations then every
  `SpawnGroups` entry's SpawnInitial in Awake order; ours has `spawn_initial` and
  `tick::install`'s walk order but no InitialSpawn call (`determinism::start::install_free`
  is the place, needs `loaded_save`). Probe on a fresh 1000/12345 boot first.
- Tools: statediff --watch + --around found every step; `firstdiv` not used (A/B only, no
  window watch). Gaps: watch `tt` was SimTime (fixed); regress cache ignores RSF_LIVE_CRITTERS.

## fix-npc46 (not gated; ungated push; base fix-npc45 e2c9c30f, origin/master a71550cc merged)

- Pinned as fix-npc46-pin at 5281c08b. Not merged with batch 27: gatherfarm24 conflicts in
  `entity/close_connections.rs`; keep vanilla's grid-subscriber count + the 5 s cadence, read
  gf24's intent with `git log` on that file.
- Critter wake (goal 1): vanilla's `FSMComponent.Tick` enters a tick transition's state inside
  the tick (next tick 0.5 s on); only end transitions force the next frame. Ours' restore treated
  every entry as forced. `Trans_NoPlayerConnectionsInRange` has its own `timeSinceLastCheck` per
  instance (Deactivate's and Can flee's), lazily `Init` to 999 on first evaluation, never saved:
  ours checked at the first tick after load. Fix (`brain/restore_ticks.rs`): simulate the tick
  chain and check timers from the recorded gen2_state entries over vanilla's frames; the mark now
  records the exact phase (tap `Gen2PhaseTap.cs`: `fsm` = nextRefreshTime/_lastTickTime, `checks`
  per declaring state) and ours takes it (`apply_mark`). Evidence: r1 probe (EvaluateInternal
  every 0.502 s, checks at Deactivate entry + 0.5 + 5.02k: 23.80 → 34.37/39.37) and ai11 r2
  (mark check 24.4 → wake 34.45, ours wakes on the same frame; first roam destinations bit-equal).
- PRA clip pick drew on ours' own stream (`ArrayEx.GetRandom`, unrecorded): now site
  `State_PlayRandomAnimation.OnStateEnter`, added to RandTap Sites (captures after the shared
  tap-bin rebuild).
- New entries: ai10-critters (r1, no mark phase), ai11-critters (r2, mark phase + PRA site),
  both `live_animals`, pinned critters by default. `RSF_LIVE_CRITTERS=1` = trial switch.
- Live critters, still worse: ai8-roam2 38>33, ai8-hunt 10/38 vs 9/33 (old captures: no PRA
  site, no mark phase; 12668 wakes 1 frame early from the simulated chain), ai11 2/15 differ,
  85>84. ai11's first diff: 12669 leaves PRA one FSM tick early (vanilla ticks +0.5023, +1.0046,
  +1.5048 after waking; ours ~5 ms earlier). Ours' watch frames are not vanilla's after 35.967
  (3.9 ms free steps vs vanilla 5.4/4.8) and no `frame grid:` line shows in the replay log even
  with `+rsf.framegrid 1`: check first whether `clocks::grid::start` installs on these windows
  (`frame_origin`, `frames` are in pins.json). The brain tick overshoot follows the frame grid.
- Repro: own clone `rust-builds/26139947-npc46` (keep, port 29240), `TAP_BIN=out/tap-bin/npc46`,
  `BOTFARM_REPRO_RUN=npc46`; probes `out/npc46/probes-critter.toml`; live replay of an entry with
  watch: `ENTRY=ai11-critters out/npc46/ai10-replay.sh <out>`.
- Not started: goal 2 (ai8-hunt hits, sci2 4442/4412, RT=1) and goal 3. Goal 3 recon (no
  probe yet): oil rig scientists are 12 `NPCSpawner` groups (41 max) that vanilla fills only from
  `ServerMgr.Initialize` → `SpawnHandler.InitialSpawn` on a fresh world (respawn delay Infinity,
  not force-initial; with a save they return via `PuzzleReset`). Ours has no `InitialSpawn` port
  (`spawn_group/mod.rs` `boot_invokes` queues force-initial groups only). NPCDwellings come from
  `DwellingSpawner*` groups (force-initial) and deep sea islands; spawngroups.json is 12345/1000
  only (`spawn_group::load` drops it on other worlds). Probe `SpawnHandler.InitialSpawn` /
  `NPCSpawner.SpawnInitial` with `stack` on a fresh boot before porting.
- Tool gaps: `+rsf.trace` records carry no time (`t` 1800000000) and missed
  `CritterAnimalFSM+Trans_NoPlayerConnectionsInRange.EvaluateInternal` (nested-type name);
  `statediff --watch` cannot read vanilla's probe ticks, so FSM tick phases came from probe
  wall-clock intervals; `firstdiv` was not needed (A/B pinned vs live is the regress result).

## fix-npc45 (not gated; ungated push; base origin/master d866cd88)

- tool5 r1 rabbit group (goal 1): 12668/12669 are pinned critter puppets with no start pose →
  `puppet::hide` (Limbo) until their first step (t 5.44); window.sav holds the grid cell. Pin
  artifact; it goes when critters run live.
- `HasCloseConnections` ported (`entity/close_connections.rs`): subscribers of the medium cell
  only. Critters live: ai5-roam 12668 wakes t 10.33 (vanilla ~10.2, was 5.3), state≠ 50<51;
  ai8-roam2 38>33, ai8-hunt 10>9 still worse → pin kept.
- FSM labels: critter idle = `PlayRandomAnimation` (class-name fallback); others matched the
  gen2_state captures already (`Startle` is serialized; basic `WaitForNavmesh` is vanilla's).
- Cadence (20cf6283): vanilla probe r24 (out/npc45/probes-close.toml) = one HasCloseConnections
  per critter per ~5 s (guard evaluates every 0.5 s); ours calls it only when a guard on the
  current chain is due (`critter::close_connections`).
- Regress (pinned): ai5-roam 51, ai8-roam2 33, ai8-hunt 9/33, ai8-herd 34, ai9-bears 28/50,
  events28-keycard 27: all PASS at ratchets.
- Next: ai8-roam2/ai8-hunt live-critter divergences, then drop the critter pin. Plan: a
  trial switch in `drives_pinned` (npc45 used `RSF_LIVE_CRITTERS`, removed before push); fresh
  vanilla capture with `RSF_WATCH='prefab=rabbit,squirrel;fields=FSMComponent.CurrentState.Name'`
  (`task repro:run -- data/repro/animals.txt`; ai8-roam2's capture predates watch), then
  `statediff --watch --around` on the first critter. `replay firstdiv` (fix-tool4) does not
  read windows' time-stamped rand.jsonl nor watch.jsonl yet (REPLAY.md § First divergence);
  A/B (pinned vs live run dirs) works. then npc44's 4442 probe, 4412 aitrace, RT=1; goal 3 (oil rig NPCs, NPCDwellings
  9 vs 82 real time) not started.

## fix-npc44 (not gated; ungated push; base fix-npc43 8cd4556b)

- Real-time scene NPCs (goal 1): `runtime.rs` without lockstep calls `start::install_free`
  (junk piles, start invokes, spawn-group tick; skipped for a recorded world: `pins_world` or
  `live_save`). Boot 1000/12345 real-time 90 s (`out/npc44/rt-boot.sh`, det-spawns counts):
  Scientist2 41, RHIB 13, TunnelDweller 9, Scarecrow_Dungeon 7; lockstep 41/15/9/7. Fast
  replays never go through runtime.rs; RT replays of 25675327 get the InvokeHandler paths now.
- Restored NPC capsule (goal 2): `npc::spawn::restored` rebuilds a root NPC's colliders after
  the Npc mark. Sentry FireGun/ApplyDamage treat NPCs as BasePlayer (`scan::base_player`).
  turret-hostile-s7 49>47: the 3 bandit NPCs now sit in sentry 310's TargetTrigger, so it scans
  every scantimer and next_shot shifts. Vanilla probe (repro r23, out/npc44/probes-sentry.toml):
  every sentry has entityContents 3–4 and lastScanTime steps ~1 s: accepted (trailer on 99e728b1).
- Critters (goal 3): nav-ready pin (`restore.rs` `nav_ready`, ANIMALS.md § Pins). With critters
  live (drives_pinned incl. critters): ai5-roam PASS, ai8-roam2 state 38>33, ai8-hunt 10>9
  (the lone TakeDamageHits come back missing). 12668 wakes at t 5.3 vs vanilla ~10.2: ours'
  first no-players check after Deactivate finds the bot (rally teleport at t 0.11), vanilla's
  doesn't — next: `HasCloseConnections` (visibility group subscribers, `connection.active`)
  after a teleport. Critter pin kept. ai8-hunt's hits: window at the bandit camp, no player
  shots in [5.3, 6.9]; source still open (decode tap around t 6.23/6.30).
- Regress (10 entries): all PASS at ratchets.
- sci2 4442 (goal 4): y is off ~2 ulps low in vanilla on the first moving row (f164
  27.035284 vs ours .035286) and again while standing still (f3915 27.08334 vs 27.083344), x/z
  bit-equal, spawn row exact. So not the corridor move (native `dtPathCorridor`, same mesh):
  vanilla's job writes `path.position + up·baseOffset`; ours' `sci2::agent_params` hardcodes
  `base_offset` 0.0 (Gen2 prefabs are not in npcs.json). Next: probe scientist2's
  `RustNavMeshAgent._baseOffset`, `_nextPositionNS` and `transform.position` (repro).
- sci2 4412 (goal 5): not reached. Scores (npcw1): sci2 exact 23398, ≤1 cm 27644 of 62548.
- Next: 12668 wake (`HasCloseConnections` after the teleport), 4442 probe, 4412 aitrace.

## fix-npc43 (not gated; ungated push; base fix-npc42 50ec3ce4, origin/master aa6a7bd2 merged)

- Regress (goal 1): on fix-npc42's binary 5 FAIL (ai8-herd, ai9-bears, ai8-hunt, ai5-roam,
  ai8-roam2: critters). Fixes: a critter's transform keeps its spawn/save pose until the agent
  first unpauses or follows a path (`critter.rs` `Part::woke`; restore warps and rebuild rebinds
  wrote nav y); HasCloseConnections reads connected players (Connections' entities have no
  pose); `rsf.ai.live` keeps pinned critters puppets (ANIMALS.md § Pins: window wake/roam not
  vanilla's yet, ai5-roam/ai8-roam2 rabbit 12668; ai8-hunt's lone TakeDamageHits pinned on it).
  All 10 entries PASS at their ratchets, no accepts. Next: port critter wake/roam in windows
  (12668 wakes at t 10.2 in ai5-roam vanilla, unpause warp y 25.7265), then drop that pin.
- Spawn-group removal (goal 2): `cleanup_spawned` → `tick::unregister` (OnDestroy, ListHashSet
  swap-remove). Vanilla probe out/npc43/vsg (out/npc43/sg-probes.toml, 2200 frames): 5
  dwellings DestroyShared at f128, 4 groups OnDestroy, 2 re-Awake at f160; cycle 104. Ours:
  cycle 104, WorkCartSpawner at f99…2002, 2146 = vanilla. Scratch fix-npc43 + vehicles35
  (0b90aa80, `RSF_TRAINS_JSON=out/truth-stage/veh35/trains.1000.12345.json`): Scarecrow
  16590/16590, Bear 5937 915/915, PolarBear 915/915, Boar 5944 561/914, rabbits 6038/6039 pair
  (0 exact), Bear 5938 0/124, Boars 5940–5943 not exact — next after vehicles35 merges.
- sci2 4442 (goal 3): first inexact row f164 (spawn f161), y only, 2 ulps (27.035284 vs
  .035286), x/z bit-equal; then ≤1 cm until PatrolIdle. Next: vanilla movement job
  (MovementTransformJob / PathFollowingUpdate `baseOffset`, NavToWorldSpace) vs ours' y.
  `RSF_SCI2_ID` now also prints the first inexact row.
- sci2 4412 (goal 4): vanilla f3725's TrySetPatrolDestination s0 = ours' (frame f+2) exactly;
  ours makes one extra patrol draw at vanilla f3724 (ours frame 3726) that vanilla lacks — find
  its owner (aitrace) next.
- Deep sea (goal 5, `RSF_DEEPSEA_NAV=1`): sci2 exact 59155, ≤1 cm 64576 (unchanged); events
  33937/33938 = DeepSeaManager#1 d196 (deep_sea_close, events40's).
- npcw1 (w2): 387/387/382, health 387, target 387; scores as fix-npc42.
- Open from main (plugins38): scene NPCs only spawn under `+rsf.lockstep`
  (`determinism::start::install` installs junk piles, start invokes and the spawn-group tick);
  restored outpost NPCs lack a capsule (`npc::spawn::restored` marks Npc after the save load's
  `add_colliders`) — needs filtered regress.
- Clone rust-builds/26139947-npc43 removed.

## fix-npc42 (not gated; ungated push; base fix-npc41 526a2ca3)

- Critters (goal 1): `CritterAnimalFSM` graph (`rsf-ai animal/critter.rs`, patrol-off branch),
  Deactivate / RandomIdle / Interested bodies + NoPlayerConnections (own 5 s cache),
  RecentlyHurt, IsInterestingLocationInRange guards (`critter_states.rs`); startle = second Flee
  body. Server: `brain/critter.rs` (Reserved8/12 networked flags, two agent pause sources), brain
  picks the graph by `Prefab.critter` (InitShared record). Prefab data: capture out/npc42/vcrit
  (npc-combat rerun, probes out/npc42/critter-probes.toml, 4200 frames; rabbit death/kill frames
  as npcw1) → `critter-prefabs.jsonl` (scratch extractor) appended to data/ai/prefabs: Rabbit,
  Squirrel, Crabs first FSM/agent/sense ticks, InitShared (unentered states' fields, keyed by our
  names Idle/Roam/Flee/Startle/Interested; vanilla's serialized names were not captured), Dead.
  Teams: NPCTeam_Critters / NPCTeam_Crabs; rabbit Dead: clip 0.8 s, ragdollWhen… −15 (KillOwner
  15.9 s later), no corpse. Hearing not ported (LoudNoise false).
- Gotchas: a critter's birth bind keeps the transform (vanilla next y ≠ transform y until the
  death Unpause Warp); OnDied keeps a critter's agent so leaving Deactivate warps it.
- npcw1 (w2/w3): 387/387/382, health 387, target 387; Scarecrow 15674/16590, TD 11729/12543, UW
  6272/6272, sci2 23398 (unchanged); Rabbit 2690 951/953 exact (one stray: f2384 death warp NPT
  one row late: ours enters Dead at t 74.5635 vs vanilla 74.5 — the FSM refresh grid phase;
  vanilla's grid sits on .0/.5, ours starts at attach), Squirrel 3155/3157, Crabs 3157/3159
  (the 2 missing = run end). Bear 5937 now kills 2690 and the SpawnTick respawns 2 rabbits
  (ours 6028/6029 = vanilla 6038/6039, the train id shift). Report scores Rabbit/Squirrel/Crabs/
  Bear/Boar/PolarBear by id (`GEN1` list); `RSF_NPC_AITRACE` = brain trace in the world check.
- sci2 4442 (goal 2): vanilla enters PatrolIdle at f3790, ours f3791 (its path ≤1 cm, not
  bit-exact): its `Trans_ElapsedTimeRandomized.OnStateEnter` draw then misses the census key frame
  and takes the stream's state (ours 669392787 vs vanilla's f3790 states) → shorter idle, patrol
  at f3917. Root = 4442's earlier sub-cm drift; find its first non-exact frame next.
- sci2 4412 (goal 3): both start patrolling at f3726 but to different points (vanilla −651.30,
  ours −651.11 at f3729): its `TrySetPatrolDestination` draw differs. randdiff npc41 w0/w1 parts at
  f2014 (SpawnHandler populations, `Element.get_RandChild` vs `RefreshColliderSize`); vs vanilla
  out/npc42/rd1.txt. Next: the f3725 patrol draw's s0 vs vanilla's (census matched or not).
- Not done: goal 4 (deep-sea sci2, `RSF_DEEPSEA_NAV=1 … deepsea_cycle`), animal regress entries.
- Clone rust-builds/26139947-npc42 removed.

## fix-npc41 (not gated; ungated push; base fix-npc40 f9e4f06e, origin/master 418f42e4 merged)

- SpawnPopulations of NPCs and animals run live (`populate::LIVE`: NPCPlayer, BaseNPC2;
  `fill::place_live` = TrySpawn through `spawn_group::create`). A recorded world (`rsf.pins`)
  still treats their prefabs as skipped (`skipped_prefabs`, `pinned::placeable`). npcw1:
  scarecrow, 2 bears, a polar bear and 5 boars spawn at vanilla's positions (f2012–2016). The
  world check runs animal brains (`c.ai.prefabs`) and goes to det-done `frames` (f4800,
  `event_world::run_scenario_until`). NPT draw gap 11.7k → 3.7k (out/npc41/rd0.txt vs rd1.txt).
- Ids: vanilla's traincars.population spawns 2 TrainEngines at f2003 (12 ids). Ours skips it,
  so every id after it is 12 low (scarecrow 5879 vs 5891). The vehicles line (vehicles35) owns
  this. Score per type, not id-paired: the Gen1 report's 5879/5891 rows are this shift.
- 3606 (goal 3): NPCPlayer.ServerInit clears the agent's `updatePosition` (probe
  out/npc41/vbind: `_updatePosition` false; out/npc41/vnav: PlaceOnNavMesh true, no Warp in
  900 frames). Ours' enable and rebind no longer sync the Gen1 body. 3606 61 → 1569/1569 exact.
- Scores (w6): npcw1 387/387/382, health 387, target 387. ScarecrowNPC exact 15674/16590 (the
  916 missing are 5891's id shift). TD exact 11729/12543, UW 6272/6272, sci2 23398/62548
  (now over f4800), tiles 414/53/0, doors 442/18/0/153.
- Regress (filtered, all PASS): ai9-bears ai8-herd ai8-hunt ai5-roam ai8-roam2
  deaths-npchits-s14 sja3-npcshots-s25 netids-spawnpins-s15 spawns-unsaved-s4 metab-respawn-s30.
- Next: (a) sci2 4442 patrol at f3917 (goal 4): vanilla's 4442 still f3791–4061. sci2 4412
  dropped 1493 → 1171 exact once animals drew (shared stream). Probe before porting. (b) Rabbit 2690
  (Gen2 CritterAnimal, no data/ai prefabs) dies in vanilla: bear 5937 reaches it at f2569,
  `State_Dead.KillOwner` f2893. Vanilla's second SpawnTick then spawns 2 rabbits (f4058). Ours
  has no rabbit brain or team (`sight::PUPPET_TEAMS`), so ours' bear ignores it.
- Probes: out/npc41/{nav,bind}-probes.toml; clone rust-builds/26139947-npc40 removed.

## fix-npc40 (not gated; ungated push; base fix-npc39 647a9d2e)

- Gen1 pose report (goal 1): `npc::poses::TickPoses` takes every due `NetworkPositionTick`
  sender's pose before `DoTick` runs an invoke (tools/tap InvokeLog logs them there, so a brain
  TickMovement's move shows one tick later); `npc_world_sci2::report_gen1` scores ScarecrowNPC,
  ScientistNPC, TunnelDweller, UnderwaterDweller and prints NPT runs per type / Gen1 id to ours'
  last frame (f4700; vanilla's run is 4800). `RSF_NPC_ID=<id>[,…]` prints NPCs' windows.
- TD 3654 (goal 2): its f416 "stray" was the pose timing above; the real one (f3440) was a census
  mislabel. A BaseAIBrain.TickMovement row logs id 0 and is owned by `where`; at a pose no id'd
  invoke logged (moving, no NPT between brain ticks) it got a place id, so ours' jitter draw fell
  off vanilla's (f3424). `determinism/census_chain.rs` re-owns such rows by due continuity.
  npcw1 383/383/378, health 383, target 383; TD exact 9388 → 11498 / 12543 (3654 now exact);
  sci2 23670 → 23500 (only 4442: patrols from f3917, vanilla doesn't; its draw timing shifts);
  deep-sea sci2 exact 59155 (≤1 cm 64576); tiles 414/53/0, doors 442/18/0/153.
- Scarecrow draw gaps (goal 3), measured per Gen1 id vs det-invokes: every NPT/TickMovement gap
  is (a) the run's last 100 frames (ours stops at f4700) and (b) SpawnHandler's first population
  tick (f1921+): vanilla's SpawnRepeating spawns Scarecrow.Population's scarecrow 5891 (f2012;
  884 NPT, ~840 brain + NPCPlayer TickMovement runs), Boar ×5, Bear, PolarBear (f2019–2021).
  Ours skips every NPC/animal population (`populate.rs` SIMULATED). (a)+(b) ≈ 11.6k of the 11.7k
  NPT gap. FixedTime NPTs (cars, RHIBs, corpses, horses) draw nothing. 3606 (61/1569): ours'
  Chase `SetNavMeshEnabled` → `PlaceOnNavMesh` warps it 2 cm at f109; vanilla chases without
  moving until f794 (its agent counts as on the navmesh, or no sample in 6 m): probe next.
- Ghost 5889 (goal 4): vanilla does spawn it (deepsea3 f1515, (-6108.7578, 2.6856179,
  -1197.8605)); ours pairs, 0 exact / 1261 ≤1 cm. A probe rerun (out/npc40/vghost, tap npc3)
  spawns it at (…, 2.6855054, -1197.8607): vanilla's own spawn moves by 0.2 mm across tap
  builds, so its exact pose is not a stable target. Pre-drop origin z −1197.861084.
- Vanilla probes: out/npc40/vmove{,2,3} (agent Tick / DoMovementTick / UpdatePositionAndRotation,
  npc-combat, 450/230 frames), scratch `out/npc40/tl.py <probe> <ent> <from> <to> <base fc>`.
  Clone rust-builds/26139947-npc40.

## fix-npc39 (not gated; ungated push; base fix-npc38 0be4c73b)

- Deep-sea regression (goal 1): events37's 9e2ecafd (`deep_sea_close.rs` kill_list, global/limbo
  first). Reverting it alone restores 33937/33937 and sci2 59155. Ours drops DeepSeaManager#1 one
  dump late (d196 f6308) = further from vanilla. Vanilla's KillAllEntitiesAsync yields per live kill;
  GetAllDeepSeaEntities order is islands, ghost ships, cities, RHIBs, DeepSeaGroup (vis group 3),
  Global, Limbo, layer-5 grids. Proposed: group-3 members before global/limbo. Events line's code,
  not touched (reported to main).
- Mine dungeon (goal 2): `spawn_group/dungeon_cells.rs` restores the cells at PostServerLoad
  (`lifecycle::init_restored`) from truth spawngroups.json, so they exist before the harness's
  first step builds the boot tiles. Prefabs come from the bake's new `assets/prefabs/missions/`
  prefix (staged out/physics-stage/npc39). Dungeon mesh 3: 18 AddTile f10 + 3 f32, the same tile
  sets as vanilla (npcw7 navtiles.jsonl, nav = minedungeon.prefab); 47 fails vs vanilla's 46+1.
  Gen1 `DoesRequireNavmeshToSpawn` + `agent::on_enable` at CreateEntity (attach skips the sync via
  `EnableSynced`, kept for poly 0 = ghost ships).
  npcw1 (staged bake): 380/380/375, health 383, target 383 (was 269/269/143 without the cells).
  TD 3786/3797/3838 enable homes bit-exact. sci2 23670 = fix-npc35..38's value; 24237 was
  measured with the scarecrows missing. `replay randdiff out/vectors/npcw1/det-rand.jsonl
  <RSF_NPC_RANDLOG>` per-key gap to vanilla: 213269 (shared bake) → 142273 (staged);
  GetBestRoamPositionFromAnchor 0 → 231 (vanilla 237), BaseAIBrain.TickMovement 42873 → 52998
  (52881), GetBestRoamPoint 622 → 766 (786), NetworkPositionTick 153777 → 164520 (176195). The
  world check's draws are one shared stream, so the scarecrows' remaining draw gaps reorder sci2's.
- Bake additive check: `rsf-physics libdiff --library <shared> --other <staged> --stringpool ..
  --allow-prefix assets/prefabs/missions/` (meshes by content, renumbering-proof): 0 removed or
  changed in every section; added 57 prefabs, 52 prevent, 53 trigger sets, 1 ignore, 6 reroots,
  1 root scale, all missions/; world parts, materials, seeds identical (swapped run fails, 227).
  building-demolish-s1, proj-water-s4, vehicles2-ramleave, antihack3-vineterrain-s32,
  itemphys-poses-s40 on shared vs staged (`RSF_REGRESS_COLLIDERS`): ours.jsonl, randlog,
  det-spawns, probes, end save byte-identical. Regress cache key now includes
  `RSF_REGRESS_COLLIDERS` (it reused the default bake's outcome before).
  Deep sea (staged): sci2 exact 59155 (unchanged), ≤1 cm 64577 (5231 217→79 cm); shared bake
  with this branch 59009 (4938/5117/5129 moved).
- Ghost 5889 (goal 3): its DropToGround hits ghostship_c (5722) layer 16, a non-convex triangle
  mesh (tri 110; mesh 699 or 221 at ship-local (15.18, 2.54, 4.79), `rsf-physics list --detail`).
  Not convex, so the convex-raycast hypothesis is out. Vanilla never spawns 5889; why it rejects is
  open. Trace: `spawn_group::anchored::trace_ground_hit` (debug, target rsf_server::spawn_group).
- TD 3654 path (goal 4): not started. Vanilla's per-tick TD poses are in npcw1 det-invokes.txt
  (`NetworkPositionTick TunnelDweller 3654 … @x,y,z`); ours records ticks only for ScientistNPC2
  (`npc/sci2/poses.rs`). First step: record Gen1 NPCs' NetworkPositionTick poses too and run
  `tests/npc_world_sci2.rs`'s report per type (ids now pair 1:1 with the dungeon cells in).

## fix-npc38 (not gated; ungated push; base fix-npc37 81e1bb8e, origin/master b541fd59 merged)

- Scores after the merge + this branch: npcw1 380/380/375/383/383, sci2 exact 23670, tiles
  414/53/0 (was 382/85, with the merge), doors 442/18/0/153. Deep sea: events 33937/33938 (was
  33937/33937), sci2 exact 59155, ≤1 cm 64715 (was 64839): both identical with ray_obb reverted, so
  from the master merge, not this branch. Runners: scratch `npc38/world.sh`, `npc38/ds.sh`.
- PhysX box raycast (goal 2): `narrow/cast.rs ray_obb` = `Gu::raycast_box` (local-frame
  `rayAABBIntersect2` with its 1e-5 epsilon, division per axis, PhysX quat rotate, hit point
  transformed back). It does NOT fix ghost 5889 (ds identical with and without it; ours z
  −1197.861 vs −1197.8605): its DropToGround hit is not a box; trace the hit collider next.
  It does give the TD spawn points vanilla's x (54.95904 not 54.95901). Filtered regress (10
  box-heavy entries) all pass, identical with and without it; siege-anchor-s12 state≠ 146→142
  and vehicles3-deepsea 358→350 hold without it too (npc37/merge, not ray_obb).
- TD heights (goal 1), root cause measured: the TDs (3786/3797/3838 in npcw1/vtd) come from a
  SpawnGroup (vanilla's boot; ours' start-list SpawnInitial at f32), and vanilla's `SpawnGroup.GetSpawnPoint`
  takes `DoesRequireNavmeshToSpawn`'s 2 m navmesh sample for Gen1 NPCs too (`RustNavMeshAgent`
  + `CanUseNavMesh`); ours only for `BaseNPC2`. With that port ours' homes equal vanilla's
  OnEnable positions bit for bit (54.95904/−26.999945/97.58699, −43.475666, −43.41978), and
  sci2 rose 23670 → 24237. Not landed: the same port makes the portal mine dungeon's
  scarecrows (groups 95–103, ids 3688…) fail their sample, since ours builds no dungeon navmesh
  (independent 3, minedungeon: 63 tiles NoGeometry at f10, 4 CreatePolymeshError at f32;
  vanilla 18+3 AddTile). The dungeon's colliders are not in colliders5.bin (physics:bake
  `--entity-prefixes` lacks `assets/prefabs/missions/`). Without them the ids shift and npcw1
  fell to 269/269/143. Next, in order: bake the mission prefabs (staged, `RSF_WORLD_COLLIDERS`),
  check the dungeon tiles build, then re-apply the spawn port (`requires_navmesh_to_spawn` over
  `NpcAi.data.classes`: `prefab.agent.is_some() && navigator.can_use_navmesh`). After the port
  the TD bodies still get snapped by `sync_spawn_pose` (ours' tunnel tiles at the spawn are the
  frame-32 rebuilds; vanilla's OnEnable saw the pre-rebuild tile, salt 1, and sampled no move):
  the attach sync must run before f32's landing, or against those tiles.
- Tried, no effect: brain `attach` before `navtiles::frame` (identical scores); a "boot
  navmesh" (map cache) for start-list samples (the TD homes already match without it).
- `navbuild ind land` debug now prints the build error.
- Filtered regress: building-demolish-s1, frames-siege-r2, build2-portal, mortar-r1,
  proj2-anchortie, proj-water-s4, siege-anchor-s12, vehicles-ramupdate, vehicles3-deepsea,
  alloweditems-workbench-s39: all pass. Physics oracle probes (26k Linux set) are not on disk
  any more; rsf-physics tests pass. TD 3654 path (goal 3): not started.

## fix-npc37 (not gated; ungated push; base fix-npc36 13d3d6b4)

- Scores: npcw1 380/380/375/383/383, sci2 exact 23670, tiles 382/85/0, doors 442/18/0/153 (all
  unchanged); deep sea (`RSF_DEEPSEA_NAV=1`) sci2 exact 36775 → 59155 (≤1 cm 64839 unchanged):
  23 of the 24 ghost scientists exact. Runner: scratch `npc37/ds.sh <tag> [vanilla id]`
  (`RSF_SCI2_ID` now prints a scientist even when it is within 1 cm).
- Ghost ships (goal 1): not tile geometry. A `canMove` navmesh's `SamplePosition`/agent bind go
  through `IndependantNavmesh.Transform*` (worldToLocal then buildTimeTransform, and back via
  `buildTimeTransform.inverse`), each rounding ~1 ulp at x≈−4500. Ported (`navbuild/space.rs`,
  `IndMesh.space`, `Navs::space`, `Agent::new_in`; AI.md § Independent navmeshes); the matrices
  are bit-exact vs probe `out/npc37/vxform` (scratch `npc37/xform-probes.toml`, `xf.py`). Vanilla
  also syncs the scientist's transform at OnEnable (a 2nd round trip): sci2 attach now calls
  `sync_spawn_pose` (npcw1 sci2 unchanged).
- Left: 5889 (ship 3, RadialSpawnPoint (15.01, 2.55, 4.81)): its DropToGround hit is ~0.5 mm off
  in x/z/y (ours −1197.8615 / 2.5434446, vanilla −1197.86096 / 2.543455). Our box raycast returns
  `origin + dir·t`; PhysX computes the hit in the box's local frame and transforms it back (world
  ulps at x≈6000). Fix = PhysX box raycast hit point in rsf-physics (`narrow/cast.rs ray_obb`);
  global, so regress it.
- TD heights (goal 2), measured (`out/npc37/vtd`, `venable`; scratch `td-probes.toml`,
  `enable-probes.toml`, `td.py`): 3786/3797/3838 are save-loaded. Their OnEnable runs before the
  navmesh loads (`SaveRestore`: CreateEntity → Spawn → Load, then `RustNavigation.Load` →
  `RebindAgentsAfterNavmeshSwap` = TryBindNavmesh + ResetPath, no sync), so the sample fails,
  `GetMovementWorldPosition` returns the transform itself and the body keeps the saved y (3786:
  −26.99994, nav −26.9456 = the 5 cm). Ours' `sync_spawn_pose` snaps it. Tried skipping the sync
  for `Restored` NPCs: TDs right, but npcw1 fell to 361/361/344 (sci2 23384): the other loaded
  NPCs (scarecrows, scientists) get snapped later in vanilla by `PlaceOnNavMesh` → Warp when their
  rebind found no tile yet (boot tiles land over det ticks 1–10; scarecrow 3626 y 34.8519 →
  34.8821). Next: port that path together: Restored NPCs bind at load against the navmesh as it
  stands (tiles landed so far), no OnEnable sync, then `PlaceOnNavMesh` warps the unbound ones.
- TD 3654 path (goal 3): not started.
- Filtered regress (vehicles3-deepsea, deaths-npchits-s14, deaths2-npchits-s9, sja3-npcshots-s25,
  turret-hostile-s7): 5 pass, numbers as npc36. Gate clippy set clean, porttags lint clean.
  Nothing to install.

## fix-npc36 (not gated; ungated push; base fix-npc35 7e997d98)

- Scores: npcw1 380/380/375/383/383, sci2 exact 23670, tiles 382/85/0, doors 442/18/0/153 (all
  unchanged); puzzle radiation 197/197; deep sea (`RSF_DEEPSEA_NAV=1`, `RSF_NPC_TRUTH=` staged
  npcs.json) 33975/33975 (was 28630), its sci2 exact 36775, ≤1 cm 64839 (was 29352/32373).
- World check default npcs.json = shared truth again (rig grids installed).
- Ghost ships spawned no scientists: the `buildOnEnable` navmesh built from the `Networkable`
  insert hook, whose commands apply inside `World::spawn` before `add_colliders`, so every ship
  tile was NoGeometry and the NPCSpawner's 2 m samples missed. `runtime::on_enable` now runs
  after the colliders (create_prefab_with). Rotated spawns put `StoredRotation` in the spawn
  bundle (colliders/navmesh pose by the quaternion; only deep sea spawns rotated).
- Vanilla's ghost scientists never move (probes, scratch `npc36/ghost{,2,3}-probes.toml`,
  `out/npc36/vghost*`): the ship's AIInfoZone is slept by its TriggerWakeAIZ (sphere 500 m) at
  spawn and `NpcSleepingComponent` registers each scientist asleep (FSM, shooting, agent off,
  limitNetworking). Ported in `npc/entity_zones.rs` over the new npcs.json `entityZones`.
  18 of 24 are ≤1 cm but not exact (spawn sample z off ~0.6 mm on ships 1–3; ship 4 exact):
  ship navmesh tile geometry, not yet traced.
- Goal 2 (TD spawn heights): vanilla's `PlaceOnNavMesh` returns early (agent already on the
  navmesh; probe `out/npc36/vplace`), and the TDs' tiles (≈[51–53,54–56], [63,56]) are not among
  the 27 differing runtime tiles (`out/npc36/tiles-a.log`). Next: per-tick agent y of 3786 vs a
  vanilla `RustNavMeshAgent` position probe. TD path precision (3654, 4 cm) not started.

## fix-npc35 (not gated; ungated push; base fix-npc34 903e09a9, origin/master 048e10fb merged)

- Scores: npcw1 380/380/375/383/383 (was 366/366/354), sci2 exact 23670 (≤1 cm 28005, ≤1 m
  30623), tiles 382/85/0 (more tiles recorded land now), doors 442/18/0/153.
- TD churn causes, each measured on a vanilla npcw1 det rerun with probes (scratch
  `npc35/*-probes.toml`, `out/npc35/v*`, det states equal to npcw1's):
  (1) arrival aim: `NPCPlayerNavigator.UpdatePositionAndRotation` aims along the agent velocity
  only while the navigator is still NavMesh, so the arrival tick's `Stop` keeps the last aim; ours
  aimed at the stop-tick velocity, so the next `GetBestRoamPoint` got another `BodyForward`
  (probe `currentDirection`). (2) `IsPlayerVisibleToUs` looks from `eyes.worldStandingPosition`
  (`pos + EyeOffset` unrotated; ducked/crawling offsets), not the tilted `eyes.position`
  (`bounds::world_eye_position`; contacts check too): a TD's LOS to t5 39 m off failed on ours
  (probe `HumanNPC.CanSeeTarget` true from the same spot). Every TD's state sequence now equals
  vanilla's to f4450 (probe `BaseAIBrain.OnStateChanged`, scratch `statediff.py`).
- Zone grids: NpcDump writes each zone's `AIInformationGrid` as Init built it (cells' item indices);
  pickers read it (`brain/grid.rs`). Only the oil rigs have one; staged
  `out/truth-stage/npc35/grid/npcs.json` = npc14's small npcs.json + the two rig grids (world-check
  default). Virtual zones keep no grid (TODO in `overrides::pose`).
- Left in npcw1: TD#1/#6/#7 in dumps 9–10. 3818's roam at f4183 (vanilla f4193) follows 3654
  arriving 10 frames early (its idle timer takes another shared draw); 3654's path is off 4 cm from
  c3440 (agent/navmesh precision; its roam dir pitch −0.018 vs −0.006). Spawn heights of
  3786/3797/3838 differ ~5 cm from the first tick (navmesh sample y). ScientistNPC#6/#7 are boat
  scientists: their seat pose follows the pinned RHIB yaw (6 cm off at c225; unseedable roll/pitch).
- Ghost ships (goal 2): ships are static (GhostShip has no motion), so the moving nav space is
  trivial. Scoring: `RSF_DEEPSEA_NAV=1` deepsea check now prints the sci2 report vs
  out/ev32/deepsea3 (24 ghost scientists, vanilla ids 5781–5961, f1199–1679). Result: ours spawns
  none of them (65 of vanilla's 100 sci2; events check 28630/33975, the rest knock-ons). The four
  ghost navmeshes do register (`navbuild add 4–7 sync true`). Next: why their NPCSpawner never
  spawns — `deep_sea_nav::waiting_for_nav_mesh` / `runtime::is_built` on 4–7 after `build_now`,
  or the ghost groups' spawn path; then pair/score.
- Next after that: TD precision (3654 c3440), sci2 strays, door gates.

## fix-npc34 (not gated; ungated push; base fix-npc33 ce89c100)

- npc33's score drops bisected (world checks, `NPC34_OFF` toggles, commits): none of npc33's
  changes moves npcw1 or doors (the door-opener move alone gives sci2 its 2159 exact; off = 0).
  The pin aa11ecce already scores 367/367/352/383/383, doors 434/18/36/161. npcw1 368→367 is the
  events34-pin merge (cf9dfd31 368/368/354): late tunnel-dweller dumps 8–10, a knock-on of its
  PuzzleReset census place keys (limiting place keys to PuzzleReset: 366/347, worse). Doors
  442→434/36 is older: 73888210 442/18/0/153, 04c44eb4 (master with events28's PuzzleReset)
  434/18/36/161; the 36 are extra f160 reasserts on both rigs (respawned entities' independent
  tile landings, 64/32/30 vs vanilla's 57/34/31).
- Cause of both and of the oilrig_2 spawn-call gap: the respawn's group order. tools/tap
  SpawnOrder (det mode) sorts `PuzzleReset.GetSpawnGroups` by `InvokeOrder.Where` ordinal; ours
  used the dump's overlap order. Probed on a det rerun of npcw1 (`out/npc34/vsg`, FRAMES=170,
  probes `SpawnGroup.Spawn`/`GetSpawnPoint`/`RespawnGroups`, det states equal to npcw1's on f0–170):
  every reset respawns in path order, n and currentPopulation as ours' Range would give.
  Fix: `puzzle::det_group_order` at the det start (`boot_invokes`); windows keep the dump order.
- Scores now: npcw1 366/366/354/383/383 (state −1 vs pin: tunnel dwellers 8–10 reshuffle again,
  pos +2), doors 442/18/0/153, tiles 380/80/0 (FailTile 1171/2), sci2 ids pair 1:1 (missing
  46127 → 1334; exact 2159 → 23285, ≤1 cm 2984 → 27531, ≤1 m 29832). Puzzle radiation 197/197.
- Scratch (scratchpad npc34/): `porder.py` (probe.jsonl → respawn order), `vspawn.py` /
  `ospawn.py` (census Spawn calls by stream position), `world.sh` (world check + summary).
- Next: (1) tunnel-dweller churn in dumps 8–10 (first divergence per TD, `npc-firstdiv.py`);
  (2) sci2 first strays (f194 4424, f402 4714, f600 4394: patrol draws / senses); (3) ghost
  ships (goal 3 of npc34, not started).

## fix-npc33 (not gated; ungated push at handover; base fix-npc33m-pin aa11ecce)

- Scientist2 brain host wired (`npc/sci2/`, AI.md § Scientist2; only with `+rsf.npc.live 1`):
  graph + patrol bodies over the rsf-ai agent on the rig's independent navmesh, FSM then agent per
  frame on lockstep's clock. rsf-ai: `Agent.last_valid_path`, `remaining_distance`; door openers
  now take the unbatched move (only swimmers stay unported; TryOpenDoors is a host TODO).
- Score (`tests/npc_world_sci2.rs`, in `task npc:world`'s output): 41 scientists, 62548 vanilla
  `NetworkPositionTick` rows. Ids pair by spawn pose (ours' ids run 11 below vanilla's): only 11 of
  41 pair. Of those, 4382 1491/1523 and 4388 1493/1526 rows within 1 cm (the patrol cycle runs as
  vanilla's); the other 9 stray from f164 (their patrol draws or spawn circles are off). Totals:
  exact 2159, ≤1 cm 2984, ≤1 m 3476, 46127 unpaired.
- Cause of the unpaired 30 (measured with ours' randlog vs det-rand): at the puzzle respawn
  (vanilla f160, ours sim f162) the draw states are identical but assigned one call late from
  oilrig_2's crate/barrel groups on. Vanilla's 30-draw `SpawnGroup.Spawn` call s0 4288432117 holds 3
  GetPrefab/GetSpawnPoint pairs and one `DecayEntity.ServerInit`; ours' group 44 (Oil Barrel
  Spawner, tick 2–4, its Range gives 2) draws 2 pairs, so the dock group takes the barrel's third
  GetSpawnPoint state (3258855320) and every later scientist is shifted. Unresolved: why vanilla
  makes three pairs with n = 2 (a probe on `SpawnGroup.Spawn(int)` args / currentPopulation, or
  census tags per group, decides it). This also explains the id offset (one barrel fewer).
- Spawn ports: `GetSpawnPoint` samples a Gen2 prefab's point on the navmesh (2 m; next point on a
  miss; `events_api::navmesh_hit`); `RadialSpawnPoint.GetRandomRotation` drawn pinned (the census
  records it). Neither moved the scores.
- npcw1 on this base: 367/367/352/383/383 with and without the sci2 frame (w0 before the merge and
  the spawn changes: 368/368/354/383/383); tiles 380/80/0, doors 434/18/36/161. Not bisected
  between the merge and the spawn edits.
- Next: (1) the barrel-group pair count above, then re-score; (2) senses for HasTarget; (3) goal 2
  (ghost ships, moving space via navbuild/runtime.rs) and (4) lab-door rotation not started.

## fix-npc21 (as given)

1. Run the world check (`RSF_WORLD_TRUTH` until aac90803 is on master); read `door writes` and the
   `differ:` lines (1062/1188 at f32 first); score tiles with the pruner order (log line
   `navbuild: N static sources (M in pruner order)`). If tiles regress, check leaf matching.
2. Independent navmeshes' `OnTileBuilt` reasserts (or document as a pin).
3. Settle adds (§ fix-npc17 4).
4. Goal 3 (ScarecrowNPC#3's 27.4 damage, td2 Combat split, sd c486, sc dumps 8–10).

## fix-npc22 (next)

1. Merge origin/master once 580428db lands (doornav.json, modvol.json installed; drop
   `RSF_WORLD_TRUTH`).
2. sa's grenade (§ fix-npc21 done): confirm the f486 dud draw is gone (`RSF_NPC_RANDLOG`), then
   find why vanilla's f1904 grenade has no live NPC creator at f1945.
3. Ours-only tiles at f1936/f1969 (rebuild bounds one tile wider); the 2 ours-only door writes go
   with them.
4. `IndependantNavmesh`: extractor dump, registry, tile builds, `RebuildTilesInBounds`' order and
   `ReassertInBounds` (the 599 inert door writes; also oil-rig/lab NPC navigation).
5. Settle adds (§ fix-npc17 4); td2 Combat split, sd c486, sc dumps 8–10.

## fix-npc20 (as given)

1. `SetDoorPolyFlags` (above); check against npcw7's recorded door writes (rsf-nav replay.rs reads
   them).
2. Overlap order: port `BVHPruner`'s overlap walk over the dumped static tree (PHYSICS.md § Pruner
   order) and order collect's statics by it; entities after, then re-survey (scratch
   `npc19/survey.py`, `Q=` quantum env; `npc19/areas.py` per-tile area-62 diff).
3. Settle adds (vanilla f171–573, 44 tiles) as § fix-npc17 4.
4. Goal 3: ScarecrowNPC#3's 27.4 damage (vanilla only, dumps 7–10), td2's Combat split, sd c486, sc
   dumps 8–10. `npc-firstdiv.py` per NPC first (vanilla brain-invoke poses).

## Install at merge

- fix-npc51: `out/truth-stage/npc51/mapspawn.json` → `out/truth/26139947/` (fresh-world map
  entities; save-loading runs never read it).
- fix-npc39: `out/physics-stage/npc39/colliders5.{bin,bv4,trig,root}` → `out/physics/26139947/`
  (the Taskfile physics:bake list + `assets/prefabs/missions/`, same scene dumps; 4156 meshes in
  the bv4). Without it the dungeon cells have no colliders and its scarecrows stay unspawned.

- (installed; old file kept as npcs.json.pre-npc36) fix-npc36: npcs.json `entityZones` (NpcDump.cs) — `out/truth-stage/npc36/full/npcs.json` (=
  the shared one + `entityZones`, jq-checked) → `out/truth/26139947/npcs.json`. Older readers
  ignore the key; without it ghost scientists stay awake and walk.

- (installed) fix-npc35: zone `grid` in npcs.json — re-run `task truth` with the new NpcDump (or add the rig
  grids from `out/truth-stage/npc35/small/npcs.json` by zone `$path`) for `out/truth/26139947/`.
  Older readers ignore the key.

- fix-npc28: `out/physics-stage/npc28/colliders5.root` → `out/physics/26139947/colliders5.root`
  (new sidecar, RSFRSC01; staged `colliders5.bin` and `.trig` are byte-identical to the installed
  ones, `cmp` checked). Older binaries never open it; without it every root scale is one.
- (installed) fix-npc27's `colliders5.trig`.

- `out/vectors/npc24nav/navtiles.jsonl` → `out/vectors/npcw7/navtiles.jsonl` (regenerated by the
  fix-npc24 `navtiles` bin: default records byte-identical, plus 896 independent landings without
  data; older readers filter them out).

- `out/truth-stage/npc22/indnav.json` → `out/truth/26139947/indnav.json` (new file, IndNavDump;
  navbuild reads `<rsf.truth>/indnav.json`, missing = no independent navmeshes).

- `out/truth-stage/npc19/modvol.json` → `out/truth/26139947/modvol.json` (new file, ModVolDump;
  navbuild reads `<rsf.truth>/modvol.json`, missing = no area 62).
- `out/truth-stage/npc17/doornav.json` → `out/truth/26139947/doornav.json` (new file; navbuild
  reads `<rsf.truth>/doornav.json` since fix-npc19, missing = no door gates).

- `out/truth-stage/npc14/small/npcs.json` (npcs.json + `agentSettings`; NpcDump.cs +
  GameAssemblies.props AIModule) → `out/truth/26139947/npcs.json` (only `agentSettings` differs
  from npc9's staged one).

- `out/truth-stage/npc12/entities.json` (entities.json with `recoil` inlined; extractor change in
  PrefabDump.cs) → `out/truth/26139947/entities.json`. `out/truth-stage/npc12/full` = shared truth +
  it (for `RSF_WORLD_TRUTH`/`RSF_REGRESS_TRUTH`).


Nothing new (npcs.json with `dwellings` installed by the coordinator at the fix-npc9 merge).
Keep `out/truth-stage/npc3/bigmap/npcs.json` for monument zones once the loader
takes a second path. The rebuilt truth extractor (defaultDesign) goes out with the next `task truth`.

## Vanilla bugs kept (port as-is)

- `AIBrainSenses.GetNearest`: `num` never updated → last live entity in range, not nearest.
- `AIInformationZone.GetBestMovePointNear(returnRandom)`: index over the 2048-slot buffer.
- `NPCDoorTriggerBox.OnTriggerEnter`: `layer & 17` (a value, not a mask bit).
- `FireBall.UpdateIsStationary`: merge extinguishes the merging fireball, not the merged ones.

## Next, in order

0. § fix-npc14: td2's c123 and sd's c486 poses, sc's dumps 8–10, s2's agent stop after f152;
   `BackgroundTileBuilder` port (runtime tile builds); TD combat targets; crew's next
   divergence (`task bradley:world`, 68/733).
1. World check: § fix-npc6 open items (scarecrow Chase/Attack first; think-queue order probe).
   Zone grid needs the zone's `CellSize` in NpcDump; `RoamAroundHomePoint` too.
2. Brain-host gaps, TODOs in code (NPCS.md § Live brains): ducking (flag only), gestures, safe
   zones, healing, scarecrow melee strike.
3. NPCDoorTriggerBox vectors (probe OnTriggerEnter / TryOpenDoorFor in a tunnel-door scenario).
4. A scenario with a cargo scientist / pet for SetDestination's A* / base-nav branches.

## Gotchas

- First think: `lastThinkTime` 0 → delta = Time.time (every event fires at once).
- Default state is entered inside `base.InitializeAI`, before `PathFinder` is set.
- Wall-clock reads (memory stamps, TimeSinceThreat, think budget, nav delta) are unseedable.
- Probe toml edits only reach a capture booted after them.
- `RSF_NPC_VECTORS` must be absolute (the test runs from the crate dir).
- Most prefabs have empty `designs`: the brain's `DefaultDesignSO` (`defaultDesign`) is the design.
- Out params (SamplePosition's hit) are not recorded: the harness reads them off the next call.
- Invokes only run under lockstep's InvokeHandler: the brain's TickMovement falls back to a
  frame-driven 0.1 s clock without one (`Body::next_move`).
- Capture (~6 min, delete probe.jsonl after): clone
  `cp -a --reflink=always rust-builds/26139947 rust-builds/26139947-npcN`, then
  `SYSTEM=npc-combat PROBES=data/vector-probes/npc.toml OUT=out/vectors/npcN FRAMES=4800
  RSF_PROBE_MAX_MB=5000 SERVER_DIR=… PORT=29620 TAP_BIN=out/tap-bin/npc3 VEC_OUT=out/vectors/npcN/vec
  CAP=3000 PER_SHAPE=40 tools/locked.sh vanilla sh tools/vectors-run.sh`.
- World-check capture: NPCS.md § Live brains.
- Truth: `SERVER_DIR=<clone> RSF_TRUTH_ONLY=npcs DEST=out/truth-stage/… TRUTH_BIN=out/truth-bin-x
  tools/locked.sh vanilla sh tools/truth-run.sh` (+ `SAVE=… SEED=12345 SIZE=1000` or `SEED=2026 SIZE=2000`).
