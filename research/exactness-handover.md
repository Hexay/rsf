# exactness handover (2026-12-12)

Line: data/tracked/ items, wire impact first (out/coord/v2-line-brief.md, docs/net/replay/WIRE-JUDGE.md).

## exact-items-1 (this push)
- fix-vecport2 (ballista StoredRotation spawn, its AB-Moves trailer) and fix-vecport3 (TrainCar/MagnetCrane save time =
  BaseVehicle.GetNetworkTime = fixedTime; PlayerInventory.Strip ends with ItemManager.DoRemoves) merged in.
  Conflict: item_physics/net_position.rs keeps master's `handler_tick`, which now calls vecport2's `tick_now`.
- spawn_group/npc.rs `init_shared`: BlackboardComponent.InitShared's `Random.value` before ServerInit
  (BaseNetworkable.Spawn: PreInitShared, InitShared, ServerInit). Callers: spawn_group/create.rs `create_in_as`,
  entity/spawn.rs `finish_entity`. Closes livestock-spawninit (state≠ 79 → 71; base before crocwater was 73).
  Cause: the draw came after LivestockAnimal.ServerInit's pinned draws, and the cursor resync put it on vanilla's next
  sample's first draw (sheep #1 drew 16 of 17, #9 sampled another node). Check: scratch align.py (below), all 24 sheep
  now end at vanilla's ServerInit s0. det-ai-livestock/-animals/-hunt, det-critters: PASS, prefix unchanged.
- tools/det-repin-test.sh: the 3 fillcheck cases reused tags t11/t12 (det-repin refuses an existing tag), and a fill
  stop keeps its stage (build.txt), like t6's regress stop.

## Open
- clans-roles-s18 (quarantine, wire: differ 50 > 48; base fails too, ceiling from c705216d2 2026-11-23): bisect next,
  `tools/regress-bisect.sh clans-roles-s18 c705216d2 origin/master` (archived binaries).
- Load-time draws (research/loadstream-handover.md): DecayEntity.ServerInit's decayVariance is skipped for a restored
  entity (privilege/decay.rs `draw_variance`, `Disk` gate). Vanilla draws it per DecayEntity in load order. Port it as
  junk.rs `install` does (lockstep only, `crate::rand::range`, pinned), then prove on one det entry. Same shape:
  MetabolismAttribute.Reset (metabolism/attribute.rs: midpoint), PuzzleReset.ResetTimer, IOEntity.Init,
  BuoyancyPoint.Start (buoyancy_defs.rs `isolated_range`), BasePlayer.RefreshColliderSize (entity/colliders.rs: unpinned).
- Re-pin fix-repin-20261212b: never landed (wave 20261212-075928: livestock state≠, now accepted at 79; and its
  replay-physx was a stale commit). 5 of its 7 listed branches are still unlanded. Redo with tools/det-repin.sh on
  out/coord/repin-next.txt under a new tag.
- Ballista ClampPitch 1-ulp lift step (vecport2's AB-Evidence): not traced.

## Scripts (out/exactness/, untracked; usage in each docstring)
- sheep.py: per-sheep SubFill draw counts between LivestockAnimal.ServerInit records, vanilla vs ours, with ours' sites.
- align.py: per sheep, whether ours' SubFill stream ends at vanilla's ServerInit s0.
