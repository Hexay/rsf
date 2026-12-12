# exactness handover (2026-12-12)

Line: data/tracked/ items, wire impact first (out/coord/v2-line-brief.md, docs/net/replay/WIRE-JUDGE.md).

## exact-decayload-1 (this push)
- privilege/decay_load.rs `install` (called in determinism/start.rs after `junk::install`, lockstep only):
  DecayEntity.ServerInit's load-time `decayVariance` draws, pinned. Order: the kept map entities first (SaveRestore.Load
  `SpawnAsMapEntity`s them before the records; ours: `SceneFields` without `DiskOnly`, by net id), then the restored
  records in file order (`DiskOnly`, entity index).
- det-q-mount: all 391 of vanilla's load draws now pinned (were 0). The 391 = 30 map sirens/alarms (vanilla's first
  30 records, t 0–0.016 s, before the records'; vanilla det-spawns: 28 sirenlightorange + 2 alarmsound IOEntity at f -1)
  + world.sav's 361 records with a `decayEntity` (out/exactness/savdecay.py). No missing entity: ours spawns the map
  entities (entity/map_entities.rs). Prefix 32/3201 and state≠ unchanged; det-loot-keycard, det-vehicle-horse,
  det-build-ballista PASS, unchanged.
- The boot pins already stop at the start frame's InitState (tools/replay det/boot.rs `pins`): the load pass never
  reads runtime records. The "3 misplaced draws" (334/349/357) were an analysis artefact: 7 runtime records repeat a
  load-phase state, and a state→index map took the later one. Ours' pins are exactly vanilla's load records 0..390.

## exact-horselive-1 (landed separately): clans-roles-s18 unquarantined, differ 50 → 47
Pinned horse skips the forced mount send; Reserved7 clears at the fixed step after the mount frame; send_rounds opens a
new send on a stepped later delivery; horse containers are disk-only. Details: that commit's message.
ForceViewAnglesTo evidence: clans-roles-s18 tap, 7 of 8 distinct non-identity payloads bit-exact with the native rotate
(run 2300300), 1 of 8 with sin/cos (2051753); the 8th differs on both from its input angle.

## Open
- Wire: client_horseupdate's last byte (normalVariation) is 0 on ours, 2 on vanilla (clans #73). Ours takes it from
  scenario horse pins (vehicle/engine/horse.rs `body`); without them it is 0. Port RidableHorse.UpdateGroundNormal's
  sample rays (RidableHorse.cs ~2085–2135: `groundSampleOffsets`, GamePhysics.Trace 1.2 m, mask 1503731969, mean angle
  to the averaged normal) through rsf-physics.
- Other load draw sites, same shape: MetabolismAttribute.Reset 52, PuzzleReset.ResetTimer 50 (vanilla's come at
  -2.6 s, before the map entities), IOEntity.Init 21, BasePlayer.RefreshColliderSize 8, BuoyancyPoint.Start 6,
  NPCPlayer.ServerInit 4, load-time ticks (JunkPileWater 8, ServerFall 4).
- Re-pin fix-repin-20261212b: redo with tools/det-repin.sh on out/coord/repin-next.txt under a new tag, gate queue quiet.
- Ballista ClampPitch 1-ulp lift step (vecport2's AB-Evidence): not traced.

## Scripts (out/exactness/, untracked; usage in each docstring)
- sheep.py, align.py: livestock SubFill draws vs vanilla.
- differ-bisect.sh / differ-bisect2.sh: bisect by differ count over archived / replay-at binaries.
- horse73.py, upd.py, pbfields.py, pbdiff.py: per-viewer snapshots around an action, generic protobuf field diff.
- savdecay.py: a .sav's records in file order (uid, prefab, parent, has decayEntity).
