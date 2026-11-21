# gatherfarm handover (2026-11-19, thirty-first pass: gatherfarm30 on fix-gatherfarm30)

gatherfarm30 (fix-gatherfarm30 = fix-gatherfarm29 + master 9fd77b04). No vanilla run. Scratch gf30/.
- Goal 0, wave 20261119-150138 (3 worse). Method: one binary with an env bit per gf29 change,
  each turned off alone on the 3 entries. Change 2 (FrameGrid always built) is neutral.
  - metab2-posy-s24 26→30 and netvis-reconnect 72→73 = change 3. `admission::grid_after` looked
    the phase up at `t` (i/2 ahead) for every player, so the 10 s drift segments of
    `update_phases_by_user` switched one update early (metab2 conn 2 GroupLeave one frame early at
    33.54, firstdiv A/B), and an alive rejoin took its new segment early (netvis user 1 join 6: FL
    +0.097, master +0.037, vanilla +0.015). Fix: look ahead only for a player joining dead
    (`RECEIVING_SNAPSHOT` and not alive), as all gf29's wins were (inv3 respawn, deaths4).
    A first try, all joiners, still moved netvis.
  - sja3-npcshots-s25 = change 1 (hurt hold). `statediff --ab` master→branch: 2 rows only, player
    34773's previousLife.secondsAlive/secondsWilderness (2.5670848→2.570991: the ram repel death
    one frame later), and they are exactly the 2 rows that leave state≠ vs vanilla's
    window.end.sav (193→191). Cause back = action #77's key: the held hurt now lands 1 ms after
    its ConsoleCommand. Accepted with that evidence.
  - Final filtered regress (13 entries): metab2 26, netvis 72, inv3-pickupeat 23 (gf29's fix
    kept), deaths4-sleeperwound 69 differ / 103 state (gf29: 71/104), join-metab-* equal;
    6 other guards equal (see push commit).
- Goal 1, frames-siege-r2 user 2's 27 first-batch entities (`replay joins --ids` now prints
  each as `id+t gGROUP[layer:x,z] ^parent`; group from the Entities packet). Families:
  - 10 = 2 hotairballoons + fuel/hab_storage, ridablehorse 11737 + 3 saddles: ours *defers* them
    at load outside lockstep (`entity/saved.rs` `defer_reason`: HotAirBalloon "physics",
    RidableHorse excluded from `vehicle::restorable`; server.log `save: deferred 4 ×
    HotAirBalloon`, `8 × RidableHorse`, children "parent deferred"). Vanilla's groups are plain
    cells ([2:136,121] etc.). Not a group/ShouldNetworkTo bug. Tried restoring them in windows
    (as lockstep does): they are sent (user 2 batch e992 vs vanilla e997) but state≠ rises
    (frames-siege-r2 65→67, parent-balloon 360→380, vehicles2-horseupdate 428→450,
    vehicles3-horsedecay 114→130, deaths-npchits-s14 62→82): deferred records are written back
    verbatim, restored ones go stale without their motion. Not shipped; needs balloon/horse
    motion pinned in windows first.
  - 2 = fishing_rod 1129 / speargun 2136 held by missionprovider_fishing_a/b (1124/2131, saved,
    flags 0): ours' load marked every HeldEntity `LimitNetworking`; vanilla sends them in the
    NPC's cell. Fixed (`saved::load`: a restored NPC's held item is not limited): user 2 now
    vanilla-only e42 (was e44); numbers equal on 19 entries.
  - 4 deepsea_portal (g0, global), crate_underwater ×6 + oceanwreckbuoy (parent 25578), simpleshark,
    door_barricade_a, scientist-held flashlight/lasersight: not in window.sav (unsaved live
    entities), ours never has them in a window replay. Window save = live snapshot gap.
- Goal 2 (be648a07), family 3 seeded from the window's own records:
  - `tools/replay/src/world.rs`: an unsaved `world` pin keeps its first snapshot (`snapshot`) and
    its parented children at any depth (`children`, `ChildPin`); saved pins drop both.
    `npcs.rs`: children at any depth (flashlight under gun under NPC), sorted by depth.
  - `entity/snapshot_spawn.rs`: spawn-as-snapshot (`Restored(msg)`); `Unsaved` must be in the
    spawn bundle (save_list `on_add`). npc::spawn uses it.
  - `populate/pin_live.rs`: unsaved DeepSeaPortal/Barricade/SimpleShark pins (ROOTS) that no
    prefab placement covers spawn from the snapshot; children placed under a root or a DiveSite
    (HOSTS). Wired in `pin_spawn.rs` (after placement) and `pinned.rs` (uid reserve).
    Not in ROOTS (open): SnakeHazard, shreddable_pickuptruck, ItemPickup, NPCDwelling,
    MagnetCrane, workcart; map markers excluded (ours spawns its own, new uids).
  - Pin-Add DeepSeaManager.SpawnEntrancePortals; shark/barricade/buoy/crates come via
    SpawnGroup.Spawn* (prefab refs, JunkPile.SpawnInitialCoroutine), already listed.
  - frames-siege-r2 user 2 vanilla-only now = family 1 + markers only; 17/65 unchanged. Better:
    inv3-pickupeat 23→22, netvis 72→71, dropmove-holster 75→71; 7 guards equal.
- Wave 67 (a5a16175 +1 on build2-portal, deaths2-npchits-s9, hackcrate-loot, proj2-pitchsetter):
  - ours' boot spawned its own 4 entrance portals in windows too (`children/restored.rs`
    boot_only, aside ids, cell groups) next to the seeded ones: now skipped when
    `pin_live::seeds(world, "DeepSeaPortal")`; `deep_sea_portals::adopt` gives seeded ones `Portal`.
  - the +1s are the npcs depth-2 children (gun mods). Split A/B (env toggles, removed): roots
    off/on equal, mods off = old ceilings. Mechanism: `network.rs` update_subscriptions_of spends
    members(g).len() (= vanilla `networkables.Count`) per group, so one budgeted group step moves
    (proj2 conn 2: stag 26294 sent +31.23, destroyed +33.35; players/animals equal every frame by
    watch A/B, draws identical). Accepted 8c9269f8. Ours' budget steps already differ from
    vanilla's group sets (other membership gaps): open lead.
- Goal 3 (0c0f0bba), restoring balloons/horses in windows (`entity/saved.rs` defer_reason) was
  worse only by save fields, not motion (tracks already pin it):
  - decay skipped on a restored one (clocks/horse.rs `Target`: dormant record or live entity;
    decay.rs balloon_decay → hurt_target).
  - horse storage capacity 48 vs vanilla numStorageSlots (horse_inventory.rs; 0 without bags).
  - balloon velocity: start save's kept; now track velocity, zero at rest (balloon_ground.rs
    save_velocity, called from entity/save.rs).
  - restored horse health clamped to startHealth; vanilla max = StartHealth × breed.maxHealth
    (truth/horse.rs record_max_health in combat/hurt.rs server_init).
  - flipped (saved.rs defer_reason: balloons/horses always restored; `lockstep` param gone).
    24 vehicle/parent/frames/siege/mount entries off/on: none worse; frames-siege-r2 state
    65→56, siege-wire-s2 26→25, vehicles-gunpairing 144→143, vehicles4-helispawn unmapped 2→1.
  - still open: vehicles2 trash-pile rows (loot/spoil clock shift), vehicles3 balloon 4× health
    (a decay tick missing on the dormant path too).
