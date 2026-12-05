# SnapshotQueue / in-frame send order (round 9, fix-snapqueue)

## Queue: already exact (no change)
- `entity/net_queue.rs::NetworkQueue` (945f74288, round 8) re-checked against the build's own
  System.Core `HashSet<T>` (decompiled: out/snapqueue/hashset/System.Core.cs). Enumerator walks slots
  `0.._lastIndex` skipping `hashCode < 0` (:67-86); Remove links the slot onto `_freeList` (LIFO) and
  resets `_lastIndex`/`_freeList` when `_count` hits 0 (:282-320); AddIfNotPresent takes `_freeList`
  first, else appends (:833-879); SetCapacity keeps slot indices (:815-831); Clear zeroes all (:241-252).
  GatherFromQueue (BasePlayer.cs:5018-5060), NetworkQueueList (BasePlayer.cs:71-131) match the port.
- So docs/server/EXACT-PASS.md's "model the HashSet slot array" item was stale. The 9 gather-* count pairs
  are held children of pinned NPCs (research/net-handover.md § Held children), not queue order.

## Fixed: send order = BuildSnapshotDependencyChains' chain order (49e0719ea)
- Vanilla (BasePlayer.cs:5121-5196): per (player, queue) batch, an entity with `ChildCount != 0`, or one
  whose parent was gathered earlier in the batch, goes into a `Dictionary<rootId, List>` (insertion
  order); a childless unchained one is a single chain, appended after every dict chain. Sends follow that
  chain list (FilterPairsForThreads → SendSnapshotsMain, :5222-5347). Ours sent in gather order.
- `entity_updates.rs::classify` now builds the same chains; `parents` (Held owners + new
  `children::parents`) stands for ChildCount, computed once per flush only when a batch has ≥2 targets.
- Evidence the tap shows it: `chainorder.py` counts (conn, frame) runs of ordered sends where a
  single precedes a dict entry. Vanilla gather-herd3-r3 8/566, ours base 20 → head 8;
  herdjoin3-r4 vanilla 26, 43 → 22; herd-r1 2, 8 → 1; herdjoin-r2 7, 12 → 4.
- Proof: wide byte A/B, A = out/bin/6d6da1d97 (merge base), B = 49e0719ea, 232 entries (ab-needed ALL):
  only ours.jsonl moves in all 232; verdicts and differ counts identical (232 PASS); state, probes,
  randlog, pins equal. In-frame order metric (`orderdist.py`: per vanilla (conn, sf), pairs of
  (entity, k-th ordered send) ours sent in the other order): 40 entries with sf taps, 40 better,
  0 worse, 1,024,941 → 323,817 discordant. Run dirs: out/snapqueue/abwide (deleted after the push).
- Unordered (cached) chains: vanilla sends them from worker threads; taps show mostly "U then O" per
  (conn, frame) and ours already does too (ou.py), so no change there.
- Scripts (scratchpad, not tracked): chainorder.py, orderdist.py, ou.py — in this section's terms.

## Round 9b (fix-snapqueue2)
- Platform parenting (72e208613): entity_updates `parent` = held owner, else
  `hierarchy_port::get_parent_entity` (adds a TriggerParent'd player's platform), and `parents` counts
  platforms as having children. Wide A/B vs d12da3449 (232): 3 moved, ours.jsonl only, verdicts equal;
  count L1 combat6-fire-s28 13 → 7, items2-uids-s8 4 → 0, inv4-partialname-s28 4 → 4 (2 pairs each way).
- tools/orderdist.py: the in-frame order metric, tracked (`--ab <ab-bytes --keep-runs dir>` for totals;
  docs/net/CAPDIFF.md). snapcount.py is now importable (main guard).
