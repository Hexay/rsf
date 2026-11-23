# Core handover: Snapshot order to later connections (round 6, fix-snap-order)

Index and conventions: research/core-handover.md.

Fixed in four pushes (step 1 29f0d7b41, step 2 d898cce4b, steps 3+4 see "Final model" below).
Ours' cache and SendEntityUpdates already matched vanilla; the cause was the animal puppet pins.
The first part below is the diagnosis as found.

Vanilla (26139947): `SendNetworkUpdate` invalidates the cache once, then queues every subscriber
(BaseNetworkable.cs:776-799). Every pair is classified before any is sent, with
`NeedsSerialization = !HasNetworkCache || !CanUseNetworkCache` (BasePlayer.cs:5222-5300). Chains
that need serialization go out ordered (`SendSnapshotsMain`), the rest from the cache with
`ordered: false` (BaseNetworkable.cs:743-745). `ToStreamForNetwork` refills the cache
(BaseNetworkable.cs:909-943). `UsePlayerUpdateJobs` 3 takes the non-parallel path
(BasePlayer.cs:4913-5013; `UseParallelSaves` needs at least 4). `entity/entity_updates.rs`,
`net_cache.rs` and `save.rs::send_asked_snapshot` do the same.

Cause (traced: `+rsf.trace` of `BaseNetworkable.InvalidateNetworkCache` with `stack = 6`, master
424f06b40, sja2-firespread-s35):
- The cow (12642) was invalidated at pt 5.2147, 5.2970 and 5.3009, each from
  `SendNetworkUpdate < ConnectedPlayersUpdate`. Those are the times of vanilla's three deliveries
  (c3 join 5.215 ordered, c2 5.297 cached, c1 5.301 cached).
- `tools/replay/src/animals.rs` turns every vanilla `Entities` of an animal, to any connection in
  the merged capture, into a track step with `group`. In `animal/puppet.rs::pose` each such step
  sets `NetworkDirty`, a full SendNetworkUpdate: it invalidates and queues all viewers. So one
  vanilla update fanned out to N viewers runs N SendNetworkUpdates in ours, and each later viewer
  gets an ordered copy.
- A step also runs after the flush it was delivered in: the pins' grid flush is at
  phase − SEND_LAG, and vanilla's send stamp is about 2 ms later. So ours delivers each step's
  update at the next flushes, one delivery late. In steady state (an animal re-sent every frame)
  that shift happens to cancel out.

Tried (patch `out/snap-order/drop-cached-steps.patch`, gitignored; base = master binary
out/bin/424f06b40…):
- Drop a cached (`num` uint.MaxValue) snapshot of an observed animal as a step. The cow now matches
  vanilla, except for one extra ordered c3 copy at 5.294 from the join step. The 2.797/2.801 and
  5.418/5.422 extras are gone.
- Measure: L1 distance between ours' and vanilla's per-(conn, entity) ordered/unordered counts over
  the window. Script `tools/snapcount.py --cmp <entry dir> <base run> <head run>`
  (`--ent ID`, `--t a b`). Results, base → head:

  | Variant | sja2-firespread-s35 | hurt-fire-s33 | deaths3-prevlives-s3 |
  |---|---|---|---|
  | drop | 1579 → 1816 | 1274 → 1478 | 365 → 305 |
  | 3 ms lead on snapshot steps | 1899 → 2123 | 1365 → 1605 | 731 → 575 |
  | lead + drop | 1918 → 1824 | 1408 → 1679 | 735 → 478 |

  Mixed on every variant. The dropped cached steps were compensating for the one-delivery shift
  (26292: ours' c3 at 19.042 turns unordered where vanilla's is ordered). Not pushed.
- Many moved entities (hurt-fire 12664, 28765) are sent on ours' own timeline (fire damage), not
  the pins'. Count distance on them is noise. Judge a fix on pin-driven animals only.

# Final model (accepted by the coordinator)

