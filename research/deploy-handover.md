# deploy1 handover — small deployable families

Branch `fix-deploy1` (worktree /srv/agents/work/rf-deploy1). Order: signs, doors, farming, vending,
racks, traps, ovens (task brief). Queue: `rsre queue 26139947 <system> --repo <worktree>`
(`DOTNET_ROLL_FORWARD=Major`); without `--repo` it scans the main checkout.

## Done

### Signs (checkpoint 1)
- `rsf-deploy/src/signs/sync.rs`: sync vars of Signage/PhotoFrame (EaselId 0), OrnateFrame
  (FrameText 1, TextColour 2), ShutterFrame (IsShutterOpen 1): setters, `__GetWeaverID`,
  WriteSyncVar (+ base), Write/ReadAutoSaveSyncVars, AutoSave/AutoLoadSyncVars, OnSyncVar,
  OrnateFrame.ServerInit/SetFrameText/SetTextColour, ShutterFrame.RPC_ToggleShutter/OnFlagToggled.
  `Env::queue_sync_var` = BaseEntity.QueueSyncVar.
- `content.rs`: Signage/CarvablePumpkin.ServerInit, Signage.PostInitShared.
- Server: `deployable/signs/sync.rs` (Restored `syncVars` = vars + `_autosaveBuffer`, layouts,
  `edit` → `entity::sync_vars::queue`), `frame_io.rs` (SpawnIOEnt link via children::spawn_for,
  ShutterFrame/FlagTogglePhotoFrame.Save simpleUID), `decor.rs` SkullTrophy.Save,
  RPC_ConfigureFrame now sets the vars, RPC_ToggleShutter routed.
- Tag hygiene: rsre reads only the first `/// port:` token per line — `A / B / C` tags counted
  only A. Split into one line per class (signs). Other families likely have the same (farming:
  `GrowableEntity.Save (+ GrowableGenes.Save)`): check before porting anything.
- Vectors: data/scenarios/signs.txt (+ ornate/scrap/light-up frames), data/vector-probes/signs.toml
  (sync var probes); capture `v.sh signs 800` (clone 26139947-deploy1, port 29840,
  TAP_BIN out/deploy1/tap-bin). rsf-deploy vectors 951 pass / 0 fail (signs 114).
- Regress (filtered, -j 2): building-demolish-s1 168, build2-portal 46, alloweditems-crateuid-s7
  50, attacked-fireball 36, clocks-s5 52, inventory-openlootpanel 168, siege-wire-s4 89,
  netvis-reconnect 72, ai5-roam 0 — all at their ceilings, none moved.

Pushed f9e81d53 (landed on master, batch 70).

### Landmine hatchet divergence (checkpoint 2)
- Not a trap port bug. Ours' second `TakeDamageHit` was a pinned "immortal bite" (animal 28852,
  140 m off): `tools/replay/src/animals.rs` read vanilla's god-player hit from the landmine's
  explosion as a bite after an unrelated montage. Fix: a hit in an explosion effect's frame is no
  bite (`animals_classify.rs` `is_explosion`; Landmine/TimedExplosive.Explode run the effect right
  before RadiusDamage). A distance gate was tried and fails: vanilla's god bot takes hits pinned as
  bites with every montaging animal 50–250 m off (ai8-hunt worse 11>9); those belong to animals.
- Regress: io-devices-s10 differ 1→0; ai12-hunt 11, ai8-hunt 9, ai9-bears 27, combat-bites-s4
  144, combat6-bites-s25 33, ckpt-hunt-r2 2, inv5-beartrap-s31 55 — unchanged.
