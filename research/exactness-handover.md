# exactness handover (2026-12-12)

Line: data/tracked/ items, wire impact first (out/coord/v2-line-brief.md, docs/net/replay/WIRE-JUDGE.md).

## exact-horselive-1 (this push): clans-roles-s18 unquarantined, differ 50 → 47 (ceiling 48)
Bisect (out/exactness/differ-bisect*.sh, by differ count): fix-horse-known (merge 6a518e22a) inserts the Engine model on a
live-save horse; its `RidableHorse.PlayerMounted` forced UpdateClients then rode on top of the replay's pinned runs
(track::UpdatePins already holds that send): 3× extra client_horseupdate on rpc_wantsmount. Fixes, each checked on #73's
horse 11761 against the tap (out/exactness/horse73.py: per-viewer horse snapshots, flags, length):
- vehicle/engine/mod.rs `on_player_mounted`: a pinned horse (UpdatePins) skips the forced send.
- vehicle/track_pins.rs `fixed_mounted`: Reserved7's `!AnyMounted` reads the mounts as of the frame before the fixed
  step (vanilla's FixedUpdate precedes the frame's messages, ours follows them). Vanilla's observer drained in the mount
  frame still saw Reserved7 set; ours had it clear.
- tools/replay send_rounds.rs `stepped`: a stepped later delivery of an unstepped send opens its own send, so the next
  viewer's delivery of it is a copy (#73: the rider drained mount + clear in one update, the observer the clear alone;
  ours resent it to the rider at +0.197).
- entity/saved.rs `network_form`: a horse's equipment/storage containers are disk-only (RidableHorse.SaveContainer);
  ours networked them (snapshot 138 bytes vs vanilla's 104).
Result: #73 horse snapshots match vanilla in count, viewer, flags and length. 15 vehicle/mount entries PASS (clans,
helispawn-s27, phase-terrainslice-s1, horseupdate, combat5-rad-s9, mount-dpvshallow, ramupdate, ramleave, deepsea,
carshove, deaths-helispawn-s21, itemact-throw-s31, mount-staletick, turret-hostile-s7, samdip2), several better.

## ForceViewAnglesTo evidence (exact-items-1's join test change)
clans-roles-s18 tap, RPC 2929370717 payloads, distinct non-identity forwards: ours with vecport2's native quaternion
rotate (run last-rf-slot-exactness-2300300) matches vanilla bit for bit on 7 of 8; sin/cos (2051753) on 1 of 8. The 8th
differs on both from its input angle, not the math.

## Open
- Wire: client_horseupdate's last byte (normalVariation) is 0 on ours, 2 on vanilla at clans #73: RidableHorse's
  ground-normal sampling (RidableHorse.cs ~2124) is not ported for the pinned horse. The judge's differ doesn't count it.
- Load-time draws (research/loadstream-handover.md): DecayEntity.ServerInit's decayVariance per restored decay entity in
  load order, lockstep, pinned (junk.rs `install`'s shape). WIP parked in out/exactness/decay-wip/ (decay_load.rs + start.rs
  hook patch), unbuilt: prove on det-q-mount (391 draws). Then MetabolismAttribute.Reset, PuzzleReset.ResetTimer,
  IOEntity.Init, BuoyancyPoint.Start, BasePlayer.RefreshColliderSize.
- Re-pin fix-repin-20261212b: redo with tools/det-repin.sh on out/coord/repin-next.txt under a new tag, gate queue quiet.
- Ballista ClampPitch 1-ulp lift step (vecport2's AB-Evidence): not traced.

## Scripts (out/exactness/, untracked; usage in each docstring)
- sheep.py, align.py: livestock SubFill draws vs vanilla (exact-items-1).
- differ-bisect.sh / differ-bisect2.sh: bisect by differ count over archived / replay-at binaries.
- horse73.py, upd.py, pbfields.py, pbdiff.py: per-viewer snapshots around an action, generic protobuf field diff.