- Child pin v2 re-measured on top of chain order (417fdf39a, reverted 47f7a537f): still worse.
  Wide A/B vs 72e208613: 25 moved (21 with randlog/det-spawns), verdicts equal; count L1 98 → 122
  (6 better, 8 worse: herdjoin3-r4 9 → 18, gather8-animals-r1 20 → 26, gather8-auto-s1 4 → 12,
  gather-herd3-r3 10 → 10); order 230137 → 230048 (13 better, 3 worse). Chain order was not the cause.
  The remaining gap is the invalidation timing net-handover.md § Held children names (gather8-auto-s1
  29180's 3-frame ordered sends): dump vanilla's InvalidateNetworkCache on the held entity first.

## Round 9c (fix-heldchild, fix-chain4)
- No invalidator: gather8-auto-s1's own probes (probe.jsonl, `replay probes --ent 29180`) show NPC
  29007 → gun 29012 → flashlight 29180 Save()d at sf 72450 only; at 72453/72475 only the NPC Save()s
  and the children go ordered from cache in its chain (FilterPairsForThreads). The NPC serializes per
  conn because the bots are moderators: BasePlayer.CanUseNetworkCache (BasePlayer.cs:10035-10053) is
  false for authLevel != 0.
- fix-heldchild: ours applied that override only to `Player` entities, not NPC players (prefab chain
  `BasePlayer`). Wide A/B vs e3f6a1f37: 181 moved (ours.jsonl only), L1 30878 → 4128 (171 better,
  1 worse: herd2-puppetpose 13 → 19, its NPCs' held children now ride the NPC chain in ours' flush,
  vanilla's went unordered in another batch), orderdist flat.
- fix-chain4 (landed 0a1949489 with Regress-Accept for siege-s7/s4):
  - chain4: a pinned NPC step with descendants in that viewer's update queue sends them as its chain,
    root first, ordered if any serializes (`puppet::deliver_chain`, `entity_updates::take_queued_descendants`).
    SnapshotQueue excluded: subscription batches send children without their root (gather8-reach-w1 sf 74323).
  - child pin v2 re-applied, plus the Show on its first send's frame (`first_tt` → `pin_to_frames`):
    at the stamp it landed after that frame's flush (gather8-gaps-calf-s1 29156).
  - Full proof A/B vs 13a3322df (233): 30 moved (ours.jsonl; pins.json 26 = new `first_tt`; randlog 1),
    verdicts equal, det-twice 0/10. L1 124 → 50 (14 better, 2 worse), orderdist 269082 → 189302
    (26 better, 0 worse). Held-child targets: herd3-r3 16 → 0, auto-s1 8 → 0, herdjoin3-r4 12 → 2.
  - Worse: gather8-siege-s7 4 → 6, siege-s4 6 → 7. siege-s7: held gun 28970 (NPC 28965, pin `first`
    2.83, first_tt 654.09) misses vanilla's first send to conn …220 (vanilla 11.023 ordered; ours
    13.593 unordered): the Show lands after the parent's show, so the child goes later from cache.

## Round 9d (fix-chain5: c5c + v2 ahead pin)
- siege-s7 cause: 28970 was never limited. Vanilla first sends it in its parent's frame (sf 214910);
  the tap lists the child line first, and npcs.rs recorded first sends after the "parent seen"
  filter, so the child's first send was dropped. c5c (d6a2fbca4): record before the filter, keep the
  one global limitNetworking test (the flag is one for every conn). Rejected: a per-conn "later" test
  (c5; limited hunt-s3-tt 29155, which later conns get 25-31 frames after their join's parent).
- c5c alone, full proof vs ced4a94cb (incl. chain4): siege-s7 6 → 4, s4 7 → 6, but L1 47 → 60 (9 worse).
  The 9 are children chain4's wrong `first` happened to send from cache: vanilla sends them U in the
  parent's join frame (parent O), i.e. gathered BEFORE the parent, a cached single
  (BuildSnapshotDependencyChains, BasePlayer.cs:5121). Ours gathers NPC, gun, mod contiguous.
- Mechanism: join order = SnapshotQueue.Add over group.networkables (BasePlayer.cs:4850), a
  ListHashSet; a child gets ahead of its parent only via Remove moving the last member into a
  leaver's slot. Replays don't carry the group's leave history, and it changes between joins
  (mutate-live: gun 28970 behind at 24 joins, ahead at the last 3; lasersight 29182 mostly ahead,
  behind at 5 in the middle). Ours' join batch sizes match vanilla frame for frame.
- Pins tried (derived only from vanilla's join frames, `NpcPin::ahead`, `npc::AheadOfParent`,
  `Groups::move_next_to`), targeted 22 vs 7d3c1fa1a:
  - v1 ahead for the whole run (14eb30c43): L1 109 → 128, mutate-live/s10 2 → 48 (gun ahead at joins
    where vanilla had it behind).
  - v2 per-join time series (56e3f0f07): L1 173 → 38 (11 better, 1 worse: auto-s12 29182 conn#4 0 → 2,
    one of its 2 sends ordered), orderdist 159202 → 159116 (worse: hunt-s2-tt +10, siege-s7 +36).
  - v2 shipped (net gain; auto-s12 and the two orderdist moves known). Next: why auto-s12's 29182
    still goes ordered once with its slot ahead; siege-s7's +36 pairs.

## Round 9e (fix-chain6: warm caches)
- First viewer's join frame all ordered (auto-s6 ours 0/1014 unordered, vanilla 344/909): vanilla's
  server had run long before the capture (sf 190485 at the first join), and only sends fill
  `_NetworkCache` (ToStreamForNetwork callers: SendAsSnapshot x3, SendEntitySnapshot). Ours boots empty.
- Pin `warm_caches` (tools/replay `warm_caches.rs`, `entity::warm_cache`): uids whose first Entities send
  in the capture was unordered; `cached_for` counts them until their first send. No saved filter: the
  warm ones are mostly unsaved NPCs/held items/animals (auto-s6 459 warm, 0 saved). An in-window spawn
  can't qualify (its first send serializes, ordered), so `puppet::spawn_sent` is unaffected.
- Full A/B vs 2d0b0c8dc: L1 371557 → 5451 (185 better, 0 worse), orderdist 352594 → 338267, verdicts
  equal. Ours spawns nearly all warm uids (≤8 per entry unsent; fix-livestock's pre-window pins).
- Bytes: unchanged (ordering only). Every warm first send differs from vanilla's cached copy in
  BaseEntity.time; createdThisFrame (100) too where the cache dates from the spawn frame (herdjoin3-r4
  238/278).

## Round 9f (fix-chain7: warm cache bytes)
- `warm_caches` now maps uid → vanilla's first unordered `Entities.entity` (re-encoded from the tap's
  decode; the round trip is byte-exact). `warm_cache::install` (first in the frame) fills an ordinary
  NetCache with it: reused until ours' invalidations drop it, as vanilla's (InvalidateNetworkCache,
  BaseNetworkable.cs:946, clears both caches and logs, like `net_cache::invalidated`). Rejected: first
  send only, since the extra serialization runs OnEntitySaved where vanilla sends the cache.
- Gotcha: under `Full`'s `#[serde(flatten)]` JSON map keys stay strings (no `HashMap<u64, _>`).
- Targeted 10 vs chain6: warm first sends byte-equal 0 → 14724 of 14971 (29 unsent). Full A/B vs
  4fad15a9c (249): verdicts, L1 and orderdist equal. Left (fix-chain8): ~17 per entry are map markers
  ours makes aside (`NetIds::aside`, ids 2^40+n) so the vanilla-keyed pin misses them; one per entry
  spawned after the frame's install (gather8-auto-s6 26391).

## Round 9g (fix-chain8: aside entities' warm caches)
- `warm_cache::match_aside` (first frame): a pin no entity of ours holds moves to the aside entity
  (id > `NetIds::ASIDE`) of the same prefab within 0.01 of the bytes' position, uid rewritten.
  One-to-one only: 0 or several candidates, or two pins on one entity, install nothing (warned,
  counted in server.log "warm caches aside"). `install_one` also runs at a pending entity's send.
- Targeted 10 vs chain7: 15-16 matched per entry, 0 ambiguous; L1 302 → 0; first sends equal 14724 +
  152 equal but ours' id, of 14971. Full A/B vs dd26b09f1 (251): verdicts equal, L1 5366 → 270
  (170 better, 0 worse), orderdist 309280 → 309234.
- 26391 was not a late spawn: like the other ~67 left, ours' pose differed from vanilla's cached one
  by the first send (BaseEntity.pos), so ours' own invalidation dropped the cache (as intended).
- The 29 unsent are entities ours lacks (junkyard trucks, pool seats, survey crater, collectables,
  ptboat turret, an NPC's flashlight): fix-prewin-ents.

## Round 9h (fix-prewin-ents: pre-window entities)
- `populate/pin_live.rs` ROOTS adds SurveyCrater, PooltableMountable, CollectibleEntity: placed from
  vanilla's first snapshot. Every unsaved snapshot pin (937c83ea7) made 20 of 21 entries worse, 8 FAIL.
- Targeted 21: unsent first sends 29 → 5. Split build vs b3946d452 (112 entries): L1 426 → 15.
- Junkyard trucks (shreddable_pickuptruck) left out: they broke vehicles2-ramleave (no
  client_batteringramupdate) and parent-balloon. The suspect is the Restored stand-in's collider/pose.
- Accepted: drops-backpack-s21 and inv2-sash-s28 differ +1 each (corpse gap below); hang-spread-s29
  and netvis-reconnect have the same differ but a cause relabel (too_far gap below).

## Round 9i (fix-trucks: junkyard trucks, dropped pins)
- ramleave's lost ram updates were never the truck stand-in: vanilla has 8 trucks, 4 pre-window and
  4 timed (`at` 6.02 s, ShredableSpawner's SpawnRepeating). Ours dropped timed pins with no
  population silently; 4 of 8 changed the junkyard groups' counts that the budgeted
  UpdateSubscriptions remove pass spends.
- `spawn_group::pinned::POSED`: boot ones from their snapshot (pin_live), timed ones fresh at their
  pose (`spawn_at`), both joining the group (`members::adopt`, nearest free point). Ours runs no
  SpawnGroup tick under pins (`determinism::start::install_free`), so nothing extra spawns.
- Full A/B vs a5f9b7dce: L1 861 → 23. ramleave and parent-balloon accepted: entity sets now equal
  vanilla's; conn 2's remove passes part from step 33 on both sides (A passed by offsetting errors).
- `pins: dropped <uid> <prefab> at <at>: <reason>` per pin not placed; census script
  (`dropcensus.py`: missing = vanilla sent the uid, ours sent neither it nor idmap's): 824 of 10968
  missing in 140 entries, magnetcrane.entity in 62.

## Round 9j (fix-playersave: player snapshot fields)
- `entity::save_player::save_persisted`: owner `persistantData` (empty PersistantPlayer: no
  blueprints DB row) and `reputation` from the live `Reputation` (sleeper load fills it).
- Pins `player_view_angles` (pre-window rot) and `player_missions` (PlayerStateManager's cache from
  an earlier session; uncaptured). The view angle is wire-only (`PreWindowView`, dropped on the
  first turning tick): setting `view_angles` moved ours' tick path, 4 of 6 FAIL (4e6b1bd80).
- Left: new in-window players' reputation (`RelationshipManager.UpdateReputations` → -1; main
  routed it) and rot at mount/dismount (queue 4b).

## Round 9k (fix-magnetcrane)
- junkyard's CraneSpawner crane is `POSED` (pin_live, from its snapshot). Alone it FAILs sendcount:
  `MagnetCrane.ServerInit`'s `InvokeRepeating(UpdateParams, 0, 0.1)` sends an idle crane every
  net tick; `vehicle::crane_params` ports it, `crane.time` stamped per send. rsf-vehicle's crane
  port is unwired (main routed it to fix-queue).

## Round 9l (fix-ramleave: probed despawns)
- vehicles2-ramleave's lag of one subscription step (from step 24 with the crane) was a saved
  dropped phone (34236 + child 34213, group 9094613) vanilla's `DroppedItem.IdleDestroy` removed at
  +8 s with no client subscribed: no `EntityDestroy`, so no `saved_despawns` pin, and ours kept 2
  members the add budget spends. `saved::probed_despawns` adds the probes' timer runs the wire lacks.
- How it was found: a debug line in `network::update_subscriptions_of` logging each budgeted add's
  members (branch dbg-ramleave, not for merge), against vanilla's per-group sends
  (scratch `subsdiff.py`). Steps from `replay groups --steps` are send clusters, so an ours
  snapshot burst >50 ms after its enter prints as a parted step; read the enter/leave lists.

## Round 9m (fix-chicksubs: chicken group-switch subscriptions)
- parent-balloon 29136: sleeper 23977 was saved in a stale group (cell z 264, pos in 265); vanilla's
  pending `UpdateNetworkGroup` ran offline at +2.95 s (multicast GroupChange, join at +6.85). Ours
  kept the saved group, so conn 3 subscribed round the stale cell and left the chicken's old group
  late. `group_invokes::loading_switch` pins that run; `group_pins::seed` seeds an offline sleeper.
- Needs FrameGrid capture (no timing rule; main's call, branch fix-groupsched 670051ee8 unpushed):
  - alloweditems-crateuid-s7 27953: not an early disconnect (clock offset 1.67 s; both kick at
    RPC_WantsMount). User 1's 11.18 turn invoke ran +5.013 s in vanilla, after the 16.195 turn's
    tick; ours ran at +5.000 first, so its chain blocked the 19.307 turn and missed the 24.317
    switch (to the teleport's cell) and its resubscribe.
  - combat4-climate-s38 28158: subscriptions equal; vanilla's chicken switch ran 12 ms before conn
    8's GroupLeave, ours 1 ms after (animal invoke vs frame order).

## Round 9n (fix-corpsemark: corpses, markers, combat-kill-s3)
- `tools/dropcensus.py`: a dropped pin is missing only without a counterpart (uid, idmap, same prefab
  within 1 m). Marker gaps were aside-id artifacts; player_corpse misses 23 → 13 on proof-cs.
- Uid-shift corpses are downstream of combat-kill-s3's extra death (below).
- Not done (main's call): the 2 unmatched cratemarker pins per entry (vanilla 23056/23646 cached at
  (0,0,0)) vs ours' 2 aside cratemarkers; `warm_cache::match_aside` would need a pose-free match.
- server_clearmapmarkers: vanilla destroys a player marker (destroy(other)) that ours doesn't, in
  metab-lifestory-s3 (4.971 s) and vehicles-ramupdate (4.782 s, first divergence).
- Kick reasons: vanilla's OnNetworkMessage flood gate and ClientReady's state-before-read; fixed on
  fix-readyflood (conn/flood.rs).

### Needs FrameGrid capture
s7/s38 have no `frames` records but an unbroken `needs` chain, so fix-clocks' derived grid covers
them (out/clocks/needschain.py); combat-kill-s3 has neither and needs a recapture.

| Entry | Capture source | ClockTap | Divergence |
|---|---|---|---|
| alloweditems-crateuid-s7 | out/botfarm/hunt-9/s7 | yes (72021 clock recs, needs chain) | turn invoke chain ~13 ms off (round 9m) |
| combat4-climate-s38 | out/botfarm/hunt-6/s38 | yes (65961 clock recs, needs chain) | chicken switch vs conn 8's leave (round 9m) |
| combat-kill-s3 | out/botfarm/hunt-1/s3 | no | 3 ticks in 0.7 ms finalized in 3 frames: EV dt 0.0007 s, vy -30 → fall death at disconnect (44.46), +4 uid shift |

## Open (from research/net-handover.md)
- Held children of a pinned NPC: above (round 9d).
- Dropped pins (round 9i): timed snakes/barricades/sharks (ROOTS is boot-only), corpses, map
  markers unpaired in 18 entries.
- Dismount view_angles gap (queue 4b): ours zeroes view_angles at dismount; vanilla's
  DismountObject / SetMounted path.
- siege-s7: 3 collectables fail `place()` silently ("pins: 2488/2503 placed"); then the 2 unsent
  children (auto-s12 flashlight 31476, world-paint ptboat 50cal 38101).
- Vanilla destroys 2 chicken corpses that ours doesn't (drops-backpack-s21, inv2-sash-s28); main routes it.
- AntiHack too_far rejects, on both sides, now name the divergence left at hang-spread-s29 action #24
  (extra client_setjustattacked) and netvis-reconnect action #20 (extra generic1/strike_wood-soft
  effects); main routes it.
- ai8-herd 31029 / frames-herd-r9 queued-pose sends: the phase-path update frame; needs a gather-tap
  recapture (net-handover.md § Update-frame gap).

Files read: BasePlayer.cs:71-131, 4845-5100, 5121-5350; BaseNetworkable.cs:312, 430-475, 640-830, 900-966,
1395-1405; System.Core HashSet`1 (above).