- Budgeted subscription steps (2765b2f3). New `replay groups` (REPLAY.md § Groups): one-sided
  sends by prefab; `--steps V,O` pairs one conn's steps, enter order `group:sent`, per-group
  one-sided entities.
  - proj2-pitchsetter conn 2 (vanilla 1785910818793996721): first parting is step 7 (+10.97 s);
    ours enters 272598257 (17 members) too. Cause 1 (fixed): `npc/mod.rs` follow moved an NPC's
    held entities but not their mods (flashlight 24112 > mp5 24092 > scientist 24087 stayed in
    272483575); now `inherit_group` recurses `children::children_of` (vanilla
    OnNetworkGroupChange → child.net.SwitchGroup). Also the wave-67 depth-2 mods' route.
  - cause 2 (fixed): after cause 1 both sides send 99 in step 7's 22 groups, yet vanilla's 100
    budget stopped: it counts members it never sends. An NPC's idle belt items
    (ItemModEntity.OnItemCreated: limitNetworking; ParentToPlayer: in the NPC's group; e.g.
    scientist 24087's syringe.medical item 24094 → held 24095) are sent to nobody. The NPC
    snapshot's belt carries their uids: `npc/spawn.rs` idle_held spawns them (`held::spawn_as`,
    SpawnedBy, saving off); `npc::follow` keeps a `Held` child limited. proj2 conn 2 steps pair
    to step 14 (was 7).
  - snakes (54b685bc): proj2 conn 3 step 2's only member gap was snake 26279 (g8324588); snakes
    are unsaved, no population places them, pin_live ROOTS lacked SnakeHazard. Seeded now:
    deaths2 20→18, sja3 50→48, frames-siege-r2 14→13; proj2 stays 30. (The earlier "scientist
    send gap" read was another agent's run dir: see memory regress-dir-not-yours.)
  - `replay groups --steps` counts entities newly sent until the next step (client's held set),
    so batch spill past the step frame counts.
  - proj2 conn 1 step 1 (fixed, 892d3b08): `group_invokes.rs` pinned the invoke at the
    GroupChange packet, ~2 ms into the frame (SwitchGroup's high-prio enters go first); ours
    switched a frame late, after admission, and the far ring waited a tick. Pinned at the first
    preceding GroupEnter now: step 1 +523/−135 both sides, 61/61 steps pair; left in step 1:
    g273056996 4 barrels vanilla-only (22294/22455/22459/22463). Differ stays 30.
    Moved: inv3-pickupeat-s13 23→22, netgroup-anchorflip-s14 −1 cause.
  - children's GroupChange (a2dc6e44): vanilla's inheriting children SwitchGroup silently; only
    non-inheriting ones (BasePlayer, e.g. scientistnpc_rhib on a RHIB) UpdateNetworkGroup and
    send. Probe evidence repro r29 in the commit body. No regress entry moves from it alone.
  - horse storage capacity: master's RidableHorse.EquipmentUpdate (vehicles47) is the source;
    my save-slots shortcut dropped in merges 00f47279 and 570362b3 (social2-poi-s38 48→47 after).
  - live-spawned NPCs' loadout held entities and weapon mods (`Held.owner`) follow now
    (120c9290, `npc::kids`); hide/show marks children limited only by the hide (`HiddenWithParent`).
  - proj2 step 1's 4 barrels (e1cc7f1a): unsaved children of saved water pile 4949; pinned as
    `hosted`, placed after boot pins. proj2 differ stays 30.
  - batch 90 ids2-dropzero 24>22 (5c035cb5): mission states stamped at the queue's start, as
    vanilla's jobs run then; 50e7baab's longer join had moved the stamp past the 3 s cooldown.
  - buildbox overflow was broken by eviction by dir mtime (deleted active checkouts), fixed by
    rbuild3 (master c9da2e5c); remote overflow builds work again.
  - item 3, ranking (proj2 30, hackcrate 46): A pinned animals' cell switches (proj2 ~8 rows),
    B deploy chain (hackcrate ~8, routed to deploy1), C tethered scientist + kit destroys (3).
    A and C were one replay-side cause: vanilla's snapshotless `GroupChange`s (to no viewer too)
    were not pinned and a switch's `EntityDestroy` was pinned as a leave (Limbo hide → D0 to all).
    Fix: `regroups` ([{t, group}], tools/replay `regroups.rs`) on animals and NPCs, replayed by
    `animal::puppet` `regroup`, untimed (ac8db059: a regroup deadline split frames, ballista-r10
    probes 972→1106). Batch 101 failed 22 on the timed version: every changed row is an animal/NPC
    destroy (randdiff mutate-r4 identical); 11 rows fixed, 10 exposed where ours' viewer
    subscription is out of phase at the switch (accepted with rows, scratch gf30/switchviewers.py
    `<tap> <run dir>` lists them).
  - subscription pass tie (a2a5b174): BasePlayer.UpdateSubscriptions gates on realtime mid-frame;
    8-vs-9-update tie pinned from vanilla's GroupEnter/Leave frames (`subscription_passes_by_user`).
    TODO: prefer ClockTap `subs` (fix-clocktap2 captures, every pass incl. empty ones).
    Pins see only passes that sent an Enter/Leave: `pinned_tie` decides on a pass pinned now
    (run) or one update later (defer), else the plain gate. Batch 107 failed 8 (car2-damage,
    life-seconds-s2, inv5, deaths-npchits-s14, combat3-groundwatch-s40, mount-staletick,
    proj2-anchortie, vehicles-ramupdate): all 8 pass with `pinned_tie` off, but the pin aligns
    ours' passes to vanilla's (scratch gf30/passmatch.py `<run dir>`: car2 5→11/11, inv5 20→64/69,
    mount 103→171/179, combat3 49→91/99), so accepted with rows (commit trailers).
    car2 #17 (fixed, `animal::puppet::unhide_entering`): pinned boar 26438's first snapshot is
    vanilla's group-enter batch at 7.44 (pass 7.4367, send 7.4385); ours posed it out of Limbo one
    frame after our pass, so the 7.52 regroup sent a bare EntityDestroy. Now a pass entering a
    group first unhides puppets whose next step joins it within 10 ms (car2 1→0, mount 22→21,
    deaths2 12→11).
  - drift, deaths-npchits-s14 user 0 (player 22664): ours' passes ~2.5 s behind from 23 s.
    Cause: its 5 s TryScheduleUpdateNetworkGroup chain. Rebuilding the chain from each side's
    own EntityPosition sends (schedule = first send after a run) reproduces both: vanilla runs
    18.26 → 23.27 (seen 23.283), ours 18.26 → 25.78 (seen 25.779). Vanilla's last send before a
    pause is 18.285, after the 18.26 run, so it reschedules; ours' is 18.238, before it, so ours
    waits for the next move at 20.78. Vanilla sends nearly every frame while a tick is consumed
    (TickInterpolator; ServerFinalizePlayers broadcasts on PositionChange.Valid, same bytes but
    a fresh stamp, through the non-moving tick at 18.273); ours sends once per moving tick (this
    player 307 vs 825 sends). Fix belongs in the player tick/position send cadence
    (entity/tick.rs, network.rs send_network_positions): it moves every entry.
  - open: pins lack vanilla frame indices; tolerances stand in (unhide_entering's 10 ms LEAD).
    Only inbound tap packets carry `frame`; mapping send times onto rand.jsonl frames
    (`frame_origin`/`frame_lag`) is one shared fix with the STEP_STAMP_LAG / pose-stamp finding.
  - `replay groups <run dir> --passes`: per viewer, ours' passes vs vanilla's (tap conn) on the
    pins' clock with each unmatched pass's gap; replaces scratch passmatch.py. deaths-npchits-s14
    user 0 shows ours ~2.5 s behind from 23 s, user 1 ±0.125 ties: the drift work's input.
  - group_invokes per session (27b14814): one entry per user kept only the last session's invoke
    (deepsea user 0: 81.81 overwrote 1.15 → teleport regrouped 5 s late). Deepsea/flame 42→37,
    deaths2 18→12, social2 48→43, netvis 70→68.
  - next: the exposed viewers' pass phase is off ~1.1 s, not a tie (mutate-r4 conn 2 leaves cell
    …869 at 69.52 vs 68.39; deepsea conn 1 subscribes ~4 s late; combat4/netgroup conns lead
    ~0.2 s). Check the per-player timer start, join time, first pass after spawn; a fresh capture
    with `subs` (merge master, `grep -c drts rand.jsonl` > 0) shows vanilla's passes directly.
  - deaths2-npchits-s9 cause back (#99 missing destroy junkpile scientist 29057 + kit): vanilla
    viewer …7590 GroupLeaves cell 272532748 at 94.30, before the switch at 94.46; ours' conn 2
    leaves at 95.30 (1.0 s late), so the replayed switch finds it subscribed. The old leave pin
    hid that. Next: why conn 2's GroupLeave is 1.0 s late (subscription timing, firstdiv).
  - B rows for deploy1 (conn 1 of hackcrate-loot unless noted; `regress mine` report):
    #47 20.1 s extra gametip.showtoast_translated; #91 63.1 s missing toast, extra planner
    destroys + ballista-deploy effect; #93/#95/#97 66.5–73.3 s missing toast (DoPlace rejected
    "Cannot build this close to …" in ours, vanilla toast differs); #100 77.3 s missing planner
    held destroy+spawn; #105 83.9 s missing planner destroys, ballista-deploy, ballistagun.static
    spawn; #115 99.1 s missing ballistagun.static destroy; #67/#108 missing hammerhead bolt
    effect. proj2: DoPlace rejected rows (report "rpc doplace … extra destroy stag", "missing spawn
    homing_missile_launcher").
  - deaths2 conn 2 lag: fixed by the pass tie pin (deaths2 18→12).
  - batch 77: combat3-metabolism-s2 +3 = flip's restored balloon velocity residual (pinned-track
    jitter); `balloon_ground.rs` save_velocity zeroes under PhysX sleep (½|v|² < 0.01); vanilla
    end save has no velocity, pose within 0.7 mm. social2-poi-s38 +1 = horse 11755 now mapped
    exposes unported RidableHorse.SERVER_OpenLoot (vehicles47). siege-wire-s1, alloweditems-bait-s10,
    proj2-pitchsetter +1 = budget reshuffles, accepted with rows (commit trailers).
  - hackcrate-loot accepted: vanilla tap destroys lasersight 24131 > mp5 24120 > scientist 24115
    together at 4 stamps on one conn; ours did mp5+scientist only (lasersight never sent), now
    all three, same intervals. 24 vehicle/frames/siege entries + 5 NPC entries: counts equal.

gatherfarm29 (fix-gatherfarm29 off master 9a577c76). No vanilla run (captures + decompile
answered). Scratch gf29/.
- Goal 1, deaths4-sleeperwound-s23 join 6 (kick vs hurt tick): ours' free clock had a step at
  63.0625 between vanilla's frames 249813/249814 (3.91 ms apart, `frames` records); the
  PlayerRepelTrigger tick ran there, the kick packet came on 249814. Fix: `grid::between_frames`
  (FrameGrid now built without `+rsf.framegrid`, stepping still opt-in) holds
  `vehicle::hurt::ticks` off such a step when the two frames are ≤ one free step apart. Join 6
  now alive (FL +0.119 vs vanilla +0.125). Tried first: moving whole free steps onto the next
  packet's frame (multi_drive): fixed join 6 but reordered sends from the first second elsewhere
  (inv5-beartrap 66→132, deaths-woundroll probes≠ 27→345: ballista dts); dropped.
- Goal 2 (two-frame group leave): no rule. siege-wire-s3 user 1's g-140 / g-88 g+564 is one
  `UpdateSubscriptions` integrate (removes then adds, no inbound or other sends between, a 20 ms
  stall after leave 140; a split call would have added in its first frame too). frames-siege-r2
  user 1's `g+464 g-43` / `e916 FL` is one 34 ms vanilla frame (frames record 331643). `replay
  joins` splits frames on 4 ms send gaps; noted in REPLAY.md § Joins.
- Goal 3a, inv3-pickupeat-s13 dead rejoin FL one update early: `admission::grid_after` looked up
  the update phase segment at the frame's clock, but a rejoin's segment starts at its first FL
  send (after the join frame), so the join frame predicted the next update on the old session's
  phase. Now the segment in effect at the target time. Respawn update +0.123[10] vs vanilla
  +0.122[9], FL +0.248 = vanilla. Same in deaths4 (user 2 joins 1/4, user 0 joins 3/5: FL +0.349
  vs +0.350, was +0.225).
- Goal 3b, frames-siege-r2 user 2 first batch: `replay joins --ids` (new): vanilla sends 27
  entities ours never sends that rejoiner in 3 s though state pairs them: deepsea_portal ×4,
  crate_underwater ×6, oceanwreckbuoy, simpleshark, hotairballoon ×2 + fuel/hab_storage, a
  ridablehorse + saddles, a few held items. siege-wire-s3 user 1: the same family. Their queue
  pushes vanilla past 1025 (two batches). Next: compare those entities' network group /
  ShouldNetworkTo (watch or `+rsf.trace`); not started.
- Filtered regress vs master (21 entries): deaths4-sleeperwound 110→71 differ, 427→104 state
  (cause back accepted: user 1 lives as vanilla's); inv3-corpseuids 45→44, deaths3-prevlives
  40→39, hurt-fire 28→27; the rest equal.
- Tools: `replay probes --ent/--t/--fn` on the window answered the deaths4 cascade (34773's
  teleportpos, ram ticks); `replay joins` A/B named every join move; `firstdiv` A/B showed the
  step-move variant's early wire reorder; capture `frames` records + inbound `f` stamps proved
  goal 2. Missing: frame bucketing from `frames` records in `replay joins`; a report diff between
  two runs (still sed); group id per entity in `joins --ids`.

gatherfarm28 (fix-gatherfarm28 off fix-gatherfarm27-pin 99f93784; replaces it in the merge).
No vanilla run (the window's probes answered). Scratch gf28/.
- deaths4-sleeperwound-s23 (user 1 dead joins): a battering ram's PlayerRepelTrigger hurt ours'
  player while asleep. Vanilla (window probe.jsonl): `StartSleeping` → `RemovePlayerRigidbody` →
  `RemoveFromTriggers`: no Hurt/IsInterested for 24030 at the 352.80 tick (disconnected 352.716),
  re-enter (`TriggerBase.OnEntityEnter`) at 352.934 after EndSleeping 352.929, so 353.80 is
  inside `DamageDelay`. Ours kept it in `entered` (and the step's lagged `seen`): hurt at 27.55
  between kick 27.468 and rejoin 27.57, died asleep. Fix: `vehicle::hurt::remove_from_triggers`
  from `start_sleeping` and `on_disconnected`. Join 4 now alive (e1020 g+794 vs vanilla e1014);
  differ 128→110, state 539→427 (trailer: its gone causes return as user 1 lives on).
- Join 6 still dead: vanilla's 34759 disconnects at 388.3118 in the same frame its 1 Hz hurt
  falls due (387.3115 + 1) and the kick runs first (not hurt); ours' tick frame is 63.0625 and
  the kick packet 63.064, one frame later: dies first. Replay framing of a packet vs an invoke
  due in vanilla's same frame; not fixed.
- Wave 20261119-084836 regressions from gf27 (A/B master 2c152874 vs branch, accepted):
  inv3-pickupeat-s13 22→23 (+rsf.trace on BaseMission fns: user 0 join 6's EnterGame moved
  63.832→63.885, its at-once answer flushes the mission queue to waiter 29690 one action later;
  `replay joins`: vanilla e394 then e599 FL +0.248, ours e396 +0.071[82] then FL +0.123: a dead
  rejoin still one update early); siege-wire-s3 46→47 (user 1 join now vanilla's g+457, e237 FL
  +0.224 vs +0.229, but vanilla leaves g-140 at +0.103 and g-88 at +0.125, ours g-228 in one frame
  and ships 3 entities vanilla never sent: a later extra chicken destroy); social-relationships-s2
  257→259 (user 5 join now vanilla's g+1023 g-229, FL +0.131 vs +0.140; ours' occlusion destroys
  to that conn: vanilla 46, ours 201 master / 214 now).
- Open: goals 2/3 of the brief untouched (frames-siege-r2 first batch; the two-frame group leave
  above is the same family: vanilla's g-140 frame before the batch).
- Tools: `replay probes --ent/--fn/--t` on the window answered goal 1 without a repro; `replay
  joins` and `+rsf.trace` A/B named the wave rows. Missing: report diff between two runs (did it
  by sed-normalizing report.txt); EntityDestroy ids per conn (decoded raw hex by hand).

gatherfarm27 (fix-gatherfarm27 off 762eea5f). **Dead rejoins' EnterGame fixed.** Vanilla: clone
26139947-gf2, down. Repro out/botfarm/repro-gf27 (r1 alive, r2 `--reset`), probes
data/probes-respawngroup.toml. Scratch gf27/.
- Cause (probes, r2): gf26's flag-order hypothesis was wrong (both set ReceivingSnapshot first).
  Vanilla's `RespawnAt` → `SetParent(null)` → `UpdateNetworkGroup` at the *old* position (probe:
  stack `SetParent < SetParent < RespawnAt`, group 1 → 272925930 = the extra ring's first
  GroupEnter), then the new one. A fresh join's old position is `SpawnNewPlayer`'s own
  FindSpawnPoint (PlayerInit stack `SpawnNewPlayer < ClientReady`), not the respawn point; ours
  pinned both to the RespawnAt point. Its near ring's entities stay queued (no clear on leave):
  two batches. Also: vanilla leaves Limbo at the join frame's UpdateSubscriptions
  (OnNetworkGroupLeave group 1, stack `…UpdateSubscriptions < FinalizeTickParallel`): hardcoded
  groups aren't restricted, `GetVisibleFrom` gives the globals only.
- Fix: `respawn_at` runs `update_network_group` at `SetParent(null)`; pins `new_players`
  (`plan::new_player_point`, consumed by `spawn_new_player`); `visible_from` of a hardcoded group
  = globals. join-metab-dead: groups equal vanilla per frame, EnterGame +0.333/+0.192 vs vanilla
  +0.337/+0.195 (was +0.208/+0.068).
- Filtered regress (vs 762eea5f): join-metab-dead state 21→19, inv3-corpseuids 47→45,
  deaths4-corpseorder 30→26, dropmove-holster 76→75; equal: join-metab-alive, ids2,
  inv4-partialname, livestock. Accepted: deaths4-sleeperwound 123→128 (ours' joins 4/6 are dead
  where vanilla's wake alive; leaving Limbo now drops their own RPCs), frames-siege-r2 16→17
  (conn 2's teleport leave batches: vanilla 77, base 111/22, now 22/144; a batch-order effect).
- Open: user 0's fresh join respawn lands +0.010 in ours vs vanilla's same frame; first-batch
  entity counts differ (e997 vs e980 in frames-siege-r2 user 2, FL +0.202 vs +0.078: other
  entities' groups); deaths4-sleeperwound joins 4/6 dead vs alive; remove-limit batch order.
- Tools: probes `stack` + `within` answered the cause in one repro; `replay joins` checked each
  step; firstdiv wire A/B only shows the first (join) difference. Missing: group ids in `replay
  joins` (decoded GroupEnter ids by hand, scratch gsets.py); a per-conn GroupLeave/Destroy diff
  between two of ours' runs.

gatherfarm26 (fix-gatherfarm26 off 757864f5). **Join rephase dropped**, measured: master's join
update phase is right; v5 (stash `gf25-v5`, kept, not applied) moves joins one update early.
New: `replay joins` (tools/replay/src/joins.rs, REPLAY.md § Joins), regress entries
`join-metab-alive` / `join-metab-dead` (own vanilla repro, RunMetabolism probed),
data/probes-jointick.toml fixed. Vanilla: own clone 26139947-gf2, down. Scratch gf26/.
- Measure (Open 1 item 3): repro `--bots 3 --probes data/probes-jointick.toml`, join-tick.txt.
  The old EnterGame probe broke the boot (any `this.*` watch on it runs FileStorage's cctor at mod
  load); RunMetabolism with `this.owner.lastPlayerTick` works. alive (r1, 3 fresh joins): master's
  RunMetabolism ticks equal vanilla's on the pins' clock (≤0.5 ms, same deltas, all 3 users);
  v5's run joiners 2–3 125 ms early (state 37 vs 39). v5's "next update" pin (first `Entities`
  flush ≥ start + 40 ms) is the off-grid immediate frame, so `grid` ≈ now: inv3-corpseuids-s8
  shows the same (6 of 24 rephases one update early, e.g. 7840v0 grid 373.274 vs was 373.399).
  That also explains inv4-s28's temperature ulps and inv3's 47→48. Nothing to accept.
- dead (r2, `run --reset`: 3 dead rejoins, respawn in the window): master = v5; joiner 1 exact,
  joiners 2–3's metabolism 125 ms early. `replay joins`: grid phases equal both sides, but the
  respawn's EnterGame (2nd FinishLoading) comes one update later in vanilla (+0.338 vs ours
  +0.208; +0.197 vs +0.068). Vanilla's respawn update ships e605 g+525 g-177 (then e1026, e199);
  ours e1022 g+564 g-1 (then e782). At the respawn RPC (+0.008) vanilla subscribes g+445, ours
  g+229; the final sets match. So vanilla's queue holds the dead-time groups' entities (queued at
  +0.008, never cleared on leave), GatherFromQueue counts them (≤1025, before ShouldNetworkTo)
  and the left groups' fail: two batches. Ours subscribes fewer groups at the respawn RPC
  (`network::update_subscriptions_of` limits: 100-entity add limit unless RECEIVING_SNAPSHOT;
  vanilla's RespawnAt sets ReceivingSnapshot before UpdateNetworkGroup), unconfirmed. Next:
  probe `Networkable.UpdateSubscriptions` / `BasePlayer.UpdateNetworkGroup` with `stack` on a
  `--reset` repro, compare with ours' trace; entry join-metab-dead is the check (and ids2,
  deaths4, inv3: dead joiners).
- livestock-herd (item 3): not a grid bug. Ours' grid sits on the pinned phase (105 ms) on the
  pins' clock; vanilla's raw frames read 44–52 because vanilla handled the Ready 69 ms late (a
  hitch: Time.time lag, which the replay warps), so Ready-relative offsets differ by the lag step.
- Tools: `replay joins` answered items 1–3 (one clock, FinishLoading per EnterGame, entities and
  groups per update frame); `replay probes --trace` gave ours' tick `pt`. Missing: a Ready-time
  pin for vanilla (estimated from the join-update pin), RPC names for the in packets in the view.

gatherfarm25 (fix-gatherfarm25 off 6b5869f0, merged origin/master twice, last e6eedd69). No code
pushed: the join rephase (Open 1) stays off master; its v5 is stash `gf25-v5` in rf-gatherfarm2
(admission.rs, notify/pins.rs, tools/replay modifier_sends.rs). Truth: none. Vanilla: none.
Scratch gf25/ (readyline.py: out-bursts after each Ready; entframes.py: `Entities` frames after
each Ready with offset mod 125 ms; framematch.py: ours' join frames vs vanilla's, per conn).
- gf24's premise was wrong. Over clans-s33, inv4-s28, dropmove-s3 (14 joins each), each join has
  one `Entities` frame ~40 ms off the joiner's steady 125 ms grid (dropmove conn …470810's +0.061 is
  that one; its grid frames are +0.108, +0.238…). The first grid update falls 0.07–0.12 s after the
  Ready. Ours reproduces the off-grid frame without any rephase (inv4 conn 13: ours 0.060/0.075,
  vanilla 0.060/0.078), so it's an immediate send, not the update.
- v4's real bug: `grid_after` takes the phase of the chunk at `now`, but the joiner's own chunk
  (phases.rs) starts at its FinishLoading, after the join update, so the first next update used the
  previous session's phase. v5: `grid_after_in(…, ahead)`. Pins `[enter start, next Entities flush
  ≥ start + 40 ms]`, alive lives only (a dead rejoin's first pair matched ours' alive entry in
  frames-siege-r2). Rephase = vanilla's next snapped onto the new chunk's grid. Ours entering
  >10 ms before vanilla's join update (clans 8159: 68 ms; livestock) is a different update: v5
  skips the rephase there (rephasing it moved spawns into scored action #12, clans 30→31).
- v5 filtered regress (20 entries): dropmove-s3, clans-s33, shapes-s17, frames-siege-r2 back to
  master (v4 was worse on 3); combat-bites, gunpairing, metab-lifestory, world-paint, sja3, ids2,
  ai5-roam (51, no gain), deaths4, misc15, livestock, mutate-r2/r5, loot-countdown, itemphys-s40
  equal to master. Worse: inv4-s28 state 100→101 (2 players' metabolism.temperature ≤8 ulps
  replace a sheep pos diff) and inv3-corpseuids-s8 differ 47→48 (deterministic, 3 runs). inv3
  conn 4: vanilla frames +0.075, +0.117, master's same, v5 +0.055, +0.074. Its debug `grid` equals
  `was`, so it's the `pinned: true` insert or the alive gate, not the grid value. Unresolved.
  No entry improved, so nothing to accept. framematch: inv4 79→81 matched frames, inv3 equal.
- Next: (1) inv3 conn 4: diff UpdateTick before/after the rephase (pinned flag). (2) livestock-herd:
  ours' grid sits ~60 ms (half a period) off vanilla's in both master and v5 (ours 0.146+0.125k
  vs vanilla ~0.08+0.125k after Ready); check the pins clock vs ours' Ready there first. (3) Only
  a vanilla measurement can settle the metabolism ulps: repro with data/probes-jointick.toml plus a
  RunMetabolism time probe, then replay that window with master and v5.
- Tools: none of firstdiv/statediff answer "when did the joiner's updates run". statediff --ab
  named the moved fields (livestock: 1 player's calories/hydration/temperature). The tap/ours
  timelines (scratch scripts) answered the rest. Missing: a `replay joins` view of each Ready's
  update frames, ours vs vanilla, on one clock.

gatherfarm24 (fix-gatherfarm23: merged origin/master d866cd88 = 4bcef925, pushed). Truth: none.
Vanilla: none. Scratch gf24/ (cel.py: celestials Mono-precision model; wrap.py, arctic.py:
AnimationCurve wrap/cache model; eval.s: native Evaluate disasm). Logs out/truth-stage/gf24/.
- Merge: brain/mod.rs = both `mod npc_target;` and `mod place;`. A vehicles39-pin merge was
  dropped unpushed (main's call); its pins.rs conflict = keep ours, add `held` to pin_records.rs.
- Oracle cleanup: CurveOracle.cs + its TruthMod line gone; curve-climate/random lose `known`.
- `AnimationCurve.Evaluate` (UnityPlayer.so 0xc138a0/0xc13cd0/0xc13e50 disassembled): the curve
  object's segment cache is consulted first, so results depend on earlier calls on the same curve;
  pre-wrap Loop is unclamped, post-wrap clamps after `+beg`; FindIndexForSampling is an upper
  bound (`w` ≥ last key → segment (last, last)). `rsf_farm::curve::{Cache, evaluate_loop_cached}`;
  Climate holds one cache per biome curve, TimeCurves one per TOD curve (old `looped` gone).
  curve-climate 4335 → 4343/4343 (stateful, in row order); stateless leaves 2 history rows.
- `LookRotationForcedUp`: managed wrapper = Unity `Vector3 ==` (approx) + Mono-double
  `Vector3.Cross` (`math::unity::cross_v`) over the exact native LookRotation; spawn::quat
  delegates to math::rot (one port). Non-unit `up`: spawn::decor (`lerp(rot·up, normal, a)`).
  LookRotationNormal uses the same eq/cross.
- celestials: `Mathf.Sin/Cos(num40)` narrow their argument (ours took sin of the wide num40);
  Python model exact 1310/1310 with that; which four locals stay wide remains measured, not derived.
- TOD drift at noon (goal 4), answered by the watch trace: repro `BOTFARM_REPRO_RUN=repro-gf24
  … --server-dir …/26139947-gf2 --port 29460` with RSF_WATCH statics `TOD_Sky.Instance.Cycle.Hour`,
  `.Cycle.Day`, `.Components.Time.timeFraction` (ours: `metabolism/tod_watch.rs`), script
  data/repro/tod-noon.txt (`env.time 12`). Vanilla's single steps differed from ours by ±1 ulp on
  470/1948 transitions. Cause: the climate bake sampled `TOD_Time.TimeCurve` with rsf-assets'
  textbook Hermite; 9 of 25 samples were 1–2 ulps off (9–10 h exact, hence r1 matched). rsf-assets
  now uses `rsf_farm::curve::evaluate`; staged rebake out/truth-stage/gf24/climate/climate.json
  (only `tod_time.time_curve` changes) → all 1865 vanilla noon hours on ours' ladder (was 94).
  Install at merge to out/climate/26139947/climate.json. With it: s14 72 → 62, s33 97 → 89,
  ids3 67 → 62 (all below master); the other seven unchanged. Left: the unsaved `timeFraction`
  phase (tod_phase pin), and the watch's 0.6 s hold at window start.
- Tools: watch + statediff --watch found the TOD gap in one run; statediff stops at the first
  differing static, so the per-frame series came from scratch todpair.py/ladder.py (a
  `--around` for statics would cover it). The oracle answered the curve/quat/sun ports; what was
  missing there: no way to reset an object's native state (cache) before rows.

fix-gatherfarm23 (off fix-gatherfarm22 c49e048a, merged origin/master aa6a7bd2 clean). Truth: none.
Vanilla: none. Scratch gf23/ (evpair.py, calrate.py, mtcount.py, around.py, evmatch.py, frames.py,
offsets.py, rep.sh); staged replays out/truth-stage/gf23/.
- Calories (goal 2), combat3-metabolism-s2: tick paths (lastPos/currentPos) equal vanilla's; finalize
  stamps equal within 0.3 ms (p5–p95). Two inputs differed: (a) order: the pinned metabolism tick
  ran on the update grid (`SEND_LAG` ahead of stamps) before a tick vanilla finalized earlier in that
  frame (31.6 s: 0.4829 vs 0.3505 = previous tick's speed); (b) `TickDeltaTime` = vanilla's frame dts
  summed, ours the stamps' spacing (±4 ms, no ClockTap frames in hunt-3). Fix: `metabolism::pins::
  defer`/`run_deferred` (waits for the stamp, keeps the admission frame's TOD hour) + pin
  `velocity_dts_by_user` (vanilla's probed dt per moving path). Heartrate targets 84 → 94 / 108,
  temperature targets 94 → 96, state 906 (master 907). Left: ticks whose vanilla EV probe is `capped`
  (~half): unpinnable without a full-rate capture. Calories rows remain (108.871 vs 108.848).
- TOD (goal 3), s33: frame records contiguous (tt residuals ≤ 0.1 ms) and the warp offset constant
  (0.28 ms over the window), so the frame-dt reconstruction is not the drift. Matching each sample
  independently (any phase of 256, load frame shifted −4..+4): at most 1 of 23 samples equal. Ours'
  values are off vanilla's ladder by whole ms, drifting +70000 → −340000 ticks over the window
  (hour 12.07–12.35): per-step AddHours increments differ, i.e. TOD_Time.Update arithmetic is not
  bit-exact at hour ~12 (exact at r1's 9.5 h). Not recoverable from dateTime samples without
  fitting; the "3e6 behind" is one step plus that drift. Next: TOD_Time.Update probe at hour ~12
  (repro, `env.time 12`), pair per-frame hour/timeFraction. The three accepted entries unchanged.
- Regress (filtered): s14 74 → 72, social2-poi-s38 423 → 414, life5-tod 321 → 320, combat3 906,
  bagpose 85; s33 97, ids3 67 as accepted; temperature-r1/r2, held-loot-s39 unchanged.

fix-gatherfarm22 (off fix-gatherfarm21 ae39ee31, no master merge). Truth: staged
out/truth-stage/gf22/curves/curves.json (RSF_TRUTH_ONLY=curves, seed 12345 / 1000; oracle only,
not installed: nothing reads it). Vanilla: only that truth boot on 26139947-gf2, shut down by the script.
- Curve form (goal 1): new truth oracle `CurveOracle.cs` (native `AnimationCurve.Evaluate` on the
  live Climate curves + 9000 random curves). Native cache form (gf21) exact on every in-range
  sample and 9000/9000 random; the old `1/dx²` form 2856–3563 of 4042 per biome, 6656/9000.
  Scratch gf22/curvecmp.py, wrapsim.py.
- Climate curves are wrap mode Loop both sides (placebake drops it): `rsf_farm::curve::evaluate_loop`
  (Repeat, cache offset `t − wrapped`). Changes hours before the first key, Arctic 21–24 h, t on
  the last key. Left: hours within 3 ulps below Arid/Jungle's first key are 1–3 ulps off.
- repro-gf20 r1 is bigmap (2026/2000), not 1000/12345; still 328/329 (curvefit2 rerun).
- deaths-npchits-s14 74>71, deaths3-mountpickup-s33 97>93, ids3-spoil 67>65: accepted (trailers).
  Their temperature rows are input-limited: inventory temp ≤47 / ≤3 / ≤8893 ulps, metabolism
  ≤2 / ≤23 / ≤25; per-tick vanilla MoveTowards temperature targets differ by 4–99 ulps on 34 of
  54 / 31 of 69 unequal pairs (s14 / s33). TOD phase pin agrees with 16/23, 0/23, 11/20 dateTime samples.
  s33's cause (bounded look): ours vs networked dateTime at phase 0: −70000 / −30000 ticks on the
  first two samples (needs a phase below 0), then +3.0e6 ticks (~0.1 frame) from k≈2935 to
  k≈23229, back to +0.34e6 after: the recorded frame dts' cumulative time departs from vanilla's
  TOD mid-window. Not a scoring bug; next: per-frame TOD (TOD_Time.Update probe) on a capture with frames.
- Calories (goal 2): `BasePlayer.Heal` is a probe port now; armed (scratch gf22/probes-heal.toml)
  on combat3-metabolism-s2: 30 paired, 28 equal, 2 off by 1 ulp — heals are not the cause. The
  calories/hydration excess ratio 5.6 = heartrate burn (0.375 vs 1/15). `MetabolismAttribute.MoveTowards`
  is a probe port (fTarget/fRate; scratch gf22/probes-mt.toml): heartrate targets differ per tick
  (e.g. 0.3505 vs 0.4829): `estimatedSpeed2D` at the metabolism tick. Next: pair
  BasePlayer.UpdateEstimatedVelocity probes around those ticks.

fix-gatherfarm21 (off fix-gatherfarm20 62556617, merged origin/master 418f42e4). Truth: staged
out/truth-stage/gf21/unitymath_icalls.json (RSF_TRUTH_ONLY, seed 12345; AnimationCurve icalls;
not installed). Vanilla: only that truth boot on 26139947-gf2, shut down by the script.
- AnimationCurve.Evaluate (goal 1): disassembled (Evaluate_Injected 0x7da970 → 0xc138a0, cache
  0xc13e50). Cache = ((c0·s+c1)·s+m1)·s+v with inv = 1/max(dx,1e-4), c0 = (d1+d2−2dy)·inv²·inv,
  c1 = (3dy−2d1−d2)·inv², constant only on a +∞ tangent. 328/329 GetTemperature reads exact
  (scratch gf21/curvefit2.py); the last is one TOD frame (hour 82 ulps). Home: rsf_farm::curve.
- Tree additions (goal 3): `gather::tree_addition` (TryAdd/TryKill, NaturalBeehive.OnDied swarm).
  Replays: the draw's outcome is vanilla's, beehives come as unsaved world pins and are linked by
  spawn point. temperature-r3 3 → 0 differ. Left there: honeycomb amount (vanilla 4, ours 6: the
  pinned hive's loot is ours' roll; a loot pin from the drop would fix it), trees 31291–95 (a
  spawn-population tick out of range), BeeSwarmAI not ported. The bot's health/bleeding row is
  not bees: six live-AI animal bites (animal/brain/bite.rs, 5/5/1 every 2 s from 47.5 s) — animals line.
- Batch 19 regressions: the per-wake fitted InventoryUpdate repeat (gf18) is gone; replays run
  0.1. bagpose-savedlaunch-s6, inv5-weaponmod-s30, held-loot-s39 (#37 back), hang-spread-s29 pass;
  alloweditems-workbench-s39 already passed on gf20's tip. tools/replay still writes
  `inventory_periods`; the server ignores it.
- Calories (goal 2): not reached. combat3-metabolism-s2: ours keeps 0.004–0.04 more calories
  (ratio to hydration ≈5.6) with equal health; vanilla probe has 31 BasePlayer.Heal records.
  Making `metabolism::update::heal` a probe port recorded nothing (not in the entry's armed set);
  next: arm it in the probe config, pair Heal times/amounts.

fix-gatherfarm20 (off fix-gatherfarm19 70cbf6ee, no master merge). Truth: none new. Vanilla:
repro-gf20 on install 26139947-gf2 (port 29460), down. Captures out/botfarm/repro-gf20/r1..r3
(data/repro/temperature.txt; probes TOD_Time.Update, Climate.GetTemperature, RunMetabolism).
- ClockTap `inventory` measured (r1): 534/534 bot runs recorded. The runs' `tt` is vanilla's
  Time.time, but ours ran them on the sim clock, which leads the recorded frames' clock
  (`frames::vanilla_now`) by 0.0765 s there: each run read the hour 2–3 TOD steps early, and one
  extra run happened before the end save (111 ulps). Now `entity::inventory_tick` runs them on
  vanilla_now (and none past a player's last recorded run): every run's time matches, container
  temperature exact at the end save.
- TOD (goal 2): `TOD_Time.Update` port is exact. With vanilla's true timeFraction at the load,
  ours' hour equals the probe's on every frame until the end save (14366 frames; scratch
  gf20/todcmp.py). The error was the phase pin: networked dateTime samples allowed phases
  60..=255 and the fit took 60 (true 163). New ClockTap `tod_frac` (TodClockTap.cs, postfix on
  EnvSync.Save for disk) records timeFraction + saved dateTime; `tod_phase::pin` takes it (r2/r3:
  "recorded at the start save"). Old captures keep the lowest phase: the range's middle was
  measured worse on 4 of 6 entries (hurt2-helikill-s1, sja2, msgs-holster; better r1, life5).
- Climate: vanilla's `Mathf.Lerp` biome blend is Mono-wide: `lerp_exact` takes 271 → 289 of 329
  bot GetTemperature reads exact (r1). The other ~12 % are 1 ulp off with the same hour/blend:
  the native AnimationCurve.Evaluate. Tried (scratch gf20/lerpfit.py): Hermite basis, FMA in
  Horner (each combination), c0 = x·(len/dx), x/dx³, (x/dx²)/dx, c1 = x/dx²: none exact. Next:
  disassemble UnityPlayer's AnimationCurve evaluate (memory unity-rotate-sincos: icalls+objdump).
- Calories (goal 3): hypothesis lastAttackedTime (unsaved; healing waits 10 s) at the window
  start. Pin from own Client_SetJustAttacked before the window was built and reverted: none of 10
  carriers has such an RPC before its origin (sessions start in the window), no effect.
  Calories rows not further split.
- held-loot-s39 differ 22 → 23 (#37 missing `rpc updateditemcontainer(other)`, same family as
  #29): from `lerp_exact` alone (A/B: unchanged by the TOD pin choice); state≠ 168 → 154.
- New regress entries: temperature-r1 (r1, old tap: inventory runs), temperature-r2 (r2,
  --reset: tod_frac; the respawned bot's metabolism temperature/comfort differ: respawn path,
  not TOD).
- r3 (no --reset) side findings: `clear` kills trees/beehive vanilla destroys and ours does not
  (known), player health/bleeding diff.

fix-gatherfarm19 (off fix-gatherfarm18 59025d99, no master merge). Truth: none new. No vanilla run.
- Chicken tick fit (batch 18 blocker): `deployable::farm::pins::grid` took the earliest hunger
  estimate as the grid. That holds only if some snapshot went out in its tick's frame. Now a fit
  needs a second estimate within `TICK_FRAME` and may not land after the first snapshot; else
  the load phase. drops-backpack-s9 33699 and sja2-firespread-s35 36149 hunger exact again;
  social2-poi-s38 (2–3/7/21 ulps) and dropmove-eggs-s35 (4/15/12) keep their gains. Also pushed
  alone as fix-gatherfarm19-chick (cherry-pick onto 59025d99, not built separately).
- ClockTap `inventory` (tools/tap InventoryClockTap.cs, built at out/tap-bin/gf19): every
  `BasePlayer.InventoryUpdate` run's `tt` per SteamID → `ClockPins::inventory` →
  `inventory_run_after` pins each run exactly (`entity::inventory::pinned_tick`). No capture has
  it yet: a new capture with this tap is needed to measure it.
- Inlier repeat fit for old captures: tried and reverted. It fit 64 more wakes than the strict fit,
  and where both fit they agreed at 5, 8 and 12 ms windows. But on 10 temperature entries, no
  temperature, calories or hydration row changed (count or ulps). The rows left are the TOD hour
  (e.g. life5-tod containers 72 ulps), not the repeat. Survey script:
  scratchpad gf19/robustfit.py (pins.json `inventory_ticks_by_user`).
- Conveyor `send_transfer` → `entity::close_connections` (vanilla: `GetCloseConnections(pos, 30)`).
  6 conveyor entries pass; itemphys-poses-s40 better (one cause gone).
- Split: `gather/pin_records.rs` (Pin/WorldPin/GivePin/FirePin), `clocks/recorded.rs` (ClockPins'
  recorded checks). pins.rs 250, clocks/pins.rs 284.
- Next cause (calories, 64 entries): in 51 players the calories row comes with a health row
  (healing spends calories; downstream of combat). The largest standalone rows are exact ±3.0
  calorie offsets: a vehicle push, `RPC_WantsPush`'s `Subtract(3f)`. Ours accepts pushes vanilla
  refuses. dropmove-eggs-s35 #76: vanilla probe shows RPC_WantsPush ran on rhib 38949 with no
  calorie loss, while ours paid 3. Ours lacks the `CanPushNow` overrides (MotorRowboat:
  IsStationary, pusher WaterFactor ≤ 0.6 or flipped, not standing on it; also PlayerBoat,
  ModularCar, GroundVehicle, helis, Submarine, Tugboat, arcade, siege, …: 16 in all). Same
  pattern in herd2-puppetpose and bagpose-savedlaunch-s6. This belongs to the vehicles line
  (`vehicle/push.rs`).

fix-gatherfarm18 (off fix-gatherfarm17 30aa5634, no master merge). Truth: none new. No vanilla run.
- life6 49.11 s relationship send: not the sleeper bounds (unchanged, still right). The ray is
  exactly level, and vanilla's `OBB.Trace` skips a slab whose direction component is 0, so a
  level ray at eye height "enters" the half-height box. `guards::obb_trace` now calls the exact
  port (`rsf_physics::vanilla::Obb::trace`); `visible_ray` normalizes the direction as `Ray` does.
  Evidence: life6 probe.jsonl seq 78926 (`IsVisibleSpecificLayers` eye→eye, ret true).
- `UpdateAcquaintancesFor` now takes `GetCloseConnections` (`entity::close_connections`: the
  subscribers of the Small cell at the player, bounds within range). Vanilla's runs right after
  a cross-map teleport list nobody (life6 556–560 s: no `ClosestPoint`/`GetRelations` until the
  subscriptions catch up); ours saw everyone and capped 002→000 at 60 before vanilla's 66.
  life6 57 → 48 differ, no relationship divergence or weight row left.
  Not converted: `io/industrial/conveyor_frames::send_transfer` (same pattern, 30 m).
- Temperature (goal 2): the container/metabolism rows are the last inventory run's hour. Cause:
  `InventoryUpdate`'s repeat is `0.1 × Random.Range(0.99, 1.01)` per wake; ours ran 0.1, so the
  grid drifts up to 1 %. Now the drawn repeat is used live (`end_sleeping_invokes` returns it),
  the reschedule is the Mono-double `invoke_handler::reschedule`, and replays fit the repeat per
  wake from the observed runs (`ticks::inventory_period` → `inventory_periods(_by_user)`,
  `gather::inventory_pins`; else 0.1). held-loot-s39: all 6 container temperature rows exact
  (were 26–27 ulps). Strict fit: only ~1 in 5 wakes fits (few observed runs or 25 ms+ spread);
  others keep 0.1. Next: a ClockTap `inventory` record (prefix on `BasePlayer.InventoryUpdate`,
  Time.time) for new captures would pin every run exactly; then remaining rows are TOD-frame.
  Without recorded frames (clocks3-relations) the left error is ±1 vanilla frame of hour.
- held-loot-s39 accepted 22 → 23 differ: #37 `missing rpc updateditemcontainer(other)` is the
  entry's existing family (#7/#16/#20 already miss it: ours does not send another player's dirty
  belt/wear at its tick); the moved tick put one more in that family.
- Sizes: `gather/pins.rs` is over 300 (328); inventory pins moved out to `inventory_pins.rs`.

fix-gatherfarm17 (off fix-gatherfarm16 43407007, merged origin/master b541fd59). Truth: none new.
- combat3-metabolism-s2 #96 backpack destroys: these come from an `entity.spawn item_drop_backpack`
  (hunt-3 probe: `CalculateRemovalTime` returned 30 s, killed 30.01 s later). The fix is
  `ItemBasedDespawn`, which `removal_time` had backwards (truth: item_drop_backpack on,
  item_drop off). It now comes from truth (`base_fields.dropped`), and `drop_container::server_init`
  (ServerInit's `ResetRemovalTime`) arms every drop, console-spawned ones included. Result:
  differ 43→37, state≠ 928→906.
- Drop looting is ported (`combat::drop_loot`): RPC_OpenLoot (IsVisible 3, mount `blockLooting`),
  PlayerOpenLoot, OnStartBeingLooted (safe-zone toast, onlyOwnerLoot, NPC item ownership,
  Reserved2), EvaluateBagConditions, PlayerStoppedLooting, and RemoveMe's IsOpen check
  (`Invoke::DropRemoveMe`). Not ported: InVerifiedSafeCombatZone (no combat zones, so always
  false) and BuryLeftoverItems.
- Loot MoveItem now clamps to `MaxStackable` and splits ownership (`loot/panel_move.rs`).
  Vanilla moved 1 of a stack of 3 with stackable 1, so the drop kept 2 and was not killed.
- Repro `data/repro/drop-loot.txt` (new bot steps `take <prefab> [n]` and `wake`; a respawned bot
  sleeps, and CanInteract fails until `wake`). Run on vanilla with probes for DroppedItemContainer
  and PlayerLoot.Clear: two opens; the first stop resets the timer to 1200 s; the second stop with
  items left resets it to 300 s. Pinned as `drop-loot-r2` (0/46 differ, 13 state≠: metabolism,
  temperature, frog/rabbit).
- Filtered regress, 12 entries, all pass. Better: combat3-metabolism-s2, drops-backpack-s9,
  inv2-corpsepair-s3, clocks3-loot-s30, held-loot-s39, social-relationships-s2, inv3-corpseuids-s8.
  Unchanged: inventory-openlootpanel, vehicles-ramupdate, corpse2-ownerpair-s28.
- life6-lifeclock-s2 on the combined tree: 57/425 (ceiling 57), unchanged under
  `--canary default`, so it is not order dependent. The relationship sends are not extra. Ours
  misses vanilla's 49.11 s send to user …002, who joins at 48.39. Vanilla's recorded
  UpdateAcquaintancesFor at 48.417 runs while the joiner still sleeps (EndSleeping is at 48.451 in
  both servers) and marks it dirty twice. Ours runs the same tick and sees nobody: its sleeper OBB
  (half height, top y 3.006) misses the horizontal ray from the other's eyes to the joiner's eye
  (y 3.606). Vanilla's probe shows `IsVisibleSpecificLayers` on that exact ray (other eyes → joiner
  eye, both y 0x4066c5f4) returns **true**. So vanilla's `WorldSpaceBounds` at that moment is not
  the halved sleeper box. Lead: find which bounds vanilla's `IsVisible(Ray)` traces for a sleeper
  that is just initialising (the `bounds` field, the order of PlayerInit/flags, the transform
  scale), and probe `BasePlayer.WorldSpaceBounds` there instead of reasoning. The earlier lead
  (recorded writes skip the sleeping check) is a different path: this run has no writes.
- Ranking (`tools/regress-causes.py`, shared out): player/container temperature leads
  (134 entries), then metabolism calories/hydration and corpse/backpack rest poses (PhysX line).
  Not started.

fix-gatherfarm16 (off fix-gatherfarm15 87810c99, no master merge). Truth: none new.
- Spoil queue cost: not a regression. Measured alone (`perf stat -e instructions:u`, fresh)
  against master ce76e709, which lacks the recorded-mode queue: ai5-roam-warm 1.272e12 vs
  1.275e12 instructions, 75.7 vs 75.5 s; drops-backpack-s9 1.549e12 vs 1.553e12, 86 s each.
  The 128–190 s seen in the wave came from load or memory pressure, or another branch, not the scan.
- `DroppedItemContainer.Load` now runs ServerInit's `ResetRemovalTime` (a full timer). Replays
  are unchanged: `arm_saved_despawns` replaces that Kill at the pins' clock start. Filtered
  regress counts are unchanged on drops-backpack-s21 and combat2-eats-s18.
  Not ported, and no capture has it (no bot loots a drop): `RPC_OpenLoot` / `OnStartBeingLooted`
  / `PlayerStoppedLooting` (an emptied drop is killed, otherwise the timer resets), `RemoveMe`'s
  IsOpen check, `EvaluateBagConditions`, `BuryLeftoverItems`.
  Check against captures where vanilla destroys drops (--fresh): vehicles-ramupdate (2) and
  social-relationships-s2 (3) are matched in ours. combat3-metabolism-s2 still misses 2
  `destroy item_drop_backpack` at #96 moveitem (63.4 s): that is the next drop lead. The entry
  scored better (differ 43→39, state≠ 928→907) but that was not attributed to this change.
- Chicken tick phase: the replay emits `chicken_ticks` (tools/replay chicken_ticks.rs: each
  FarmableAnimal snapshot whose stats moved). `deployable::farm::pins` fits the 1 s grid from
  hunger (FARMING.md § Pins). Results: social2-poi-s38 chickens went from 185/115/313 to
  3/7/21 ulps (hunger/love/thirst) and dropmove-eggs-s35 from 6/15/17 to 4/15/12. The other
  chicken entries (combat2-eats-s18, drops-backpack-s21, …) have no snapshots because no client
  saw the coop, so they keep the load phase. The ClockTap `happiness` hook (lastHappinessTick
  per job) is built at out/tap-bin/gf16 and not consumed yet: consume it in
  clocks/clock_ticks when a capture has it.
- life6-lifeclock-s2 extra relationship sends (main's question): they do not reproduce on this
  branch alone (0 extra, master 1). Lead: `contacts_seen::update_acquaintances_for` skips the
  sleeping check on recorded writes, so the sleeper half bounds move center_point visibility.
  Needs the batch tree to reproduce. Note: master ce76e709 alone, run --fresh, gives 57/425
  against a ceiling of 56, so the entry may depend on order or on a fresh run
  (shared-rng-draw-order). Check with `regress run --canary` before treating a move as caused.

fix-gatherfarm15 (off fix-gatherfarm13 0244bc70, no master merge). Truth: none new.
- Spoil queue with records: recorded jobs ran exactly, but food no record names never spoiled
  (items ours gave other uids: re-rolled loot, deaths-helispawn-s21 trash piles at 172800). Now
  `spoil_queue::run` also runs in recorded mode: round robin over all food with the frame's
  recorded job count as budget; a pinned uid (records' keys, alias targets) holds its slot unrun,
  so the rest keep vanilla's per-item interval. 7 a frame stays the no-record fallback.
- Why the interval matters (measured, RSF_EXP log on drops-backpack-s21 uid 2532): every job
  rounds to f32 (ulp 1/64 s near 48 h). Ours' 8–21 ms jobs deducted 102.8 s in a 91.7 s sim;
  vanilla 96.9 s in ~91 s. Without records the cadence is unknowable (vanilla 600–3100 jobs/s,
  3–5 a frame at 380–480 fps in recorded windows), so no-record entries keep 200–2000 ulps.
- Restored `DroppedItemContainer`s (backpacks, item_drop) had no `LootInventory`: their food
  never spoiled and jobs piled in `spoil_pending` (quarry-run uid 32719, a scarecrow's backpack).
  Port `drop_container::load` (DroppedItemContainer.Load: contents + owner). TODO there:
  ServerInit's `ResetRemovalTime` on a load (restored drops never despawn in ours).
- DeductTimeFromFoodItem is a `#[probe::port]` (tag `ItemModFoodSpoiling+FoodSpoilingWorkQueue…`,
  loose) with `setDirty`; IL check: `setDirty` only marks an item without instance data, so
  `debug.foodspoilinginventoryhours` no longer dirties the containers by itself. No regress
  capture records that fn (only repro-io2x), so probes≠ are unchanged.
- Filtered regress (base = 0244bc70's build): food dataFloat max ulps
  quarry-run 1766→0 (state≠ 37→28), ai5-roam-warm 6086→0 (25→24), ai8-hunt 3866→0 (35→33),
  deaths-helispawn-s21 5508→135, corpse-gather-s1 player 6484→16, drops-backpack-s21 backpack
  46944→180 / trash 400→203; drops-backpack-s9, inv2-corpsepair-s3, physics-corpse-settle,
  combat2-deathmarker-s3, combat5-flame-s26, social2-*, vehicles3-deepsea, dropmove-eggs-s35:
  state≠ unchanged. Lockstep world checks have no records: unchanged path.
- End-of-window inventory tick (goal 2), measured with a temporary `#[probe::port]` on
  `server_update_by` and `--probes` = PlayerInventory.ServerUpdate (scratch invend.py logic: both
  streams on the report's clock, vanilla wall mapped linearly between the marks): herd2-savepose
  ours' last ticks −0.500…−0.202 s vs vanilla −0.518…−0.216 before the end mark, both stop
  before the disconnect; social2-poi-s38 the staying player within 5 ms, the leaving one 45 ms
  early (2 ticks each side). Neither entry has player temperature rows left on this branch, so the
  "one tick past" lead is closed. Vanilla's ServerUpdate records carry no user (loose): split
  players by phase.
- Chicken tick phase (goal 3, not started): FarmableAnimal queues TickHappiness on its own
  `FarmableAnimalNeedsWorkQueue` (not ClockTap's LivestockNeedsQueue), so captures have no record.
  Leads: a ClockTap hook on its RunJob for new captures; for existing ones, the first chicken
  snapshot whose health moved (Heal → SendNetworkUpdate every HealthChangeRate) in the tap's out
  stream.

# fifteenth pass: fix-gatherfarm13 (2026-11-18)

fix-gatherfarm13 (off fix-gatherfarm12 5f0afdc8, + origin/master 048e10fb). Truth: none new.
- TOD pin without recorded frames (the ~75 temperature entries with no "TOD timeFraction
  pinned"): cause = older captures have no ClockTap `frames` records, so `tod_samples` emitted
  none. Now the replay also emits `clock_ticks.tod_t` (send time on the pins' clock, value) and
  `tod_phase::by_time` fits a head start once the pins' clock starts (step-count intervals, best
  overlap; frames run while waiting are rerun / skipped via `TodClock.hold`). Fits: 17–26 of
  17–26 samples agree; head starts −0.045…−0.116 s. Filtered regress (14 entries, run 3898479):
  metabolism.temperature max ulps → 0–3 in 11 (was 13–533), e.g. combat3-metabolism-s2 533→0,
  antihack3-utf8tp-s8 307→0; 13/14 "better" state≠. Cause *entry counts* barely move (ulps left).
- Why the head start is negative: vanilla's end `server.save` runs a median 0.136 s (0.05–0.18,
  68 frame captures' `save_rt` vs `save-end-<n>`; scratch script savegap.py logic: max save_rt t
  − (mark − pins origin)) after its mark, and `save_gap::preroll` counts that as load gap. Tried
  saving ours at the real save time (save_rt, else +0.136 s) and shrinking the preroll: mixed
  (combat5-rad-s9 better, social2-poi-s38 differ 125→137, herd2-savepose bikes lose flag 0x8000,
  inventory temperature unchanged). Reverted; open lead for the end-of-window inventory tick.
  End-save `environment.dateTime` fell 2–3 TOD steps behind with the hold (ours' save is early by
  the same delay); fixed: `save_binary` runs the live clock on by the skipped span
  (`TodClock.save_lead`). Measured: end dateTime identical to master's binary (ce76e709) in all 14.
- social2-poi-s38 state≠ 432 vs master 430: −2 deathInfo rows, +4 rows of player 34185's
  temperature (metabolism 1 ulp, inventory 2 ulps; master 0). Fit interval [−0.0750, −0.0678) s,
  19/19 samples; both interval edges (RSF_EXP override, removed) also leave 34185 at 1–2 ulps.
  Master's phase (u ≈ 0) lies outside every sample's interval (span > 1 step), so its 0-ulp
  match is a phase the capture contradicts. Lead: end-of-window metabolism tick timing.
- FarmableAnimal needs ported (`deployable/farm/animal.rs`): TickHappiness (Mono double eval),
  sleep flag, eat/drink from coop slots 1/2, egg production into slot 3 (Random pinned by site
  `FarmableAnimal.TickHappiness`), Heal/Hurt every HealthChangeRate, pet love +15; coop sun check
  (`coop.rs`, SunSampler pose from bones.json, CanSee 100 m). Prefab fields via
  `RAW_FIELD_TYPES` "FarmableAnimal". drops-backpack-s21 chickens 10k → 3–24 ulps; others
  (combat2-eats-s18, social2-poi-s38) ~120–320 ulps = one 1 s tick: a restored chicken's tick
  phase/lastHappinessTick is unsaved (starts as on a load: first tick +10 s). Lead: Heal's
  SendNetworkUpdate every 10 s networks the stats — the capture's chicken updates could pin the
  phase. Botfarm coop repro not run (hatching takes 30 min; no debug fill command).
- social2-poi-s38 accepted (trailer on 09322344, pin fix-gatherfarm14-pin; 99add7c2 is the code).
- Next: metabolism tick lead. Player 34185 (social2-poi-s38) is 1–2 ulps off at the end save
  across the whole fit interval, so the TOD phase is not the cause: check which frame ours runs the
  last RunMetabolism / InventoryUpdate before the save versus vanilla (most pinned entries also
  differ by one 0.1 s inventory tick at the window end; herd2-savepose: ours one tick past). Start
  from `tod::late_hour` and the metabolism timer phase at the load; probe both with a frame
  capture (ClockTap `frames`) rather than reasoning from the decompile.
- Next: spoil per-frame pinning (goal 3, not started). The spoil queue round-robins 7 items a
  frame (fix-gatherfarm12, below), which is approximate. Recorded spoil jobs (2–17 a frame,
  median ~7; vanilla's ObjectWorkQueue budget is wall time) should pin the per-frame count where
  the capture has them, through a `clocks/pins.rs` field like `tod_t`, with the 7-item round
  robin kept as the fallback. If batch 15's failures (itemact-consume-s5, inv3-corpseuids-s8, …)
  turn out to come from fix-gatherfarm13-pin's spoil queue or deathInfo, take that first.

fix-gatherfarm12 (off fix-gatherfarm11 a1fad3c0, no master merge). Truth: none new.
- Ranking: `tools/regress-causes.py` (triage causes over each entry's newest `last-*`, digits
  masked; `--run PID` one run, `--all`, `--entries REGEX` lists carriers). Gotcha: `regress run`
  prunes old `last-*` dirs, so a baseline run's id vanishes for entries re-run since.
- deathInfo (60 entries): `combat::attacker_info` ports `AttackerInfo` (entity: short prefab
  name, SteamID 0, inflictor ""; HumanNPC/Scarecrow/Gingerbread: belt slot 0); attackerDistance
  = `Distance(initiator)` = the victim's OBB to the attacker's pivot (was pivot to pivot, ~0.6 m
  long); BasePlayer.WorldSpaceBounds' half-height sleeper box (`entity::bounds::world_bounds`).
  Filtered regress: state≠ better in 7 of 8 carriers. Left: NPC kills with no initiator in ours
  (scarecrow/sentry: NPC line), HumanNPC `DeathIconOverride` (TODO).
- Spoil queue (live play and captures without spoil records): one job per item per frame at
  240 fps rounds every deduction away above 2^17 s left (a potato never spoiled). Now
  round-robin 7 items a frame (recorded jobs: 2–17, median ~7; the budget is wall time).
  drops-backpack-s21 potato 6217 → 395 ulps; counts unchanged (not exact without records).
- Measured, not fixed:
  - Player/container temperature (136 entries): ~100 entries lack recorded frames/TOD pin
    ("TOD timeFraction pinned" absent in server.log), so the hour drifts by steps. Pinned
    entries: most differ by about one 0.1 s inventory tick at the window end (herd2-savepose:
    ours one tick past vanilla's last before the disconnect); a few by 1–2 ulps at the same
    hour (clocks4: arithmetic, Climate curve or biome weight). Vanilla's saved value is always
    a periodic (delta 0.1) UpdateContainer.
  - FarmableAnimal needs (19 entries, ~10k ulps): TickHappiness is not ported (stats stay as
    loaded; vanilla decays by HungerDecayRate 5/h etc. from entities.json). Port needs
    UpdateSunValue (SunSampler, CanSee), eat/drink from coop slots 1/2, eggs (Random draws),
    Heal/Hurt; restored chickens' 1 s invoke phase is unrecorded, so not exact in replays.
  - Corpse/backpack rest poses (56/52 entries): regress runs without `+rsf.physx`; the sphere
    model cannot match (PhysX line). trash-pile item ids/cooktime: loot re-roll timing.
  - `#[probe::hit]` fns are coverage only; probe records need `#[probe::port]`.

# thirteenth pass: fix-gatherfarm11 (2026-11-18)

fix-gatherfarm11 (off fix-gatherfarm10 a897cba4, master e21ff79b merged). Truth: none new.
- Goal 1, pickaxe CooldownHack: `BasePlayer.desyncTimeRaw` is cached once a frame in
  GatherPlayersToUpdate (ServerCycle, after Net.sv.Cycle); ours computed it live, so an attack
  sharing a frame with a Tick read 0 instead of the previous frame's ~0.025 s (probe
  `data/probes-cooldown.toml`, repro-gf11: VerifyClientAttack `timeSinceLastTick` 0, `desyncTimeRaw`
  0.023–0.028). Port: `attack::cache_desync` + `Player::desync_time_raw`. Also `TreeEntity.
  OnAttacked` re-inserted a TreeState cloned before DoBirds (extra birdemission). Gather gf9 r3
  2 → 0/85; new entry `gather-cooldown` (repro-gf11 r1) 3 → 1/87 (left: Client_SetJustAttacked on
  an entity in neither save, spawned and killed in the window — animal/AI, not gather). Live
  re-run on the final binary (f8ae5851, repro-gf11 r1 of its third `up`): 0/77.
  combat7-woundedhold-s7 81 → 32 differ, Regress-Accept for an unmasked unported
  `SpinUpWeapon.Server_SetSpinButton` (base run: IsActiveItem rejection); deaths-woundroll-s15
  91 → 30.
- Goal 2: farming.txt / farming-animals.txt world checks have no farm diff (out/det/gf11/f1, f2;
  vanilla captures gf8-farm-vanilla, gf9-farmanimals-vanilla reused, scenarios unchanged). Only
  live farm cause in regress outputs: deaths3-mountpickup-s33's restored ground corn grew slower.
  Cause: unsaved `terrainTypeValue`/`underWater` never set for a restored plant (terrain 0 →
  GroundQuality 0.22 < WaterQuality 0.35). `quality::restore_ground_caches`. Vanilla qualities
  measured with `data/repro/farm-ground.txt` + `data/probes-farmyield.toml`.
- Goal 3: console-spawned animal corpses now save `corpse {}` (gather-cooldown state 44 → 42).
  Left in gather windows: corpse rest poses (item_physics settle, not gather), animal deaths
  (AI). Ours run of a det scenario: `rsf-server +rsf.map <m2 map> +rsf.save <m2 sav> +rsf.auth dev
  +rsf.cfgdir none +rsf.lockstep 0.03125 +rsf.detfill/detids <vanilla det dir> +rsf.randlog …
  +rsf.scenario … +rsf.persist <end.sav>`, then `replay statediff <det-end.sav> <end.sav>`.
- Open: SpinUpWeapon RPCs (guns line); queue TCV refresh frames (FARMING.md); softcore gather_rate.

# twelfth pass: fix-gatherfarm10 (2026-11-17)

fix-gatherfarm10 (off fix-gatherfarm9 8cfc0dd8, master e8d6fa7d). Truth: none new.
- Goal 2 fixed: console-spawned ResourceEntity/BushEntity had no decor scale (InitShared), so the
  stone-ore's collider was full size → NoClip. `populate::apply_spawned_scale` in
  `lifecycle::server_init`. Gather repro 23 → 2/85 (left: 2 pickaxe CooldownHack, GATHER.md § Open).
  The 9 entries' numbers are unchanged by it.
- FINAL (2026-11-18): the join rephase is reverted (admission.rs = master's); all 9 pass at
  master's numbers or better (inv4 25 < 28). Why: the metabolism probe disproved the
  frames-siege/itemphys accept reasons. Vanilla's RunMetabolism (itemphys probe.jsonl) and ours'
  metabolism hurt on 37568 land at the same time with the rephase and without it, so its +1 is a
  delivery change, not a metabolism tick. Unproven, so reverted. The steps below are history;
  re-trying the rephase needs `TickReset` (BasePlayer.cs:11085) plus the session's own segment,
  checked against vanilla send times (`joinbursts.py`).
- Goal 1, the 9 worse entries: 7 fixed, 2 accepted (superseded by FINAL above). `randdiff` vs master: identical draws or only
  an EndSleeping/RefreshColliderSize interleave at a join (0 unpinned draws moved), so all 9 were
  update timing. Tools: scratchpad `sessdiff.py` (changed differing actions + ours−vanilla offset
  per session), `joinbursts.py` (sends after a Ready, vanilla tap vs ours.jsonl); temp env
  toggles (never committed) attributed causes.
  - clans-results-s33, cmds-terrainkill-s3, inv4-partialname-s28: the v4 rephase also ran on
    quick reconnects. Vanilla redraws `lastPlayerTick` only after 100 idle intervals
    (BasePlayer.cs:11085), else the grid continues: `TickReset` gates the rephase. Fixed (inv4
    25 < 28).
  - deaths4-sleeperwound-s23, inv3-pickupeat-s13, metab2-posy-s24, netvis-reconnect: 1fc38a21's
    phase-at-target in `grid_after` (the normal path too) took the next 10 s chunk's phase at
    chunk edges. Reverted to phase-now; a join's own segment now comes from
    `rephase_after_enter`'s slice (the chunk starting at its FinishLoading, ≤0.25 s after R0).
    Fixed, all back to master.
  - frames-siege-r2 (state +2: player metabolism calories/hydration/temperature ulps) and
    itemphys-poses-s40 (+1: a metabolism-hurt `client_setjustattacked` lands in #17): metabolism
    runs on the joiner's update grid, which the rephase now sets by vanilla's reset formula
    (first update in (R0+i, R0+2i] on the joiner's measured phase). Accepted by trailer. Open:
    a probe of vanilla's metabolism tick times would show which grid is right.
- Filtered regress on the final tree (the 9 + corpse/quarry/hackcrate entries): all pass but
  those 2; hackcrate-loot better. Full regress: run after the coordinator's merge batch.

# eleventh pass: fix-gatherfarm9

fix-gatherfarm9 (662fc232; the join rephase it carried was reverted in the twelfth pass). Gather
repro 27 → 23/85: corpse dispenser for console-spawned/restored corpses (1d8f8111), `entity.spawn`
manifest path order (1fc38a21), `TreeManager.OnTreeSpawned` (`entity/tree_spawn.rs`). Farming
with animals nearby bit-exact after `rand::shared::queue_draws` (ecd7e790). capdiff:gather can't
run on Linux (GATHER.md § Verification).

# tenth pass: fix-gatherfarm8 (2026-11-14)

fix-gatherfarm8 (off fix-gatherfarm7, + its re-merge a06b8889): Open 9 fixed, farming world check
bit-exact (FARMING.md § Server, the 2026-11-14 entry). New vanilla reference
out/det/gf8-farm-vanilla (tap with det.jsonl `todfrac`; census, det-invokes 0–6400, yield probe);
out/det/gf8-farm-vanilla-tod probes `TOD_Time.Update` (fraction, hour) per frame. Four causes:
fresh growables taken for restores (2a7bed91), TOD start phase, in-frame invoke order, growable
queue slot (a78d721d). Goal 4 (balloon `HealthThresholds` missing from a fresh dump): a stale
extractor (24f71981 predates 27afe91f), nothing to fix. Open 1 not resumed (below). Truth: none new.

fix-gatherfarm7 (off origin/master dcbaf805): Open 8 (planter deaths) and 7 (siege tower hurt)
fixed, 9 (pumpkin) located; rsf-farm in the gate's packages, its vectors test without `expect()`.
Open 1 (join rephase) not resumed. Truth to install: components.json from
out/truth-stage/gf8/26139947 (adds only `$inactiveSelf` to hurt triggers).

Branch `fix-gatherfarm6` (worktree /srv/agents/work/rf-gatherfarm2, off fix-gatherfarm5 d343a801 +
origin/master 54485dfc). Earlier passes: survey charges (fix-gatherfarm3), deployed quarries
(fix-gatherfarm2), splash/worm/grub/teas/BetterGenes/static quarries (fix-gatherfarm) — git log,
GATHER.md, FARMING.md.

## Done

| Item | Status | Evidence |
|---|---|---|
| Join-tick / `rpc updatemodifiers(own)` allow | reverted (Open 1): allow kept, admission as master | v1–v4 in git history (b9a2ce46, f2afd74f, dec2415f). |
| Quarry repro tooling | `clear`, `beside`, `spawn … x z`, socket stand-off 9.5 m | `crates/rsf-client/src/bot/script_ent.rs`, REPRO.md § Scripts, `data/repro/quarry.txt`. |
| Deployed ownership, eulerAngles | `BaseCombatEntity.OnDeployed` ItemOwnership share; `to_euler` MakePositive | `entity::held_owner::take_deployed_ownership`, `spawn::quat`; seen in the quarry repro's end state. |
| AntiHackPadding | seat padding, then the per-type overrides (Open 5) | `entity::bounds::antihack_padding`; fix-gatherfarm5. |
| Lockstep farm draws (Open 6) | keyed per vanilla method; RunUpdate/RainFactor on lockstep's InvokeHandler | FARMING.md; vanilla 0 → 371 of 371 farm draws on vanilla's state (out/det/gf6-farm-vanilla vs out/det/gf6/{base,new3}). |

## Diagnosis: the 0.09 s "clock offset" was not a clock offset

The report's per-action times count from each side's FinishLoading. Vanilla's FinishLoading goes
out ~0.1 s of realtime into the join frame (the Ready's handling, then the update's group
messages and snapshot, then EnterGame), while `Time.time` stays at the frame start; ours sends it
in the Ready's own step. On the shared (pins') clock the first action lines up (ai5-roam: 0.124 s
after ours' FL = vanilla's frame start + 0.125). What differs is `lastPlayerTick`
(`BasePlayer.GatherPlayersToUpdate`, realtime): vanilla's grid after a join counts from the
update's realtime R0, so the next update (modifiers' first send) is the first send-grid point past
R0 + `serverTickInterval`. R0 = the first group/snapshot send before the FinishLoading
(`modifier_sends::update_start`), NOT the FinishLoading itself (livestock-herd: R0 .7393, FL
.7629, modifiers .8193 — counting from FL put it a period late).

## Open

1. **Join rephase: dropped** (gatherfarm26 measured master's phase exact on join-metab-alive; the
   remaining join diffs are the dead rejoin's respawn EnterGame, see the gatherfarm26 section).
   History (code = master's, `rpc updatemodifiers(own)` allow kept). Versions:
   - v1 (R0 = FinishLoading, applied in `gather_players_to_update` whenever RECEIVING_SNAPSHOT):
     full set ran, ai5-roam passed (state 51→50), ~95 entries worse by 1–6 differ in the join
     phase (ours' modifiers a period late).
   - v2 (R0 = update start): ai5-roam and livestock-herd pass; misc15-familiarity, mutate-r2/r5,
     loot-countdown still worse, also with the allow restored. Cause seen in misc15: ours'
     EnterGame came 0.49 s after its Ready (it had come at once): the pinned R0 pushed the
     schedule of an admission that did not enter the game.
   - v3 (f2afd74f): rephase only after `enter_game_of` actually entered. Those 6 entries pass
     without the allow (ai5-roam state 51→50), but the full set: 25 fail without the allow, 14
     with it (master binary passes all 14), each by 1–2. ids2-dropzero: a dead joiner enters
     twice (PlayerInit, then the respawn); rephasing after the first pushed the respawn's
     EnterGame 0.32 s after the Ready (master 0.19, vanilla ~0.13).
   - v4 (dec2415f): rephase only an alive entry. Fixes ids2-dropzero, deaths4-sleeperwound-s23,
     inv3-corpseuids-s8; 11 still worse with the allow (frames-siege-r2, dropmove-holster-s3,
     clans-results-s33, combat-bites-s4 / vehicles-gunpairing, inv4-partialname-s28,
     itemphys-poses-s40, metab-lifestory-s3, shapes-modules-s17, world-paint, sja3-npcshots-s25).
     world-paint: the later first update moves out of the unscored join phase into action #12
     and shows an extra `spawn lamb`. Cause fixed (7d6b1fc9): a replay animal/NPC pin whose
     first track step falls in a joiner's Ready..FinishLoading started hidden, so ~40 animals and
     NPCs were missing from the first joiner's snapshot (`multi_pins::start_at_join`). Each other
     move needs its own evidence before a Regress-Accept; not done.
   gf24 (v4 re-applied on d85df715, stash `gf24-v4c`, admission.rs only; pins side is on master):
   7 of the 11 pass; worse: dropmove-holster-s3 76→78, clans-results-s33 30→31,
   shapes-modules-s17 57→58 (itemphys-poses-s40 was c64ce739's, accepted in d0c485fc).
   dropmove conn 8 (tap conn …470810), measured: Ready at 0, EnterGame update sends from +0.002,
   FinishLoading ≈ +0.021–0.029, next update's first `Entities` (the held revolver) at +0.061 —
   under `r + i`, so v4's `grid_after(r + i)` is one grid step late (base's ours-`now` rule was
   right here). The admission frame begins before the Ready is handled, by an amount the pins
   don't hold; NPC47's `clocks::vanilla::time` equals the pins' clock (±frame_lag), no help.
   Next: pin each join's next update start from the tap (first S2C `Entities` flush after the
   FinishLoading update, `modifier_sends::enter_games` beside it) and rephase onto that pin;
   check it on these 3 + the 7 that v4 fixed. The jointick probe (data/probes-jointick.toml,
   data/repro/join-tick.txt: watch `this.lastPlayerTick` at EnterGame) can confirm the
   rule; gotcha: vector keys (`state`/`clock`) on a BasePlayer fn break the boot.
   Next, if resumed: per failing entry, check whether the newly scored key is a pre-existing
   join-snapshot/subscription mismatch (vanilla's packets before #1 in tap.jsonl), fix those
   first, then reapply v4. v4's code (not on master): `git diff f59d379c dec2415f --
   crates/rsf-server/src/entity/admission.rs crates/rsf-server/src/notify/pins.rs
   tools/replay/src/modifier_sends.rs tools/replay/src/multi_pins.rs` (+ re-pin windows for the
   `enter_games_by_user` key). Still not resumed in fix-gatherfarm8 (context spent on Open 9).
2. **Quarry repro: pinned** as `quarry-run` (repro-gf4 r5). Its last two diffs, explained, not fixed:
   - `rot.y` 90.00001 vs 90: `building::geom::euler_angles` is `spawn::quat::to_euler`, not
     Unity's native eulerAngles. Switching to `math::unity::euler_angles` makes it exact (test
     input: female socket q (-2.1855694e-8,0,0,1), LookRotation(+x)) but moves BallistaGun /
     mortar aim probes by 1–3 ulps in 7 entries (hang-spread-s29 1974→2809: mortar gun 38018's
     ClampPitch). Adding `StoredRotation::new(rot)` at `spawn_construction` (patch idea: insert it
     beside `PlacedRotation`, networked angles = its euler) improves state≠ in 10 entries and
     passes combat-bites/vehicles-gunpairing, but hang-spread, drops-backpack, deaths-npchits,
     netgroup-anchorflip, netids-spawnpins stay worse on probes≠. Vanilla's transform holds
     `placement.rotation` (Construction.UpdatePlacement), so the next step is the mortar/ballista
     child's root path (`vehicle/ballista` `PlacedRotation` vs the parent's `rotation_of`).
   - Output item UID 32880 vs 32897: vanilla spawned scene-SpawnGroup loot out of the bot's view
     (unsaved: `BlockSpawnedEntitySaving`); ours has no spawn-group data for bigmap 2000/2026.
     Reserving the pins' `clocks.loot` ids past `uid_base` (768689af's parent, dropped) fixed it
     but made 9 entries worse: it also reserved pair-less records and containers ours spawns.
   The repro (repro-gf4 r4/r5: places, fuels, starts, two cycles, stops; 0–1/30
   differ). The crater spawns on the finder's cell (`spawn survey_crater 0 -260 490`), the bot
   9.2 m off; `beside FuelStorage` / `beside EngineSwitch` teleport next to the children (3 m and
   9.5 m up the quarry; walking runs into it, and standing at the child's height inside the body
   is an InsideTerrain kick). End-state fixes it showed: ownership (`take_deployed_ownership`),
   `rot.x` −2.5e-6 vs 360 (`spawn::quat::to_euler` now uses Unity's MakePositive). Left:
   `rot.y` 90.00001 vs 90.0 (1 ulp, socket rotation math); output item UID (vanilla spawned
   animals in between: uid counter, not the quarry); r5's one differ is a `killplayer`
   backpack entering view. Not pinned as a regress entry yet (`task regress:pin -- out/botfarm/repro-gf4/r5 quarry-run`).
   History of the placement refusals (all vanilla's, ours agreed):
   "Blocked by Tree" (-130,-530), "Cannot build this close to Water Treatment Plant" (230,-20:
   228 m away — large monuments block ~300 m), `error_notstableenough` = the 15 m SphereCheck
   hitting Prevent Movement (layer 28) rock colliders (-620,470; ours' debug line
   `rsf_server::building` "SphereCheck … failed" names them), "Blocked by Frog/Ore" (fixed by
   `clear 22` after the crater spawn), "Blocked by Player rsfbot0" (the bot inside the quarry's
   DeployVolumeOBB, ±10×8 m: crater now spawned 9.2 m ahead). (-260,490), the one bigmap cell
   the offline finder passes (terrain, topology, monument radii, no layer 21/28/29 static within
   18 m; scratch tool, not checked in: rsf-map + rsf-physics `PhysicsWorld::from_map` +
   `ColliderLibrary::load(colliders5.bin)` + `overlap`), still `error_notstableenough` (r13):
   the crater lands 9.2 m off in a random direction, outside the checked sphere. Next: check
   the crater's own spot (finder at the crater, then `teleport` 9.2 m away facing it, `spawn`
   with a fixed direction), or relax to any spot the finder passes for both. Own vanilla (down
   now): `BOTFARM_REPRO_RUN=repro-gf4 botfarm repro up --server-dir …/26139947-gf2 --port 29460`.
   The `rsf_server::building` debug line in `socket_mod_overlap::sphere_check` names the
   colliders a SphereCheck hit.
3. Side findings: gone (gf24 re-replay at 8857f79e, out/truth-stage/gf24/r3, r11). r11 #36/#38
   (hive dies with its oak) 2 differ → 0, fixed by 4ad27f92 (tree additions); r3 0 differ.
5. **AntiHackPadding** (gathering research #14): ours lacks vanilla's overrides (SurveyCrater
   and BaseNPC2 2, PlayerCorpse 0.9, NaturalBeehive and DoorCloser 1, ServerGib 3, Shield 0.75
   or 3 for a bot's, Chandelier length + 0.25) and a mounted player's = its seat's
   (BasePlayer.cs:16812). Split: the seat padding landed alone (93d21eb8). The per-type
   overrides are vanilla-correct (livestock chicken melee hits now pass as in vanilla) but
   expose ordered `LookupEffect` draw misalignment (`Random.Range` per particle/decal, consumed
   in call order from the pins' draws) behind pre-existing divergences:
   - decay-vehicles-s20: melee gathers on a `player_corpse` (0.9) at +56.944/+85.049 now pass
     (were MeleeHack 0.1007/0.1159 m > 0.1) and draw at vanilla's times (+56.944's state is
     vanilla's call 2 exactly). Ours' extra car `PlayerHurtFrontTrigger` hit at #124 (+68.812)
     was already drawing on master, hidden because the gather draw was missing. Now it shifts
     every later call by one, so flesh decals flip entry↔exit.
   - sja2-flamepin-s10: the corpse hit at +57.903 (was 0.287 m > 0.1) lands on vanilla's draw
     time (11/11 calls). The pairs from +80.8 are still off vanilla's times (minigun/wolf hits
     at #98–#101).
   (`replay randdiff <entry>/rand.jsonl <last-dir>` for both runs.) The bullet flesh effects did
   not vanish: the shifted draws gave them other names. Both entries are accepted with this
   evidence; the full set otherwise passes, about 35 entries better (ai8-hunt differ 16→9,
   ai9-bears 34→28). Chandelier and a bot's Shield: done (56bf2efb).
6. **Farm draws under lockstep: done** (fix-gatherfarm6). Before: under `+rsf.lockstep` the farm
   drew from its own stream (only a pinned `SiteRng::Unity` was copied in), so none of vanilla's
   371 farm census draws were made on vanilla's state, and every `with_farm` call was a
   `fill: no GrowableEntity` miss. After: 371/371 (`UpdateHealthAndYield` 264,
   `PickWeightedGeneType` 102, `TryAward` 5); 0 fill misses before census frame 2600; all 680
   later misses (RunUpdate jitters of p1's hemps and p2's corn/hemp, p1's rain factor, 7
   TryAwards) are entities vanilla destroyed at 2600/5600 (planter deaths, Open 8). World check:
   blueberry/pumpkin genes, ages, states and wheat now equal vanilla's (pumpkin yieldFraction
   2482 ulps). rsf-farm vectors pass. Repro: vanilla `OUT=out/det/gf6-farm-vanilla FRAMES=6400
   RSF_DET_RANDLOG=1 RSF_DET_INVOKES=0-6400 RSF_SCENARIO=… tools/locked.sh vanilla sh
   tools/determinism-run.sh` (SERVER_DIR=…/26139947-gf2, PORT=29470); ours `+rsf.lockstep 0.03125
   +rsf.detfill/detids <that dir> +rsf.randlog … +rsf.scenario data/scenarios/farming.txt
   +rsf.persist …` with `RUST_LOG=info,lockstep=debug`. Left: restored plants at lockstep start
   keep ours' timers (their jitters unkeyed); `CreateStaticPlants`' `Range(0, count)` unkeyed.
   The nested `X+Y.RunJob` strings in rsf-farm/rsf-deploy are vector `fn` keys, not draw sites.
7. **Siege tower hurt: fixed (fix-gatherfarm7).** Probe (repro-gf7 r1, `data/probes-siegehurt.toml`,
   `data/repro/siegetower-hurt.txt`): a fresh tower's `PlayerHurtFrontTrigger`/`RearTrigger` never
   run `OnEnable` — they are `activeSelf` off in the prefab (truth `$inactiveSelf`, VehicleDump.cs;
   also the horse's front trigger and the minicopter's KillTrigger, which BaseHelicopter toggles).
   `vehicle::hurt::triggers` keeps such a trigger off unless its owner toggles it. Needs the staged
   components.json (out/truth-stage/gf8/26139947: installed components.json + `$inactiveSelf` only).
   decay-vehicles-s20 differ 39→29, state≠ 237→236. Old notes: The host is not a car: it
   is siege tower 35563 (`siegetower.entity`), respawned by the bot's console command in #124 at
   (706.52, 4.47, -674.86) on top of player 34859; ours' `PlayerHurtFrontTrigger` ticks 0.38 s
   later for 4 (DPS 4, tick rate 1; the siege triggers' `SourceEntity` is null in truth, so no
   speed multiplier and no mounted/parent exemption) and draws the impact's `LookupEffect`.
   Vanilla's Entities for the tower go out at the same time as ours (tap 69.11 vs ours 67.51,
   the bardoors/camera spawns give the same 1.58 s base offset), same pose; vanilla sends no hurt
   and the client then walks through the tower's spot (ours: AntiHack NoClip on the tower at
   +0.98). Vanilla code has no toggle for siege triggers (BaseSiegeWeapon/SiegeTower never touch
   them). Next: probe it (botfarm repro: `spawn siegetower.entity` on a standing bot, watch
   OnTriggerEnter/OnTick of the tower's `TriggerHurtNotChild`) before changing `vehicle::hurt`.
8. **Planter deaths: fixed (fix-gatherfarm7).** The path was `BaseCombatEntity.UpdateSurroundingsOnDestroy`
   (ours had it), not StagedResourceEntity (GrowableEntity is a BaseCombatEntity). Ours' queue got the
   plant's bounds at twice its position: a planted seed's `Transform` is world but `world_frame`
   treated the slot child's as local. `entity::bounds::WorldTransform` marks it; the planter's
   GroundWatch then fails and it gibs with its plants at 2600/5600 (out/det/gf7/a3: planter set
   equal to vanilla's). Old notes: In the farming scenario
   vanilla destroys p1 and its hemps at frame 2600 (h3's `PickFruit`: hemp disappears after
   harvest → `Die`) and p2 at ~5600 (c3's `RemoveDying`); ours keeps them. Vanilla's only
   `GroundWatch.PhysicsChanged` caller is `StagedResourceEntity.UpdateStage` (GrowableEntity's
   base, via `OnHealthChanged` → `UpdateNetworkStage`), which broadcasts
   `OnPhysicsNeighbourChanged` to entities in the plant collider's bounds; the planter's
   GroundWatch then fails. Unconfirmed: truth doesn't dump `StagedDestructionEntityInfo`, so
   whether plants have stages (UpdateStage returns early without) is unchecked; probe
   `GroundWatch.OnPhysicsNeighbourChanged` on the planter first. Ours never notifies GroundWatch
   from a plant. Next: port that call
   (`building::ground_watch::on_physics_neighbour_changed` for each entity in the bounds), check
   why vanilla's planter check fails at the scenario spot.
9. **Pumpkin yieldFraction: fixed (fix-gatherfarm8).** Not the TCV draw's site: ours' fresh seeds
   skipped ServerInit's qualities (template `Restored`), so the planter's caches took draws 1–3
   instead of 3–5; then the TOD skip frame (Climate temperature one step behind on 1 in 16 frames),
   then the queue's `CalculateWaterConsumption` refresh drawing before vanilla's slot. Tools that
   found them: `replay`-free per-tick compare of the yield probe against a temporary eprintln of the
   same fields; census gaps (`s1` of one record ≠ `s0` of the next = an uncensused draw, e.g. the
   queue's TCV between `RefreshColliderSize` and `JunkPileWater`). Gotcha left: the queue now
   runs after ServerCycle but before ours' FixedUpdate-equivalents; a vanilla Update-phase draw
   between ServerCycle and BudgetedUpdate (AI queues, DroppedItem) would still misplace its TCV
   draw. Old notes: Per-tick probe of
   `UpdateHealthAndYield` (vanilla out/det/gf7-farm-vanilla-probe with `data/probes-farmyield.toml`,
   same run as gf6-farm-vanilla; ours: a temporary eprintln of the same fields, removed): the 198
   ticks of d1 (4017) agree in every input except `TemperatureQuality` from tick 20: p3's
   `plantTemperature` TimeCachedValue (refresh 20 + U(0,5) s) refreshes 2 ticks early in ours
   (vanilla tick 22: 0x3f2515b6; ours tick 20: 0x3f24ffc5). The planting frame's 3 unkeyed TCV
   draws take vanilla's states (ours f53 = vanilla f52 gap), so suspect which TCV gets which draw,
   or an earlier refresh vanilla makes of p3's caches. Next: probe `TimeCachedValue`1.Get` callers
   (watch `this.refreshCooldown`, `cooldown`) on p3 in vanilla. Also seen: vanilla's probed
   `this.health` of d1 starts at 10 (0x41200000), ours' farm health at 99.9 — check what the probe
   path reads before trusting it.
4. Unchanged: softcore `gather_rate` untested; sprinklers wait on the fluid IO network; dq1's
   same-frame invoke-vs-scenario tick.

## Merge notes

- fix-gatherfarm7 gate (f324bc49, RSF_REGRESS_TRUTH=out/truth-stage/gf8/26139947): build, test
  (rsf-farm included), clippy, porttags pass; regress 160/166, the 6 fails all better on differ with
  one cause back each, passing on installed truth (so the staged `$inactiveSelf`); accepted
  (vehicles2-horseupdate: ours' extra `player hurt` lines 22 → 13). Install the staged
  components.json at merge (it is the installed one plus `$inactiveSelf`), else these 6 entries
  and decay-vehicles-s20's gain revert.

- Truth: none. No pin changes (the `enter_games_by_user` key went with the revert).
- fix-gatherfarm6 gate (dfc430f6, master 21cc283b's ratcheted pins): 163/166; state≠ +2 over
  master's ratchet in hackcrate-loot (307>305), alloweditems-crateuid-s7 (185>183),
  netgroup-anchorflip-s14 (172>170). Same entries vary across today's binaries (rf-io6's run
  306/184/172, another 305/183/170), and the change is lockstep-only, so suspect run variance:
  next, rerun the three twice with this binary, then `replay randdiff` against a 305 run before
  any accept. Not gated yet.
- fix-gatherfarm6: Open 1 not resumed (no per-entry evidence gathered). Lockstep-only change:
  replays don't install `Shared`/`InvokeHandler`, so their farm draws are unchanged.
- fixgate's PKGS does not test rsf-deploy; run `cargo test -p rsf-deploy` too.

# fix-gatherfarm31 (2026-11-20): a player's NetworkPositionTick tail

- BasePlayer.MovePosition runs BaseEntity.NetworkPositionTick: a send + group-invoke reschedule
  on a change and six calls after (`entity/position_tick.rs`). MountedPlayerSync calls it every
  frame for non-parented riders (`vehicle/mount_sync.rs`), so a stopped mount keeps sending.
  deaths-npchits-s14 player 22664 on mortar 34116: vanilla's invoke run 18.26 reschedules from
  the tail (next run 23.28); ours had no send after 18.238 and ran 25.78. 52→34 differ.
- A/B vs a7a62833 (20 mount/vehicle/antihack/group entries): only deaths-npchits-s14 moves.
- vehicles47 merge: a `Parent` seat's rider stays unsent (`place(…, sent: false)`, no tick, reschedule
  as master); the per-frame MovePosition and its tail run only for unparented riders.
- After both merges (master 5be0387f): the 20 + inv5-beartrap-s31 + phase-terrainslice-s1 pass;
  deaths-npchits-s14 32 differ (base 52).
- Vectors: `data/vectors/server/position-tick/` from `data/scenarios/position-tick.txt` (mortar
  mount/dismount; CAP/PER_SHAPE in its header). 15 player vectors pass (change + reschedule, 0→6,
  idle at 6, reset); a limit of 5 fails one. Other `this` types skip (HasBrain unset: not ported).
  Invoker + non-saved fields: `entity/position_tick_vector.rs`; `position_tick::step` is shared
  with `item_physics::net_position` (one invoker per tag: that one is `vector = skip`).
- Batch 125 failed 3 (combat-kill-s3 69→72, sja2-firespread-s35 140→146, siege-wire-s4 86→95):
  `changed` compared the move's own before/after, so a respawn's earlier Transform write read as
  no change and a saturated tail dropped vanilla's send (combat-kill player 22661: vanilla and
  base send at 78.88 after its respawn, gf31 didn't; its 5 s group invoke then ran 84.388 vs
  vanilla 83.896). Now `position_tick::tick` = moved since the last tick (`TickedAt`): all 3 back
  to base, tail kept (distinct send frames vs vanilla: siege 33063 422→956 of 1367, firespread
  35846 101→248 of 272), the 22 pass, deaths-npchits-s14 32.
- Harness: a rider's `basePlayer.mounted` isn't compared when its seat isn't a vector node
  (`vector::unbuildable_leaves`; the bench can't seat it).

# fix-gatherfarm32 (2026-11-20): subscription pass drift — gate measured, split parked

Branch off master, merged cc14a888 (gf31 = batch 128). Scratch gf30/ (members.py, sentids.py,
chain.py, *.sh); copies out/gf32/{farport,h1port,h1port2,h1port6,gp}.
- sub_passes (961b2a86): frames chain send to send, not from the burst's first send (a 7 ms
  emission was several pinned passes). gunpairing pins: user 0 126→90 (ours 81). A/B vs master
  cc14a888, 10 entries (gunpairing, combat-kill-s3, siege-wire-s4, sja2-firespread-s35,
  inv5-beartrap-s31, phase-terrainslice-s1, netvis-reconnect, join-metab-alive, frames-siege-r2,
  mortar-r12): all numbers equal (pinned_tie only decides ties).
  Limit: no gap rule is right — a 6-player pass pauses 15 ms mid-emission (h1port6 conn 63249 at
  8.34, one gate call), high-prio → limited pass can be 8 ms. Chaining through Entities sends
  merges the latter (chain.py): worse. Real fix = ClockTap `subs` records (TODO in sub_passes.rs).
- `botfarm --save F.sav` (cabd587b): boot vanilla from a window.sav (.map beside, bigmap name).
- Gate mechanism, measured: docs/net/REPLAY.md § Groups. Ours' loop (`entity/network.rs`) matches.
- Parked: vehicles-gunpairing user 0 7.458 L335 E0 → 7.566 L11 E14 (ours 7.455 L346 E13, then one
  pass behind). Only action = `teleportpos -10,31.3,-100` at 5.172, Ticks steady. Decompile: the
  GroupLeave sources are the static gate, RoomOcclusionDelivery (server.occlusion 0) and
  spectate's InvalidateSubscriptions; a 2nd pass < 1 s needs IsReceivingSnapshot. Repros
  (bigmap; hunt-1 save with 1 and 6 bots, same action) never split. Don't pin it.

# fix-gatherfarm33 (2026-11-20): UpdateNetworkGroup invoke fire frame pinned

Off master, + fix-gatherfarm32, master 7ce32347. Scratch gf30/ (tpdelay.py, ab33.sh); out/gf33/.
- Cause (vehicles-ramupdate user 5): teleport 14.024, vanilla's invoke ran +5.019 s (19.043, past
  the 19.031 player update: limited pass 19.157, chain 20.282 …); ours +5.000 (19.025, before
  the 19.029 update: chain 20.029 …, one update early). pinned_tie never applies (2 updates off).
  deaths-npchits-s14 user 1: same shape (vanilla's switch 45.792, 18 ms after its 45.774 pass).
- `group_switches_by_user` (tools/replay group_invokes.rs) + `entity::group_pins::invoke_due`
  (±50 ms guard, pin used once, debug line "group switch pin"). Dropped for captures with ClockTap
  `frames` (npchits, firespread, beartrap, deaths2/3, mount-*: 0 pins) — derivation from frames is
  the follow-up.
- A/B vs 7ce32347, 25 entries: gunpairing 139→136, ramupdate 109→107, helispawn 56→55, 22 equal.
  gunpairing's "cause back" (extra client_setjustattacked(other) at conn …9301 #51): ours' sends
  of that RPC to the conn are identical base vs mine (11, 40–58 s; vanilla 2): #50 now matches
  vanilla's group enters and the report pairs the old extra into #51. Accepted with that.
- Frame derivation tried and reverted (008f6837 / 301c81a2): `clocks::frames::invoke_fire` mapped
  ours' due through `vanilla_now` onto the recorded frames' Time.time; deaths-npchits-s14 32→53
  differ, user 0 matched passes 60→17, switches ~2.5 s late (25.775 vs vanilla 23.275). Time.time
  lags wall in these windows (carrepel: realtime − Time.time 41.96 s at the end save), so it
  needs the pins-clock↔Time.time warp first — its own item. Frame captures stay unpinned.
- Lead: rejected pins (no ours invoke within 50 ms): gunpairing 11/42, ramupdate 4/28,
  combat-kill-s3 6/18 — why ours' invoke is that far off there is its own cause.
- Batch 138 (9f2859e8) failed 7 entries outside the 25. netvis-reconnect user 2: vanilla drains
  the switch 4 ms after it (21.465 → 21.469, the next frame's update); the pin put ours' switch in
  the update's frame after the update, so 517 snapshots went one update late and mushroom-cluster
  26438/26442/26444 (dirtied 2 ms after) went twice (update queue 64.716, snapshot queue 64.843;
  vanilla once). spawns-unsaved-s4 user 2 the same (14.447 → 14.455). Vanilla's frame order is
  ours (ServerMgr.Update → ServerCycle, then InvokeHandlerBase.LateUpdate), so group_invokes.rs
  pins a frame early when the first Entities follow within 0.02 s (`update_follows`; frames
  captures stay unpinned). turret-flap-s12 #138: pinned switch = vanilla's (68.498), ours'
  client_firegun ~70 ms early (68.498/68.696 vs 68.566/68.773) — turret fire cadence is a lead.
  Scratch gf30/passgap.py, gapcmp.py (switch→pass phase vs vanilla), contentdiff.py.
- Lead: vehicles-gunpairing user 3's third switch (vanilla/pinned 93.383) runs unpinned at 91.475
  with the frame-early pins (its schedule moved 88.38 → 86.48); 136 → 138 vs the old pin, master 139.
- Batch 143 failed siege-wire-s3 31→42, vehicles2-ramleave 18→21, inv3 20→21: "any Entities
  within 0.02 s" mostly caught `ServerUpdateOcclusionParallel` found pairs (another player + its
  children, every frame, +1–5 ms) — 16 siege-wire switches led while vanilla's drain came
  +42–111 ms later. `update_follows` now wants a snapshot of an entity the conn didn't hold
  (`hold`: snapshots, destroys, group leaves) in a group the switch's enters subscribed, players
  and their children skipped. siege-wire 31, ramleave 18. Accepted: inv3 21 (user 1's 91.44 lead
  is right by the drain, but puts ours' switch 1.3 ms before NPC 28869's SignalFromServerEx that
  vanilla sent 3 ms before its enters: ours' update phase, not the switch, is a frame off) and
  turret-flap 96 (no lead involved; the turret cadence lead). Debug trick: env-gated file writes
  in `switches_by_user` (stderr is swallowed under `regress run`); scratch gf30/near.py.

# fix-gatherfarm34 (2026-11-20): save gap's end part after the mark (40f8c39f)

- Cause of the +0.080 s command lag (turret-flap-s12) and `clocks::vanilla` Shift: preroll held
  both save gaps at the start; the end part (save-end mark → save frame, ~75 ms) belongs after
  the mark. Ticks (`tt` on SimTime) and the end save were already on vanilla's clock.
  `EndSave::end_gap`; Shift now logs ~0.
- Tried and dropped: due() on `vanilla::time` (ticks moved off the end save; needTick one tick
  off, 9/10 clock entries' state worse); turret-only (turret-hostile 40 → 61 too).
- 10 entries: turret-flap 96 → 86, decay-vehicles 14 → 10, 5 equal; worse turret-hostile 40 → 62
  (sentry fight from conn …6330 #66 35.8 s: decal side, then an extra death/respawn; AntiHack
  too_far 36 → 95), clocks2-warp 92 → 94, horsedecay state 114 → 117. Main gates as measurement;
  triage the moved list in clusters (frame-phase ports lost their 75 ms offset).
- Scratch gf30/ttwall.py (vanilla wall vs Time.time around a stamp, last tick per clock).
- Gate 154: 38 moved, all accepted by trailer (cluster triage in the accept commit).
  - frame_origin is not a frame instant: the opening lands 0.9–4.2 ms before vanilla's next
    frame, at the end of a long one (sends flush at frame end; gf30/originphase.py). The save is
    on frame + lag. Without `+rsf.framegrid` each step re-phases ours' frames, so an anchor would
    hold only until the first packet: not done.
  - deaths-npchits (player 22664 on a mortar): the 17.933 invoke now fires in the frame of the
    last rider-sync move, after it, so no reschedule; in base one more move fell a frame later.
    Sub-frame phase, accepted. Gotcha: vanilla MovePosition probes are capped at 40 per wall
    second (probes.auto.toml), so their ~1 Hz bursts are not vanilla's cadence. Lead: ours' sync
    moves stop at 17.937 while 22664 stays mounted until 21.66 (gf30/bursts.py RUNDIR CONNSTART).
  - Lead: ours' group chain for 22664 runs ~0.14 s early (5.454/22.939/28.065 vs vanilla
    5.593/23.082/28.211; first schedule 0.452 vs vanilla's move at 0.578).

# fix-gatherfarm35 (2026-11-20): frame grid by default on frame-record captures

- Both gf34 leads resolved. 22664's sends match vanilla change for change; the run ends six
  `NetworkPositionTick` sends after the mortar stops: 22 ms on ours' 4.17 ms free frames, 37 ms
  on vanilla's, which decides the 17.93 invoke's reschedule (gf30/posruns.py, runend.py). The
  0.14 s is a uniform conn-relative shift (inbound ticks too): the join handshake, not a server offset.
- `DetermConvars::frame_grid` is `Option<bool>`, unset = grid (only windows with frame records
  get one); `+rsf.framegrid 0` / `RSF_REGRESS_FREE_CLOCK=1` = free clock for A/B. The entry flag
  `frame_grid` is gone.
- A/B on 10 frame-record entries (free → grid, differ): attacked-fireball 54→31 (state 191→118),
  deaths-npchits 51→32, weaponmod 28→26, proj-water 23→21, estvel 35→34, sja3 47→46, ai12 10→9,
  build2 38, ids3 42; worse inv5-beartrap 40→43 (conn …6855 CLIENT_BatteringRamUpdate
  extra/missing at 30.04/32.75/33.79, periodic vehicle send re-pairs). Probes worse on Ballista:
  weaponmod 82→384, build2 296→545 (ClampYaw/RotateBallista pairing; tick pins run on the pins'
  clock between the rider's inputs, and the grid batches a frame's inputs). Run dirs out/gf35/.

# fix-gatherfarm36 (2026-11-20): ballista tick pins on frame steps

- The grid's batching is vanilla's (a frame's packets, then the tick). `tick_pins::due_now`: on
  the stepping grid a pinned tick/send is due anywhere in the stepped frame (`grid::frame_end`),
  else at or before the pins' clock as before.
- gf35 → gf36 probes≠: deaths-woundroll 260 → 0, build2-portal 545 → 140 (free clock 296),
  inv5-weaponmod 384 → 136 (free 82: ClampYaw parentYaw, TryRotate), deaths-npchits 1683 → 1515;
  ballista-r2/r5/r10, frames-siege-r2, siege-wire-s1, siege-anchor unchanged. Sends on frames
  had no measured effect on these 10 (kept: same mechanism).

# fix-gatherfarm37 (2026-11-21): probe re-split; grid opt-in per entry again

- `tools/replay/src/probe_resplit.rs`: a balanced run of ownerless (user null) calls takes
  vanilla's window cut when every pair is equal and window-relative stamps agree within the
  longest recorded frame + 0.03 s (measured ≤ 0.025 s: gf30/stampoff.py). weaponmod probes 82→0,
  build2 296→29. npchits' 1515 are not attribution.
- Full 185 grid vs free on one binary (out/gf35/full37.txt, free37.txt, free37b.txt; gf30/gridcmp.py):
  all 42 grid fails pass free. Grid default reverted: `frame_grid = true` on the 40 better/equal
  (list in commit 7562e27b); ai11-critters out (free better). npchits/woundroll better on numbers
  but cause back on the grid: left out.
- Grid causes to fix before the default flips (gf30/divset.py A B = diverging actions only in one):
  - corpse-gather-s1 = hurt2-helikill-s1 (hunt-11/s1, 44→69): scrap heli 24872's kill of player
    22877 (free 47.38, type 12) never lands. RSF_WATCH: grid spawns the heli at vt 52.716 and its
    first recorded pose (y 4.0923, above spawn 4.0) lands at 52.767, so `Track::velocity().y > 0`
    and the triggers stay off; free spawns it already on that pose (52.698). No `hurt_enters` probe
    in the window. Next: the pose pin's clock vs the grid's spawn frame.
  - deaths4-corpseorder-s8 22→34, rotport-canrotate-s36 49→63, inv4-partialname 25→30: replies
    one action over (deaths, chat.add/note.inv, clan rpcs); each needs send time vs boundary.
  - ai roam/events27/loot-countdown/clocks4/siege etc.: state +1..+12, statediff per entry.

# fix-gatherfarm38 (2026-11-21): hurt pins on the physics step's fixed time (batch 194)

- A catch-up frame (dt 51 ms) runs a FixedUpdate due up to a frame earlier. Vanilla stamps the
  trigger enters at that step, and `PhysicsStep::at` / `hurt::step_clock` now match them there.
  The helikill grid residue was 69 → 44 differ (= free). Details are in f481de17.

# fix-gatherfarm39 (2026-11-21): a bot's leave on its DisconnectReason's frame

- Repro: `data/repro/leave-credit.txt` + `data/probes-leave.toml`. The run is
  out/botfarm/repro-gf39/r1 (BOTFARM_REPRO_RUN=repro-gf39, install 26139947-gf2, port 29900; down).
  ServerMgr.Update runs Net.sv.Cycle and then BasePlayer.ServerCycle. So the frame that reads the
  DisconnectReason drops the leaver before LifeStoryUpdate, and it is credited up to the frame before.
- The tap's inbound `tt`, or a frame derived from ClockTap records, gives that frame. The leave now
  goes to `grid::at_time(tt)`. The old floor(stamp + LATENCY) snap is kept only for leaves without
  a client DisconnectReason.
- Grid trial on all (out/gf35/grid39.txt) vs the same code without the port (grid39base.txt):
  22 better (state −52), 0 worse. The 11 entries that went FAIL → PASS are opted in (bbc72912).
- Gotchas:
  - out/gf35/grid38.txt is not a same-code baseline: its probe deltas (hundreds) come from code drift.
  - The `regress run` child's stderr is dropped, so debug output must go to a file.
- Left on corpse-gather/helikill (grid): 22912 secondsAlive and secondsSleeping −3.906 ms, a frame
  missing while asleep (join/wake, not the leave); 22694 alive −3.904 ms, same class. Next: compare
  ours' first credited frame after the respawn/wake with vanilla's.

# gf40 notes (superseded by fix-gatherfarm41 below: "pins 21.72843" was user …001's check at another time, not the kill)

- Grid 34 differ vs free 22. Conn …907583 #12/#13 straddle on the death destroys of user …001 (conn …266000).
- Vanilla's sequence (frameCount from the tap's inbound `f`):
  - teleportpos with garbage args (`global.teleportpos  \xff\xfe\xc0`, parses to (0,0,0) on both sides;
    io13's Arg port has it as a test case) runs at frame 126718. Recover runs at 126762.
  - ValidateAgainstTerrain (frameCount % 64 == netid 32688 % 64 = 48) ran at 126704 (false) and at 126768,
    which killed it (inside terrain).
- Ours, from a kill-time debug: killed by the pinned check of frame 126704 (pins 21.72843), with the
  player already at (0,0,0). So the teleport packet lands ≥ 14 frames (55 ms) early against the pinned
  terrain checks. Packet-to-packet timing across conns equals vanilla's to the ms.
- Mechanism: packets ride `frame_t` (Time.time + warp anchor). `terrain_checks` ride warped wall stamps of
  the probes (`clocks::terrain_check_due`, window (clock − delta, clock]).
- Per-check offset (scratchpad gf30/pinoff.py ENTRY PINS):
  - Pins time minus the check frame's Time.time on the pins clock, along the window: −2.029..−2.040 s,
    i.e. constant ±6 ms, no drift.
  - The matching is weak: only 34 of 940 pins paired, pairing by a first-row shift. The constant part
    is the script's shift guess. Re-measure with an exact pairing (probe row → its pin) before trusting
    the 6 ms spread. A 55 ms gap does not show up there, so check the window open/anchor
    (`populate::pinned::clock` origin vs the grid's `open`) for this multi-session window.
- Proposed fix (main's call): on the grid, key pinned events by vanilla frame → grid step (the mapping
  `frame_t` and `grid::at_time` use) instead of warped wall stamps. Terrain checks carry their frame:
  frameCount % 64 phase, or tt of a record in that frame. Then re-run the grid trial on all 185 against master.

# fix-gatherfarm41 (2026-11-21): terrain checks on their frame; life story order parked

- Measured (gf41/terroff.py, duepair.py in the session scratchpad): every ClockTap `terrain` record
  carries `tt`/`f`. Wall stamp minus its frame on the grid clock is −1..+3 ms over all 940 records,
  so there is no 55 ms offset. The teleport runs at pt 55.2067, the same as vanilla. Vanilla's killing
  check (frame 126768, pin 55.41863) has its wall stamp exactly on the frame start (d = 0.00). Ours'
  step there is 55.418625 (the f32 pins clock), 5 µs before the pin, and the next step's window
  misses it too, so the kill never ran.
- Port: `terrain_frames` (tools/replay terrain_gate::frames, the records' tt) and
  `grid::steps_frame_of`. On the stepping grid a check is due on its frame's step; a split step is
  none. Off the grid, the wall window is unchanged. corpseorder grid 34→22 differ, state 159→68
  (free 22/69). All per-user checks pair 1:1 with vanilla's frames. The leftovers are a duplicate call
  (two entities of user …000 in one step) and two frames where ours has no entity (dead).
- All-185 grid trial (out/gf41/grid-t1-{base,new}.txt, base 78114bfc, same code): 1 better
  (corpseorder FAIL→PASS), 1 worse: msgs-holster-s36 state 241→243 (ceiling 243). That player's
  terrain kill now lands on vanilla's frame. Its previous life is one frame short because of
  the life story lag below. Opt-in: deaths4-corpseorder-s8 (`frame_grid = true`). Master had
  ratcheted msgs-holster to 241 meanwhile, so it is accepted at 243 (08e2033c, trailer with the
  measured frame).
- Pushed: fix-gatherfarm41 (terrain only, merged with origin/master at 1324b5c9). The life story
  WIP is not merged into it. To resume: `git merge wip-gatherfarm41-lifestory`, then find group
  B's dropped frame.
- New watch fields: `lifeStory.secondsAlive|secondsSleeping|secondsWilderness` (watch/player.rs).
- Life story order, parked on branch wip-gatherfarm41-lifestory (3f55d3b5, not for merge):
  - Vanilla: ServerMgr.Update runs Net.sv.Cycle, then ServerUpdateParallel: LifeStoryUpdate(dt_k),
    FinalizeTick, ValidateAgainstTerrain. Ours (free placement) credits dt_k at the start of step k+1,
    so a life that ends later in step k (terrain kill, invoke) misses dt_k. The end save hides this
    through pending_before.
  - WIP: on the stepping grid, life_story::update runs after dispatch, through the current frame, on
    its own cursor (`frames::hand_out`, `Started::LifeStory`). A new life (`LifeStory::start`)
    seeds `first_frame` from the frame now falls in: a join's split step inside a hitch frame
    (corpse-gather 23929, born at vt 11.394 inside frame 11.3818) gets that frame like vanilla.
    Gotcha: a per-life cursor kept across steps goes stale while the player is unsubscribed
    (tried, 6 worse).
  - Grid trial vs 8072b83d (out/gf41/grid-t2-{base,new}.txt): 55 better, 12 worse; FAIL→PASS
    corpseorder and proj2-anchortie; opt-ins PASS→FAIL ai8-roam2, deaths-helispawn-s21,
    loot-countdown, metab2-posy-s24 (+1 each).
  - Worse, group A (8: those 4 plus events27-halloween, life5-tod, corpse-gather/helikill):
    previousLife.secondsAlive is +1 frame (7–29 ms) and metersWalked now matches bit for bit. Ours
    kills one frame late after a long frame, and base's late credit hid it. Measured on loot-countdown:
    vanilla's Die (wall 623.241) is in frame 408.01993 (17 ms), ours dies at +17.01 ms = the next
    frame's dt (gf41/frameof.py). Same on corpse-gather 22877: vanilla Hurt wall 478.2358 is in frame
    72.692 (25 ms); ours' repel-trigger tick kills in 72.717. Killers: turret bullets, bite, heli/repel
    triggers. Next: why ours' damage lands one frame after a hitch frame (turret ticks are
    already tt-keyed; look at the hit/damage chain).
  - Worse, group B (4: hurt-chainsaw, inv4-droplos, inv5-weaponmod, mount-dpvshallow; players
    36224/37028/22694/32519, short sleeps at the window open): unexplained. hurt-chainsaw 36224
    (watch, out/gf41/hurt-chainsaw-s25-w{before,after}): base credits two frames at vt 1186.3217,
    WIP credits one, so one frame is dropped near a join/wake step. Find that step before landing the WIP.
- Still open: task 2 rotport straddles, 3 proj2-pitchsetter 8 Hz drift, 4 the sleep-frame class
  (corpse-gather 22912 currentLife −3.9 ms is the same in both placements; needs a vanilla watch).


