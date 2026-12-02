# fix-clocks handover (2026-12-01)

Task: research/emit/CORE.md tail (loot countdowns, `TreeEntity.DoBirds`), then a sweep of every
ported vanilla read of `Time.realtimeSinceStartup` / `Time.time` / `TimeSince`-family for the
wrong clock domain.

## Domains

- `Time.time` = `determinism::start::time` (lockstep: 0 at the start frame, as the tap's
  `timeScale = 0` load leaves vanilla's; else `SimTime`; inside a fixed step `fixedTime`).
- `realtimeSinceStartup` = `sim::realtime` (= `start::time + RealTimeSkew`).
- `SaveInfo.time` is `SimTime`'s (persist/write.rs, entity/save.rs `send_asked_snapshot`);
  `SaveInfo::game_time` / `::real_time` (entity/save.rs) give vanilla's `cachedTime.Time` /
  `.RealTimeSinceStartup`: identity off lockstep, by frame under it.
- Pins' clocks (`clocks::now`, `populate::pinned::clock`, `SpawnPins` recorded ticks) stay on
  `SimTime`; recorded-countdown paths (`loot/refresh.rs` `start_recorded`, `resume_recorded`)
  keep it.

## Sweep

`tools`: `task rsre -- xref 26139947 callers 'UnityEngine.Time::get_realtimeSinceStartup'` (and
`get_time`, `get_timeAsDouble`, `get_fixedTime`, `TimeSince::*`, `RealTimeSince::*`,
`RealTimeUntil::*`, …) → `out/clocks/xref-*.txt`; crossed with `/// port:` tags →
`out/clocks/sweep.tsv` (method, vanilla domains, our file:line, clocks named in the body). The
scratch scripts (xref.sh, sweep.py, helpers.py) were in the session scratchpad.

## Sites fixed

- Loot: `LootContainer`/`RespawnableLootFridge.StartLootRefreshCountdown` stamp `start::time`;
  `GetLootCountdownTimeRemaining`, fridge `rearm` read it; both `Save`s use `info.game_time`.
- `TreeEntity.DoBirds` → realtime; `gather::standing::start_clock` puts `nextBirdTime` on it.
- Realtime (`sim::realtime`), was `SimTime`: `BaseCombatEntity.MarkHostileFor`/`IsHostile`
  (non-players; players stay on `SimTime` for `TimeEx.currentTimestamp`; watch field drops its
  skew), `IsHostilePaused`, `NoteFiredProjectile`/`CleanupExpiredProjectiles`/projectile
  lifetime (guns/fired.rs, guns/update.rs `lifetime`), `ServerUpdatePlayerMutes`,
  `get_currentCraftLevel`, `BaseMission` valid-state queue (notify/missions.rs, pins offsets
  follow), `CodeLock.UnlockWithCode`, `Door` knock + decay touch, `DudTimedExplosive.explodeTime`
  + save, `FlameThrower` flame tick/state (invoke stays `Time.time`), `MountedWeapon` `_startTime` +
  snapshot time, `RelationshipManager.CreateTeam`/`teamLifetime`, `SleepingBag` unlock timers,
  `nextRespawnTime`/`nextSuicideTime` (player_lookup, combat/respawn, combat/commands,
  base/respawn), `BuildingPrivlidge.nextProtectedCalcTime` (upkeep, cupboard, save),
  `SurveyCharge` `lastSurveyTime`, `ItemCrafter` end times (update, load, save),
  `SaveRestore.TimeSinceLastSave`, `BaseLiquidVessel.lastFillTime`, `Chat.sayImpl` `NextChatTime`,
  clans' `RealTimeSince`s (`LocalClan._sinceLastRefresh`, the leaderboard cache: `clans::Now.real`).
- `Time.time` (`start::time`), was `SimTime`: `BaseVehicle` push stamps, `Catapult`
  `timeSinceLastFire`, `Chainsaw` reload signal, `WaterWheelMountable` toast.
- Persist: `LoadedTimers` targets on `Time.time`/realtime, saved against `info.game_time` /
  `info.real_time` (`loaded_at` stays the save_clock key); `loadingTimeout` fallback likewise.

Tests: tests/server/unit/loot_countdown_clock.rs, tests/server/unit/clock_domains.rs.

## Left (size)

- No lockstep (`StartFrame`) run is checkable on devbox2: regress replays run a free clock
  (`start::time == SimTime`; `game_time == info.time`) and the vector bench sets SimTime to
  vanilla's `Time.time`, so `Time.time`-vs-`SimTime` fixes are byte-neutral on both. The det /
  world-check vanilla runs (out/vectors/*, det.jsonl) stayed on the old box.
- Antihack: `TriggeredNoclip`/`TriggeredMovementAntiHack` (TODO(exact) in place) and the
  violation stamps fed from `SimTime` (entity/antihack.rs) — rsf-antihack owns the clock.
- `BasePlayer.lastWoundedStartTime` (realtime) and `secondsSinceWoundedStarted` (`TimeSince`)
  share `CombatState.wounding.started` (combat/wounded.rs) with pins (`wounded_before`).
- `Time.time` reads still on `SimTime` (sweep.tsv rows `T … []` whose file names `SimTime`, ~20
  files: attack/reload cooldowns, stall, unparent time, StartSleeping, ServerFall, Bradley
  scientists…). Players' attack clock is deliberately `SimTime` (`LockstepAttackClock` is
  NPC-only); judge each with a lockstep entry, not by sweep.
- Recorded loot countdowns (`start_recorded`, `resume_recorded`) compare vanilla's recorded
  `Time.time` with `SimTime` (pins' clock).
- `teamLifetime` after the anchor drifts by vanilla's per-frame realtime (unpinned: our realtime is
  `Time.time` + a constant skew; rand.jsonl `frames` `rt`/`drts` hold vanilla's).

## Round 2

- `teamStartTime` of a save-loaded team: not saved (RelationshipManager.Save), so pinned —
  `team_first_lifetimes` (tools/replay teams.rs) = vanilla's first `teamLifetime` per team in the
  window; `teams::update::start_time` anchors on it at our first send. abteam A/B (A = 1b63df3ff):
  only `CLIENT_ReceiveTeamInfo` (102 entries) + pins.json moved; per-entry max lifetime gap to
  vanilla 90–590 s → ≤ 4 s (the 4 s ones are sends vanilla didn't make), 39/120 within 10 ms;
  world-paint first send 1394.8535 vs vanilla 1394.8545.
- `SaveInfo.time` reads that are vanilla's `cachedTime.Time` / `GetNetworkTime` (baseEntity, train,
  crane, windmill, mortarCooldown, bike/ram fixedTime, balloon) → `info.game_time`; engineTime →
  `info.real_time`; `get_network_time` → `start::time`. save_clock/pins keys (`tod`, life story,
  player_disk, contacts, `LoadedAt` deltas) stay on `info.time`.
- tools/ab-classify.py: an ab-bytes result's ours.jsonl DIFFs by message type / one key's bytes.

## Proof

ab-needed ALL (clans `Now` rename): full A/B vs c5fbeddb0 (= merge base 24524a967's binary),
out/clocks/abfull2 (report.txt, summary.txt): 137 DIFF, 0 ERROR of 232; B regress 232/232 pass.
Classified over ours.jsonl: `det-spawns.jsonl` site line numbers only; PlayerTeam `teamLifetime`
(RelationshipManager.cs:207, realtime − teamStartTime) in 115 entries — vanilla's differs from both
sides (team started before the window, see above); flamethrower condition / ammo remainder and the
`MountedWeapon` snapshot time move by ulps, each closer to vanilla's tap value (life5-tod,
decay-vehicles-s20). Prepush PASS after the merge.