- Tag splits in traps and doors only (main: leave the rest, the speed session rewrites them).
- Doors: remaining queue is nav-gate/collider (npc/navbuild's), skipped by main's decision.

## Farming (checkpoint 3)
- Ports: GrowableEntity.SetGrowing (`farming/invokes.rs`, replaces start_run_update; `false`
  cancels), SunRaycast() split out of CalculateSunExposure (`rsf-farm/exposure.rs`),
  get_currentStage tagged. `farming/watch.rs`: seasons/underWater/terrainTypeValue settable for
  server vectors.
- Vectors: farming scenario recaptured on the clone; +302 rsf-farm vectors appended (replacing
  lost coverage). Probe graph gained `planter`: GetPlanter's cache names a planter while
  `parentEntity` is still 0 (8 false fails before). SunRaycast(Vector3) stays a leaf (skip).
- SetGrowing server vectors (2, pass) needed a local `invokes = true` override: `probes-gen`
  sets invokes=false because packets miss FacepunchBehaviour Invoke* (reported to main).
- rsf-farm vectors 679/0 fail; server 87 pass / 14 fail (turrets, repair, cargo — none farming).
- Left: PlanterBox SplashableGrid hooks (registry), Climate.FindBlendParameters, DeepSeaManager.

## Vending (checkpoint 4)
- set_PendingItemId: a change goes out at once as `SyncVar` (var 0, NetOnly; vending auto-saves
  none) — ours never sent it. Known order gap: vanilla's flag update precedes the SyncVar/RPC in
  Set/ClearPendingOrder; ours applies flags after `with_machine` returns.
- `vending_guard.rs`: purchasingPlayers (customer panel), PlayerStoppedLooting (empty flag,
  pending order cleared, purchaser removed), CanAcceptItem at `loot::deposit::move_to_loot`,
  CanMoveFrom at `loot::panel_move` (toast). Before: customers could put items in and take
  stock out of any machine. TODO RentableShop intruder pass, other `ICanMoveFrom` types,
  ItemCmd's CanMoveItemsFrom (drop from a loot panel).
- Stats panels were answering empty: GetProto/GetRecentPurchases/GetBestSoldItems/
  GetMostRevenueGeneratingItems/GetPeakSaleHourTimestamp + customers (`rsf-deploy
  vending/history.rs`, LINQ stable order, checked sums → kick). InstallDefaultSellOrders tagged.
- Vector-Skip: CanAcceptItem, CanMoveItemsFrom, GetEntriesProto (see commit); unit tests
  instead. Follow-up (main): once harness3 lands (records return values), capture
  GetEntriesProto vectors and drop its skip. Regress clocks2-vending-r1 0, inventory-openlootpanel 165, netids-containers-s30 45,
  clocks-s5 41, netvis-reconnect 71, antihack3-utf8tp-s8 32 (all pass).

## Racks (checkpoint 5)
- Queue: WeaponRack.SpawnLightSubEntities and HitchTrough.ServerInit's fresh spawn are the
  children system's (truth templates, `children::spawn::spawn_for`). Ported: HitchTrough's
  load path (`racks/trough.rs`: a loaded trough without a LiquidContainer child respawns it,
  `children::spawn::spawn_class`), WeaponRack.ClearGridCellContentsRefs split out (rsf-deploy
  grid.rs). TODO AttemptToHitch (hitching unmodelled). HeldEntity visibility,
  SendUpdatedInventory, GetInheritedDropVelocity: shared core, left.
- Regress pass: vehicles2-horseupdate 51, vehicles3-horsedecay 0, clocks-s5 41,
  netids-containers-s30 45, clocks2-vending-r1 0, siege-wire-s1 47. rsf-deploy vectors 951/0.
- Proved on vanilla (main's ask): `data/scenarios/racks-saves.txt` (tr1's storage killed) →
  det-end.sav; a second vanilla boot of it (SAVE=, map beside it) respawns it in PostServerLoad;
  ours' `statediff --roundtrip` of the first save vs that second save: the respawned
  `hitchtrough.waterstorage` (vanilla 4781, ours 4787) has equal leaves but the net id (parent
  tr1, pose, IO input, container); tr0's kept storage pairs equal. The rest of that diff is boot
  respawns (crates, boats) with other ids. Out: out/deploy1/trough/.

## Corpses (traps queue)
- BaseCorpse.ResetRemovalTime(Single)/() and RemoveCorpse: removal was a plain `Invoke::Kill`; now
  `Invoke::RemoveCorpse`, which a looted (Open) PlayerCorpse answers by re-arming
  (LootableCorpse.CanRemove), and `ResetRemovalTime()` takes the NPC corpse's npccorpsedespawn
  (corpse_loot's end-of-loot reset used corpsedespawn for NPCs). BearTrap's radial reset and
  replay's pinned corpse despawns use it too.
- Traps queue else: ConstructionSkin.DetermineConditionalModelState / SetConditionalModel are
  building's (not traps').

## Ovens (checkpoint 6)
- ElectricOven.ServerInit (`oven_model::electric_server_init`, from `children::spawn_for`): links
  the template IO child + SendChangedToRoot(force). Bug fixed: spawnedIo was linked lazily on the
  first cook-model call, so a fresh furnace's snapshots/saves sent simpleUID 0.
- ElectricOven.Load (saved simpleUID at restored ServerInit), ElectricOven.Save /
  BaseOven.SaveVisualFood split out of BaseOven.Save (base/oven.rs).
- Tests: tests/server/tests/base_oven_electric.rs (fixture data/electric_furnace_fixture.json,
  filtered from truth entities/components).
- No port fn (implicit): BaseOven.DoServerDestroy (despawn drops `Oven.queued` and splash
  `Registered`); BaseOven.OnParentChanging (ours' splash grid reads live positions, so the
  static/mobile re-register is moot; a static entity's stale registration position isn't modelled).

## Doors b (a)+(b): collider groups (pushed 27b0e51e)
- Bake: `.door` sidecar (`rsf-physics library/door_groups.rs`, RSFDOR01) = closed/busy part
  indices; colliders5.bin/.bv4/.trig/.root byte-identical to out/physics (sha256 checked). Staged
  bake: out/physics-stage/deploy1/26139947/ (main installs `colliders5.door` beside the live one).
  `task physics:bake physics:bv4 PHYS_OUT=… RUST_SERVER_DIR=…`; the task now passes `--build`.
- Server: `base::door_colliders` (UpdateColliderStates); grouped doors by flags at spawn and on
  change, others keep all-or-nothing. Test: tests/server/tests/base_door_groups.rs.
- Known gap (PHYSICS.md § Door collider groups): non-entity readers keep slats always solid.
- Regress 10 entries, installed vs staged bake: identical, 10/10 (no entry has a garage door).
- Landed batch 94 (master ea96c3e8); colliders5.door installed.

## Doors e: open poses (pushed 8911fd36)
- truth `doorposes.json` (tools/truth DoorPoseDump.cs, `RSF_TRUTH_ONLY=doorposes`; staged
  out/truth-stage/deploy1/) → `physics:bake --door-poses` (`DOOR_POSES`) → `.door` RSFDOR02 poses
  (`library/door_poses.rs`); server `door_colliders` instantiates parts in the flags' pose.
- Key: per level (name, earlier same-named, all same-named), collider ordinal over kept colliders;
  layer+shape must agree. 367 paired, 0 unpaired, 0 duplicate-name keys (PHYSICS.md § Door poses).
- Staged bake out/physics-stage/deploy1/26139947/: .bin/.bv4/.trig/.root cmp-identical; .door
  68396 B (installed 296). Main installs doorposes.json → out/truth/26139947/ and the .door.
- Landed batch 104; its install broke 3 entries (batch 105), backups restored (.door = RSFDOR01).
- Fix (e2): vanilla probe (truth doorsettle.json): a door restored Open keeps the pose
  PostServerLoad's snap leaves after Door.InitializeNavGate (cache miss/hit per prefab); ported as
  `door_colliders::{NavGateCache, Leaves, server_init}`, dump states loadedFirst/loadedCached.
  Closed poses kept: door 1645's posed Closed leaf = vanilla's runtime bits exactly (rest is not).
- Accepts (main), vanilla-exact leaf, ours' consumer diverges:
  building-demolish-s1 / inventory-openlootpanel: door 1645 (door.hinged.industrial_a_c) leaf at
  t≈1800000035.537: ours' `Door.DoSimpleUpgrade` IsVisible(3.0) passes on the exact closed bits
  (rejects on rest bits, as vanilla), so the extra client_domugshot's cause falls to the scrap-heli
  NoClip line (identical in both runs). inv5-beartrap-s31: metal_detector_source validate
  raycasts/line_of_sight near the same leaf (missing cl_updatenearest).
- Gap: Busy holds the target pose. Next: (c) Door.OnObjects + push boxes, then (d).

## Doors c: Busy clips + push boxes
- truth `doorpush` (DoorPushDump.cs/DoorPushTables.cs, `RSF_TRUTH_ONLY=doorpush`, 45 s of frames)
  → doorclips.json (`truth::door_clips`, Busy = the animator state's length) + doorboxes.json
  (`truth::door_boxes`, box poses by normalizedTime). Staged: out/truth-stage/deploy1/push/;
  trial truth dirs out/truth-stage/deploy1/clips (A) and pushtruth (B). Main installs both json.
- A (clips): 10 door entries pass (3 accepted ones need RSF_REGRESS_COLLIDERS = the staged .door).
- B (push): rsf-deploy `doors::push`, server `base::door_push` + `door_env`; state on DoorState
  (no new component/Invokes: archetype order). Vanilla vectors: data/vectors/Door.{OnObjects,
  EnableVehiclePhysBoxes,DisableVehiclePhysBox,StopCheckingForBlockages}.jsonl (doorpush.txt).
- Gaps: no world check of doorpush.txt yet (vanilla reverses d2 only; d1's driven car misses);
  reverse-way clips reuse normal poses; contents per owner entity; SmallRamp no boxes.
- Batch 114 fix: the e2 `.door` broke master's reader (unknown state 3/4) → load poses moved to
  `colliders5.dorl` (RSFDLD01); readers skip unknown states. weaponmod 99→100 was e2's
  NavGateCache resource + Leaves insert (spoil round robin moved), now `nav_gate_miss` + a
  DoorState field. Re-staged bake out/physics-stage/deploy1/26139947: install `.door` AND `.dorl`
  (.bin/.trig/.root/.bv4 unchanged). Master's binary on it: 4/4 pass, no ERROR.

## RoomOcclusionManager (doors queue d: write-up, not ported)
Server-side interior occlusion. It partitions player bases into rooms bounded by building faces,
with doors and windows as portals (RoomSolver, RoomSpatialIndex, RoomExteriorIndex,
RoomEntityBridge). RoomNetworkGroups gives each room a network group, and RoomOcclusionDelivery
subscribes players to the rooms visible through open portals, so entities inside closed rooms
aren't networked to outside players. It does affect network visibility, but only when
`room.occlusion` is 2 (enforce). 1 is shadow mode (computes and logs, hides nothing); 0 is off and
is the 26139947 default (truth convars.json), as on any server that doesn't set it.
Door.OnFlagsChanged → OnPortalStateChanged always bumps the static `PortalStateVersion` (no other
effect when off). OnPortalOpened repartitions and flushes nearby players only when the partition
is active and `room.occlusion_door_immediate` is on (default true). Size: 13 classes, ~3.2k
decompiled lines (RoomOcclusionDelivery 652, RoomNetworkGroups 616, RoomOcclusionManager 554,
RoomEntityBridge 411, RoomExteriorIndex 302), plus hooks in BaseEntity and BasePlayer and the
`room.*` convars. Porting it only matters for servers that set room.occlusion 2. A separate
project: the partition solver, a group allocator and a subscription path beside the
`occlusion/` grid.

## Deferred (signs)
- `EntityFlag_ToggleNotify` wiring (IO child flag → OnFlagToggled; FlagTogglePhotoFrame flags):
  needs a hook on the child's network update with the component's flag mask; ~1 file.
- DoServerDestroy/RemoveFromEasel/get_parentEasel: needs EaselDeployable `paintable` (easels
  unmodelled). FishMount.Save: `currentFishItemIndex` needs ItemModFishable data (truth dump).
- `_autosaveBuffer` grows at the setter in ours, at the next save in vanilla: differs only when
  two edits fall between saves (stale tail bytes).
- PartyBalloon.RPC_ConfigureBalloon sync vars (not in the census).

## Files read (facts)
- out/decomp/…/Signage.cs:30-130 (EaselId setter/QueueSyncVar), :470-560 (ServerInit, Save,
  DoServerDestroy), :680-790 (sync var methods; ShouldInvalidateCache id 0 true).
- OrnateFrame.cs:128-304 (ServerInit TextColour black; vars 1/2); ShutterFrame.cs:140-304
  (SpawnIOEnt !isLoadingSave, var 1); FlagTogglePhotoFrame.cs (SpawnIOEnt, Save simpleUID).
- BaseEntity.cs:3723-3830 (QueueSyncVar → WarmupSyncVars Invoke 0.0333, packed send),
  :4941 (AutoSaveSyncVars when baseEntity), :5070 (AutoLoadSyncVars); SaveRestore.cs:231-262
  (Spawn before Load on load). ExactArrayPool.cs (exact sizes). NetworkWriteEx.cs (WriteObject
  encodings); Facepunch.Network NetWrite.cs:232-400, NetRead.cs:151-393.
- SkullTrophy.cs:44-62 (network-only names), Item.cs:437 (GetName).

## Doors d: stick bones + ReparentDisabledExplosives (fix-deploy2)
- truth bones.json (BoneDump.cs) gains per-bone colliders (DoorPoseDump keys) + Door
  closedRoot/busyRoot; staged out/truth-stage/deploy1/bones/. `physics:bake --bones` → `.bone`
  (RSFBON01, library/part_bones.rs). Staged bake out/physics-stage/deploy2/26139947 = installed
  files + colliders5.bone (.bin/.trig/.root cmp-identical; .door copied from installed).
- Server: children::bone_id (hit collider → bone part by equal AABB), DoStick parents on it via
  parenting::set_parent; base::door_reparent on Open|Busy changes (only the 3 garage doors have
  root bones). Test: base_door_groups `a_hit_collider_names_its_bone`.
- Regress 10 (explosive/door entries): identical installed vs staged, 10/10 (none sticks to a bone).
- Vectors: tap `rsf.stick` (ScenarioStick.cs) + data/scenarios/stickbones.txt (C4 on a wood
  door's hinge, a garage door's ClosedCollider; open, close) → data/vectors/server/stickbones.
  Run on the staged bake: `RSF_VECTORS_COLLIDERS=out/physics-stage/deploy2/26139947/colliders5.bin`
  (or the gate's RSF_REGRESS_COLLIDERS). FindBoneID 3 pass + S1; Reparent 2 pass + S1 + S2
  (known.txt); DoStick skips (hadRB/rb*: Rigidbody props not modelled).
- Loaded C4: `stick::server_init_loaded` (fuse + saved parent/bone), `explosive::save_disk` (freq).
- Gaps: bone poses are bones.json rest poses: an open leaf's or animated slat's bone doesn't move
  (S2: local pos after a reparent onto a slat differs); a hit on body/staged-mesh placements stays
  `closest`; a pre door mid-animation loses Busy (S1); no regress entry sticks to a bone (needs
  a botfarm session).

## Doors e: TimedExplosive.PostServerLoad re-stick (fix-deploy3)
- `stick::post_server_load` → `restick` per loaded stuck explosive (net id order; skipped on a
  live window save): `DoStick(position, forward, parent, null)` → bone `closest`.
- Vectors: data/scenarios/stickbones-load.txt boots SAVE = the stickbones det-end.sav (staged
  beside the m2 .map: out/vectors/deploy1-stickload-save/) → data/vectors/server/stickbones-load;
  both run, known S2 (#0 hinge) / S3 (#1 3 ulps). Watch fields added for its closure:
  watch/explosive.rs (TimedExplosive prefab consts, truth `ExplosiveConsts`), watch/combat.rs
  (lastDamage, lastDealtDamageTime, markAttackerHostile), entity.rs `<OwnerID>k__BackingField`;
  statics RFManager min/maxFreq, SeismicSensor.MaxRange, World Seed/Salt/Procedural;
  GlobalNetworkHandler.server / ResourceDepositManager._manager excluded (singleton refs).
- DoStick vectors now run: `hadRB` is a watch field (Body.had_rb, set by `stop`); rb*/predictedBody
  are state-excluded (exclude.txt: prefab Rigidbody constants). #3 S2 (hinge rest pose 1.1° off),
  #5 S3 (1 ulp local rot.z). DoStick stores its LookRotation (StoredRotation) before SetParent.
- Install: bones.json → out/truth/26139947/, colliders5.bone beside colliders5.bin.

## ReactiveTarget knocked-down colliders (fix-deploy4)
- truth `TargetPoseDump.cs` → targetposes.json (staged out/truth-stage/deploy1/targets/): both
  target prefabs, colliders upright/knocked. `physics:bake --target-poses` → `.targ` (RSFTRG01):
  2 prefabs, 9 parts paired, 0 unpaired. Server: `deployable::electric::target_colliders`
  (placement in `entity::colliders`, re-place on an On toggle from `base::on_flags_changed`).
- Staged bake out/physics-stage/deploy4/26139947: bin/trig/root/door/dorl/bone byte-identical to
  installed; only `.targ` new. Bake it with `--door-poses out/truth-stage/deploy1/doorposes.json`:
  the installed `.dorl` came from that file, out/truth's doorposes.json has no loaded states.
- Test: base_door_groups `a_target_posed_part_follows_its_on_flag`. Vector-Skip trailers (collider
  Transform state, Door precedent). Regress 8 installed vs staged: identical, 8/8.
- Gap: `movablePlayerForceTrigger` SetActive not modelled (TODO in target_colliders.rs).
- Landed batch 144 (master 6ca67678); .targ, doorposes.json, targetposes.json installed.

## Doors f: animated bone poses (fix-deploy5)
- `door_colliders::bone_pose`: a door bone whose part has a `.door` chain for the current state
  (closed too) sits at that chain, folded like the colliders; else bones.json's rest pose.
  `parenting::bone_pose` uses it (unless ReparentToTargetBone redirects); `refresh_bone_poses`
  re-reads stuck children's `BonePose` after a door state change (after ReparentDisabledExplosives:
  vanilla's animator moves the bones from the next frame).
- `door_colliders::server_init`: no load pose under `SpawnPins.live_save` (a live window's doors
  were animated live; PostServerLoad's snap is a boot effect). Needed for the open-leaf vector.
- Vectors: new data/scenarios/stickbones-open.txt (C4 on an open wood door's hinge, close, open)
  → data/vectors/server/stickbones-open (vanilla capture). S2 gone: stickbones #3/#22,
  stickbones-load #0 and stickbones-open #6 are S3 (ulps); full run 720 pass, 235 known, 0 fail.
- Test: base_door_groups `a_leaf_bone_follows_the_open_pose`. Regress 10 door entries 10/10.
- Gap: while Busy a bone holds the target state's pose (vanilla sweeps it, the colliders' TODO).
- Landed batch 147 (master 8945f84c).

## Doors g: Busy sweep (fix-deploy6)
- Scope finding: live, a flag change only sets the animator's Open bool; Unity's frames step it
  (init alone snaps with Update(0)+Update(20)). So "pose t s into the swing" is the dump's
  `Animator.Update(dt)` from the start snap; AnimationClip.SampleAnimation would skip the state
  machine (transitions, the wood door's 0.2 s delay and 95° overshoot/settle).
- truth `DoorSweepDump.cs` → out/truth-stage/deploy1/sweeps/doorsweeps.json (73 MB, 80 doors, dt
  1/30, samples ≈ doorclips length + 1; full length: arctic garage open 547, NMS_hatch 583; a
  3 s still exit, since small_ramp close idles 2.2 s first). Bake `--door-sweeps` → `.dswp` (RSFDSW01, 6.1 MB): 80
  prefabs, 285 colliders paired, 1 unpaired (bankheist door.vault.static). Staged bake
  out/physics-stage/deploy6/26139947: every other sidecar byte-identical; only `.dswp` new.
- Server: `door_colliders::swing` (t = clip − (busy_until − now)), parts and bones blend the
  samples; `door_model::tick` re-places a sweeping door's colliders and bone children every frame.
  Without `.dswp` nothing changes.
- Split for the 300-line rule: library/instantiate.rs (from mod.rs), bin/rsf-physics/report.rs.
- Test `a_swinging_leaf_is_part_way_while_busy`; door regress 10 installed vs staged identical
  No vector can check mid-swing (S1). Cost: `perf stat -e instructions:u`, installed → staged, +0.06–0.11%
  (inv3-pickupeat, clocks2-warp, building-demolish); the earlier ~3 s wall gap was box contention.
- Gaps: blend approximates the curves; closing from reversed open holds the target; Unity's
  frame phase (animator after Update) not modelled; each sweep starts from the previous one's
  leftover animator state (dump order open, close, reverse).

## Relations probe pin (fix-deploy7)
- The "NoClip-vs-door" mugshot lead was the RelationshipUpdateQueue phase: hunt-era captures lack
  ClockTap `relations`, so ours ran its own phase (x.12 vs vanilla x.85) and sampled a turning bot's
  yaw differently (WantsMugshot facing). Visibility passed on every pair; colliders not involved.
- Pin `clock_ticks.relation_probes` (tools/replay probe_relations.rs → clocks::relation_probe_runs):
  vanilla's UpdateAcquaintancesFor probe records (user, deltaSeconds, pins' clock), only when
  ClockTap `relations` is absent. Gap: no realtime, so `lastSeenTime` is ours'.
- 46 entries use it (source has the probe fn, rand.jsonl no `relations`). building-demolish-s1
  differ 165 → 136; every mugshot pair count matches vanilla but bot3→bot1 (one extra first run).

## Late group-switch pins (fix-deploy8)
- bot3→bot1 extra mugshot: bot3's 5 s UpdateNetworkGroup invoke (scheduled at the respawn
  ServerFall MovePosition, as in vanilla: repro r1 with TryScheduleUpdateNetworkGroup probes,
  `out/deploy1/grp-probes.toml`, 0/54 differ) ran 5.00 s on; vanilla's 5.67 s on wall stamps:
  Time.time lag, and hunt-1 has no `tt` to warp it. Occlusion admission not involved.
- `group_pins::pinned_switch`: without `frame_origin`, a pinned switch up to half the invoke delay
  late is the invoke's run, unless the player hadn't finished loading. s1 differ 136 → 129,
  social-relationships-s2 241 → 231.
- netvis-reconnect user 1 cause back (missing spawn generic_deploy), accepted: the switch now
  runs at vanilla's (subscription step 0.284 / ours 0.285 s, `replay groups --steps`). The kit
  give before it lands in the reconnect join group, which differs (vanilla g272975081, ours
  g272762116): ours sent the old belt generic_deploy 37503 while loading, vanilla the new kit's
  37457 at 0.2408. Root: ours misses vanilla's Gen2 State_AnimalBite.DoDamage (attacker 26361,
  35 dmg) at tap −5.141, so no death / RespawnAt UpdateNetworkGroup / 5 s ServerFall switch;
  join-time group logic matches. Follow-up fix-deploy9 (the bite). Decoders: scratch ents.py, grpchg.py.

## Player bite victim (fix-deploy9)
- The bite pin fired (trace: State_AnimalBite.DoDamage at 64.50 / 67.51) but `animal/bite.rs`
  `target()` took the userid's lowest-id player: hunt-2/s28 user 1 owns 33109 and 35714.
- Pins now carry `victim` (probe HitInfo.Init target; a saved player keeps its id) and `pos`
  (vhitPosition) on player bites (tools/replay probe_bites.rs); fallback nearest `pos`.
  netvis-reconnect differ 68 → 42 (17 causes gone; the fix-deploy8 accept is moot there).
- Batch 171 failed on tests/server animals.rs (BitePin literal lacked `victim`): clippy
  `--all-targets` passed before master added that test; prepush now also builds `--test server`.
