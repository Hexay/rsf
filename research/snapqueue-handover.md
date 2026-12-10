# SnapshotQueue / in-frame send order (fix-snapqueue, rounds 9–9n)

Landed results, newest last; details live in each round's commit message (`git log --grep <branch>`).

## Send order and caches (landed)
- NetworkQueue already exact: matches System.Core `HashSet<T>` slot/free-list behaviour
  (out/snapqueue/hashset/System.Core.cs:67-86, 241-320, 815-879) and BasePlayer.cs:71-131, 5018-5060.
- Chain order (49e0719ea): `entity_updates::classify` builds BuildSnapshotDependencyChains' chains
  (BasePlayer.cs:5121-5196): dict chains (has children, or parent earlier in batch) in insertion
  order, then childless singles. Metric `tools/orderdist.py` (docs/net/CAPDIFF.md).
- Platform parenting (72e208613): a TriggerParent'd player's platform counts as parent.
- fix-heldchild: CanUseNetworkCache is false for authLevel != 0 (BasePlayer.cs:10035-10053) on NPC
  players too, not only `Player`.
- fix-chain4: a pinned NPC step sends its queued descendants as its chain (`puppet::deliver_chain`);
  SnapshotQueue excluded (subscription batches send children without root).
- fix-chain5: child first send recorded before npcs.rs' "parent seen" filter; per-join "ahead of
  parent" pin v2 (`NpcPin::ahead`, `Groups::move_next_to`). Join order = ListHashSet over
  group.networkables (BasePlayer.cs:4850); a child gets ahead only via Remove moving the last member.
- Warm caches (fix-chain6/7/8): `warm_caches` pins vanilla's first unordered `Entities.entity` per uid;
  `warm_cache::install` fills NetCache; `match_aside` moves a pin to ours' aside entity (id >
  `NetIds::ASIDE`) of the same prefab within 0.01 m, one-to-one only.
  Gotcha: under `#[serde(flatten)]` JSON map keys stay strings.
- Pre-window entities (fix-prewin-ents): `pin_live` ROOTS adds SurveyCrater, PooltableMountable,
  CollectibleEntity. Pinning every unsaved snapshot made 20/21 worse.
- Junkyard trucks (fix-trucks): 4 pre-window + 4 timed (ShredableSpawner SpawnRepeating);
  `spawn_group::pinned::POSED` places both and adopts them into the group. Dropped pins log
  `pins: dropped <uid> <prefab> at <at>: <reason>`.
- fix-playersave: `save_persisted` writes persistantData/reputation; pins `player_view_angles`
  (wire-only, `PreWindowView`) and `player_missions`.
- fix-magnetcrane: CraneSpawner crane is `POSED`; `vehicle::crane_params` ports
  `InvokeRepeating(UpdateParams, 0, 0.1)`.
- fix-ramleave: `saved::probed_despawns` adds DroppedItem.IdleDestroy runs with no client subscribed
  (no EntityDestroy on the wire). Steps from `replay groups --steps` are send clusters; read the
  enter/leave lists.
- fix-chicksubs (wave 22): parent-balloon sleeper 23977 saved in a stale group; vanilla's pending
  UpdateNetworkGroup ran offline before the join. `group_invokes::loading_switch` pins it,
  `group_pins::seed` seeds an offline sleeper.
- fix-inwinroots (wave 22): thrown-rhib-s2 trailer; only pins.json differs.

## Round 9n (fix-corpsemark, fix-readyflood)
- `tools/dropcensus.py`: a dropped pin is missing only without a counterpart (uid, idmap, same prefab
  within 1 m). Marker gaps were aside-id artifacts; player_corpse misses 23 → 13 on proof-cs.
- Uid-shift corpses are downstream of combat-kill-s3's extra death (FrameGrid table below).
- combat-kill-s3 kick reasons: vanilla's OnNetworkMessage flood gate (1/s for user info, Ready,
  DisconnectReason; maxpacketspersecond_* else; counted after the handler, never World) and
  ClientReady's Welcoming check before the read. Fixed on fix-readyflood (`conn/flood.rs`).

