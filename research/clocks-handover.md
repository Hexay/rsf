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

- `SaveInfo.time` on the wire / in `persist::clocks` (`baseEntity.time`, `mortarCooldown` of a
  never-set cooldown, train/crane/bike times, `LoadedAt`): ~35 `info.time` reads; needs a
  lockstep-entry byte A/B. entity/save.rs:54 `real_time(world, info.time)` likewise.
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
- `teamStartTime` of a team made before a replay window is unpinned (ours 0).

## Proof

ab-needed ALL (clans `Now` rename): full A/B vs c5fbeddb0 (= merge base 24524a967's binary),
out/clocks/abfull2 (report.txt, summary.txt): 137 DIFF, 0 ERROR of 232; B regress 232/232 pass.
Classified over ours.jsonl: `det-spawns.jsonl` site line numbers only; PlayerTeam `teamLifetime`
(RelationshipManager.cs:207, realtime − teamStartTime) in 115 entries — vanilla's differs from both
sides (team started before the window, see above); flamethrower condition / ammo remainder and the
`MountedWeapon` snapshot time move by ulps, each closer to vanilla's tap value (life5-tod,
decay-vehicles-s20). Prepush PASS after the merge.