- Step 1: `capdiff::session::Pkt.conn` + `session::users` (conn → userid). Step 2: every snapshot
  step carries `viewer`, `cached` (`num == UNORDERED`) and `join` (`multi_pins::mark_join_snapshots`:
  inside that viewer's [Ready, FinishLoading]).
- Steps 3+4 (`animal/puppet.rs::step`): a pinned delivery is vanilla's `SendAsSnapshot` to its one
  viewer at its stamp. That covers queued updates, `SendNetworkUpdateImmediate`
  (BaseNetworkable.cs:802-826; LivestockAnimal.cs:1452, 4897) and subscription sends. Ordered:
  invalidate, then send. Cached: send unordered only if ours' cache is valid for that viewer
  (`NeedsSerialization`, BasePlayer.cs:5294-5301), else ordered, so the divergence shows.
  Pose only (no send) when: a join snapshot (ours' join fills SnapshotQueue); the pose's group
  switch put it in the viewer's SnapshotQueue (SwitchGroup → OnNetworkSubscribersEnter); or the
  viewer is not connected in ours (QueueUpdate: `if (!IsConnected) return;`, BasePlayer.cs:4869).
  NPC roots use the same path (`Event::Snap` dirties only when no delivery step shares its stamp).
- Gotcha: every NPC root's track repeated its animal pin's steps (all 27 entries, 100%). Stepped
  twice, each delivery went out twice. `puppet::init` drops the repeats.
- Server log at shutdown: `puppet deliveries: ordered … cached … (cached-but-serialized …)
  join-pose … queued-pose … unconnected … unknown-viewer … same-frame-as-flush …`. The last counts
  direct sends in a frame where ours also flushed that viewer (sja2: 1131 of 6451; they go out
  before the flush).

Rejected:
- Snapping steps to the pinned grid, with or without a tolerance: vanilla's residuals span ±62 ms.
- Skipping a delivery to a viewer ours has not yet subscribed to the group: it removed real
  deliveries where ours' subscriptions diverge (turret-hostile-s7 165 → 322). Reverted. The cost is
  ai8-herd 31029: ours subscribes 8 ms after vanilla, so it gets one direct copy plus ours'
  subscription copy.

Result (27 multi-connection and puppet entries; base = master 468753072, head = the push; wire
A/B via commit-built binaries; zero ceiling FAILs). The metric is the L1 distance to vanilla's
per-(conn, entity) ordered/unordered counts, with ours aligned per connection on its first snapshot.
The old window-mark alignment slid ai8-herd's tail 13.2 s past vanilla's end. Every entry dropped:
sja2-firespread-s35 1709 → 118, vehicles-ramupdate 5500 → 295, combat-kill-s3 4666 → 850,
herd2-puppetpose 3483 → 2826 (see below), livestock-herd 78 → 17,
ai8-herd 9 → 3. Ratcheted `max_differ`: combat6-fire-s28 80, physics-corpse-settle 60,
corpse2-ownerpair-s28 58, inv3-corpseuids-s8 32, vehicles-ramupdate 97.

herd2-puppetpose's 2857 unconnected deliveries are a server bug, not a replay-coverage gap. The
replay drives all three vanilla connections. Ours' antihack kicks rsfbot1 (userid
76561190000000001, ours ConnId 2) at 10.33 s with InsideTerrain violation 200. It was at y 3.42
with terrain at 4.40 (698.18, -677.63), right after the `rpc_leavetable` action (#31), where ours
already diverges: vanilla destroys vineswingmountable, ours destroys the player. Vanilla never kicks
it, so every later delivery to that viewer has no connection in ours. That connection carries 2765
of the remaining 2826 distance; the other two carry 25 and 36. Next: why ours' leave-table dismount
puts the player inside the terrain.

Round 7 (queued): the tap records the frame (`f`) only on client packets (0 of 65k–138k server
sends). With a server-send frame field plus recaptures, pin each delivery to its exact frame and
retire the stamp-time direct send.

Gotcha: `out/regress` prunes other runs to the newest 3. Copy run dirs before comparing.

Files read: BasePlayer.cs:4885-5101 (gather/batch paths), 5198-5350 (SendEntitySnapshots);
BaseNetworkable.cs:711-830, 900-966; LivestockAnimal.cs:4655-4762 (SetNetworkedFlag →
StartSetFlags(SendNetworkUpdate)); rsf-server entity/admission.rs:1-205, entity_updates.rs,
net_cache.rs, save.rs:183-232, animal/puppet.rs:100-289; tools/replay animals.rs, npcs.rs:90-200.