## Bandit sentry (fix-sentrywake)
- Restored turrets without lockstep were inert: `autoturret::schedule::server_init` returned for
  every restored turret. Now only lockstep (vanilla's boot draw) or ClockTap replay skip it. Otherwise
  the turret schedules its own dues from an unpinned phase (TODO(exact): vanilla drew it at boot,
  before the save). That phase comes from its own sim stream, `AutoTurret.ServerInit.restored`. Sim
  streams are keyed by site, not key; sharing the site's stream shifted an in-window turret's
  SendAimDir phase (vehicles-ramupdate #91). hackcrate-hackprogress: too_far 193 → 52, differ 24 → 8, and 37409 dies to
  sentry 1393. probes≠ rose 145 → 1558: BallistaGun/mortar ulp diffs are now reached.
- AimConeUtil probe site: `weapons::launcher::aim_cone_direction`. Custom probe config:
  data/probes.toml plus that Port, passed with `--probes`.
- UpdateAiming is ported (`clocks/sentry/geom.rs::update_aiming`, Brain `gun_ws`, Sentry `gun`).
  The gun lerps with Mathx.Lerp only while `!=` (Unity eq, dot > 0.999999), so it rests at a
  history-dependent residual. turret-hostile-s7 inputVec.x for vanilla/ours: 0.11306/0.11317,
  0.10133/0.10160, 0.11478/0.11322 (it was a constant 0.11588). The wall-clock residual stays
  (main: don't tune). Measure on a det scenario once fix-det has the det kind.
- TODO(exact) in geom.rs: Merged rigs lerp the pitch's local rotation, and Separate rigs take the
  initial rotations as identity.

## TinCanAlarm (fix-tincan)
- `deployable/electric/tin_can.rs`: the state lives in the `Restored` record's `tinCanAlarm` (the
  racks' pattern, DEPLOYABLES.md); Save writes it. OnGroundMissing kills (Gib) on the can's watch,
  else CutWire (RPC_TriggerAlarm, endPoint 0, update); OnAttacked (damage, not Heat) triggers.
- Watch 0 is the can's `groundWatch`, 1 the `wireGroundWatch` ("EndPoint"). CutWire deactivates the
  wire tip's GameObject, so its GroundWatch stops running (BroadcastMessage skips inactive ones):
  `GroundWatchFails.1` marks inactive watches. Without it ours re-alarmed every check.
- Not ported: the trip volume (OnObjectAdded on BasePlayer/Door/BaseNpc/BaseNPC2/BaseVehicle/
  Elevator/Lift, 1 s debounce per entity), ThrowLoadedItem, RPC_SetEndPoint re-arm. Remaining misses
  are trip cases: clocks5-hunt-s1-tt #66/#67, combat6-bites-s25 #104, world-paint #128.

## Round 9o (fix-spawngroup, fix-killregroup)
- fix-spawngroup (5ddf23189): SpawnNewPlayer goes Limbo → cell → Limbo (`respawn.rs`
  `update_network_group` before `player_init`); its 4 relabels are owner fix-snapqueue.
- clocks-s5 relabel: ours' realtime runs 0.44 s short between conn 2's first tick and its teleport
  (1.911 vs 2.349 s), so ours stays in UsedAdminCheat's 2 s window and accepts a too_far tick.
  ShouldIgnore's stamp is vanilla's; handed to fix-clocks.
- fix-killregroup: `kill_regroup` regroups a dying player too (DoServerDestroy's SetParent(null) →
  UpdateNetworkGroup); viewers outside the new cell get one destroy, not the Kill pair.
  Accepts: gather8-mutate-s5 (vanilla's occlusion destroy before the kick is missing),
  clocks5-hunt-s3-tt (ours' wounding death lands ~3.9 s late, after the client's respawn).
- NaN teleports end at the origin in both. In probes, `SendNetworkGroupChange` at depth 2 under
  `BaseNetworkable.Kill` marks the regroup.

## Needs FrameGrid capture
s7/s38 have no `frames` records but an unbroken `needs` chain, so fix-clocks' derived grid covers
them (out/clocks/needschain.py); combat-kill-s3 has neither and needs a recapture. Branch
fix-groupsched 670051ee8 stays unpushed (steers toward the recording).

| Entry | Capture source | ClockTap | Divergence |
|---|---|---|---|
| alloweditems-crateuid-s7 | out/botfarm/hunt-9/s7 | yes (72021 clock recs, needs chain) | user 1's turn invoke ran +5.013 s in vanilla, +5.000 in ours; chain blocked the 19.307 turn, missed the 24.317 switch |
| combat4-climate-s38 | out/botfarm/hunt-6/s38 | yes (65961 clock recs, needs chain) | chicken 28158 switch 12 ms before conn 8's leave in vanilla, 1 ms after in ours |
| combat-kill-s3 | out/botfarm/hunt-1/s3 | no | 3 ticks in 0.7 ms finalized in 3 frames (vanilla: one, GatherPlayersToFinalize sums TickDeltaTime): EV dt 0.0007 s, vy -30 → fall death at disconnect (44.46), +4 uid shift |

## Open
- Cratemarkers (main: log, don't do): 2 unmatched pins per entry, vanilla 23056/23646 cached at
  (0,0,0) vs ours' 2 aside cratemarkers; `match_aside` would need a pose-free match.
- server_clearmapmarkers: vanilla destroys a player marker (destroy(other)) ours doesn't, in
  metab-lifestory-s3 (4.971 s) and vehicles-ramupdate (4.782 s, first divergence).
- Dropped pins: timed snakes/barricades/sharks (ROOTS is boot-only).
- siege-s7: 3 collectables fail `place()` silently ("pins: 2488/2503 placed"); unsent children
  auto-s12 flashlight 31476, world-paint ptboat 50cal 38101.
- auto-s12 29182 still goes ordered once with its slot ahead; siege-s7 orderdist +36 pairs.
- Dismount view_angles (queue 4b): ours zeroes them; vanilla's DismountObject/SetMounted path.
- New in-window players' reputation (`RelationshipManager.UpdateReputations` → -1; main routed it).
- Vanilla destroys 2 chicken corpses ours doesn't (drops-backpack-s21, inv2-sash-s28); main routes it.
- AntiHack too_far force-loop cluster (owner fix-snapqueue, next): ~910 differ over 149 entries
  (rf-metabpin out/metabpin/causerank.txt); split ours-rejects-vanilla-accepts from downstream.
  Earlier sightings: hang-spread-s29 #24, netvis-reconnect #20. Clock inputs go to fix-clocks via main.
- Occlusion doesn't hide a player that jumps to the origin (gather8-mutate-s5, owner fix-snapqueue).
- Wounding death ~3.9 s late in clocks5-hunt-s3-tt (rsfbot3, 33555), so the client's respawn is
  ignored (owner fix-snapqueue, after too_far unless it feeds it): check WoundingTick's duration
  draw and cadence (calldiff if probed, else rsre xref + randdiff).
- ai8-herd 31029 / frames-herd-r9 queued-pose sends: needs a gather-tap recapture
  (net-handover.md § Update-frame gap).
- rsf-vehicle's crane port is unwired (fix-queue).

## Det boot order (fix-bootorder)
Measure: `tools/det-phases.py <rf-det out/det/id/r1> <ours run> --from 21455` and report.txt's
`boot: N takes match, first divergence id` + `BOOT: N boot draws unpinned`. Vanilla's per-site
draw order: rf-det out/det/id/r1/rand.jsonl (written at call end, nested first; s0 = call start).
- SaveRestore.Load: map entities not in the save first; then per record Spawn (ServerInit, its
  children inline) then Load (item uids), file order (= id order here); PostServerLoad after.
  `lifecycle::init_restored` + `spawn_takes::Loop` + `children::restored::server_init_children`.
- Tree additions: roll from `TreeEntity.TryAddTreeAddition` when the tap records it (RandTapAll),
  else ServerInit's 2nd draw (older taps); the hive's draws nest in the call, `end_call` after.
- rand nesting (`rand/calls.rs` nested()): a site with records replays its own first; only when
  they can't serve it does it draw inside the open outer call. Boot-pin runs (SpawnPins.boot) open
  an outer's next call like fresh boots. Gotcha: a recorded call spans its nested draws, so a port
  that draws fewer must `end_call` at the function's end (SpawnGroup.Spawn, GetSpawnPoint).
- Restored NPCDwellings: groups wake in the record loop inside the `NPCDwelling.ServerInit` call;
  `DefaultNavBuilding` holds over the loop, so NPCSpawners queue LateSpawn 10 s (vanilla's list).
- Results: boot takes match 227 → all (first takes f32 21746), first divergence 21459 → none at
  boot; boot positions all match; unpinned boot draws 165 → 7.
- LootableCorpse.Load (fromDisk) GiveUIDs one container per saved container before its Load:
  `spawn_takes` counts them (`Takes.load`), so 21701's cratemarker lines up.
- Unpinned boot draws 7: LocalClock.Add (TODO(exact) at `restored_dwelling`; 222 timed groups vs
  vanilla's 113 draws, a Tier filter) → fix-monooracle. Frame-1 TickMovement draws → fix-emit.
- TODO(exact) at `deep_sea_nav::invoke_late_spawn`: no InvokeHandler outside lockstep, so a live
  server drops LateSpawn (needs a non-lockstep invoke path).
- Measurement fixes: det-spawns' parent is the network parent, not SpawnedBy (vending_mapmarker
  dies with its machine, parent 0); det sends drop the tap's recipient-less writes (conn 0, to 0),
  which shifted every player scenario's conns by one.
- Owned after: tincan trip volume, det-turret-aim residuals, turret/sentry divergences, signalfromserverex.
