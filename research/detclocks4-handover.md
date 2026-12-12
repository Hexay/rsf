# fix-detclocks4 handover (2026-12-10)

Task (main): det-q-io-small's 535 state≠ grouped by cause; the largest unowned clock cluster first
(16 static-NPC BasePlayer rows; ×3 on det-ai-short / det-gather-nodes). Next: the 178 static
rotation rows (below, Open).

## Static NPC BasePlayer rows

- `currentLife` (timeBorn, wipeId) absent: BasePlayer.Load (fromDisk) runs `LifeStoryStart()` for a
  living player loaded without `currentLife`. Ours: `npc::spawn::start_life_story` writes it into
  the NPC's DiskOnly record, born `epoch_at(determinism::start::load_time)` (0 on a det run:
  DetClock holds `Time.time` there), the save's wipe id. fix-detclocks6: called from
  `entity::saved::load`'s record loop unless its `live_save` (fix-car-sim23's argument): a window's
  save is a running vanilla's, never loaded fromDisk (events28-keycard: 4 shopkeeper/mission NPCs
  × timeBorn+wipeId, wave 20261210-185136); vectors don't reach that load. The portal's
  PostServerLoad uses `SpawnPins.live_save` too. `persist::live_load` (also counted
  `live_snapshot`) is gone: `live_snapshot` holds on any frame-clocked non-lockstep replay
  (tools/replay multi.rs `frame_origin`), windowed or not, while `live_save` is exactly a
  from-mark window (multi.rs `sel.from.is_some()`).
- `loadingTimeout` / `mortarCooldown` one frame (1/32) short: not the load. DetMode's boundary end
  save runs before frame N+1's update; vanilla's `cachedTime` is N+1's. Ours' runner
  (tools/replay/src/det/run.rs `drive`) saved after N+1 steps with `SimTime.frame` still N's:
  `SimTime.now` already is N+1's `Time.time` (a step ahead), so `clocks::advance` fields (vending,
  livestock) matched while frame-derived ones (`SaveInfo::game_time`, epoch, frameCount) were a
  frame early. Fix: advance `SimTime.frame` only before the save. Advancing `now` too (tried)
  pushed livestock timers and vending nextRefresh a frame past vanilla.
- Vanilla's save clocks at that point (ThreadSafeTime): Time, RealTimeSinceStartup, FrameCount,
  Now (DetClock), FixedTime. All follow `SimTime.frame` in ours except fixedTime:
  TODO(exact) in run.rs (`persist::clocks::fixed_time` floors N+1's time; only Bike.Save).

## Proof

Ship A/B (`ab-bytes --base`, merged master a4af340e1; ab-needed said ALL via det/run.rs, so per
main: all 35 det entries + 10 hash tripwire): 35 changed, all det, all PASS "better", state≠
−47..−55 each, prefixes unchanged; the 10 tripwire byte-identical. Every det save moves (the end
save's frame). Run: out/ab-runs/20261210-165153-2017056.

Earlier, one base (A = master 14d1254aa, B = this); ab-bytes, 12 entries: the 10 windows (list in
research/detclocks-handover.md) byte-identical.
- det-ai-short 2138 → 2086 state≠, prefix 0/481; det-gather-nodes 2188 → 2133, prefix 0/1001.
- Every paired A→B row moved onto vanilla: 48 NPC rows per entry, hot-air balloon
  sinceLastBlast 4 → 2 left, rowboat shoreDriftTimerValue (gather-nodes 4 → 0; ai-short 3 left at
  ~2M ulps, another cause). Crate countdowns, RHIBs, the player: unpaired vs vanilla.

## Open

- 178 static rotation rows (det-q-io-small): vanilla's Load stores
  `transform.localRotation = Quaternion.Euler(rot)` (store-normalised), Save writes
  `localEulerAngles`. `unity::euler_angles(unity::transform::store(unity::euler(v)))` reproduces
  vanilla's saved bits on 8/8 sample rows (7/8 without `store`). Plan (main): at load, in one
  `port:` helper, Transform.rotation = that round trip; `RestoredEuler` keeps the raw angles so
  `held_rotation` / `instantiate_rotation` (physics) keep their inputs.
- det-q-io-small's own A/B needs rf-det 721b99f7b (quiet convars) on master.
