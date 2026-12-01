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

## Open (unchanged, from research/net-handover.md)
- Held children of a pinned NPC: needs each child's first vanilla send in the pins (child pin v2,
  530354c5c..4461f4657, reverted). Its worse entries (ours serves later conns from cache, vanilla
  ordered) may partly be chain order: with this push a child chained under a re-serialized parent goes
  ordered with it. Re-measure child pin v2 on top of 49e0719ea before re-deriving it.
- ai8-herd 31029 / frames-herd-r9 queued-pose sends: the phase-path update frame; needs a gather-tap
  recapture (net-handover.md § Update-frame gap).
- GetParentEntity for a TriggerParent'd player (`crate::parent::of`) is not in entity_updates `parent`,
  so a vehicle carrying a player is not counted as having children. TODO if a vehicle entry shows it.

Files read: BasePlayer.cs:71-131, 4845-5100, 5121-5350; BaseNetworkable.cs:312, 430-475, 640-830, 900-966,
1395-1405; System.Core HashSet`1 (above).
