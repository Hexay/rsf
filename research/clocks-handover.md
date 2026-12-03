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
scratch scripts (xref.sh, sweep.py, helpers.py) were in the session scratchpad. The snapshot is
stale (renamed `sweep-STALE-2026-12-01.tsv`); its "clocks named" column predates later fixes and
misses clocks read through helpers (`attack_time`, `host.now`): re-run the xref before trusting it.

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
  clans' `RealTimeSince`s (`LocalClan._sinceLastRefresh`, the leaderboard cache: `clans::Now.real`),
  `BasePlayer.lastWoundedStartTime`/`TimeSinceWoundedStarted` (combat/wounded.rs; the wound pins
  `wounded_before`/`resume_saved_wounds` with it; `WoundingTick`'s invoke stays `Time.time`).
- `Time.time` (`start::time`), was `SimTime`: `BaseVehicle` push stamps, `Catapult`
  `timeSinceLastFire`, `Chainsaw` reload signal, `WaterWheelMountable` toast.
- Persist: `LoadedTimers` targets on `Time.time`/realtime, saved against `info.game_time` /
  `info.real_time` (`loaded_at` stays the save_clock key); `loadingTimeout` fallback likewise.

Tests: tests/server/unit/loot_countdown_clock.rs, tests/server/unit/clock_domains.rs.

## Left (size)

- `Time.time`-vs-`SimTime` fixes are byte-neutral on regress (free clock: `start::time == SimTime`;
  `game_time == info.time`) and on the vector bench (SimTime = vanilla's `Time.time`); only a
  lockstep (`StartFrame`) run shows them. Judge player sites on `task player:world`
  (docs/server/NPCS.md § Player world check): add the call/field on both sides, re-capture.
- Antihack: `TriggeredNoclip`/`TriggeredMovementAntiHack` (TODO(exact) in place) and the
  violation stamps fed from `SimTime` (entity/antihack.rs) — rsf-antihack owns the clock.
- `Time.time` reads on `SimTime`: closed (2026-12-03). Under lockstep `SimTime` differs from
  `start::time` by a constant, so a timer set and compared on one clock is exact; only a mix of
  clocks, or a value saved/sent/dumped, can diverge. The 24 rsf-server files that read `SimTime`
  beside `start::time`/realtime were read site by site: each timer is set and compared on one
  clock, or converts through the pins' clock on purpose (replay pins); none mixes. The Dec 1 list's
  other sites were already on `start::time` or vanilla's recorded clock. player:world found the reload clock
  (`unscaledTime`, now `sim::unscaled_time`); attack cooldown, `sleepStartTime`, `lastFallTime`
  and `lastWoundedStartTime` match vanilla there.
- Recorded loot countdowns (`start_recorded`, `resume_recorded`) compare vanilla's recorded
  `Time.time` with `SimTime` (pins' clock). Parked: replay-pin paths, no det run reaches them.
- Loaded `TimeSince`s (e.g. `baseBoat.shoreDriftTimerValue`) sit one constant per entry off vanilla
  in entries without ClockTap `tt` or `window.end.sav` (75 in the clocks11 A/B): the load is anchored
  exactly (`+rsf.clock`), but no end save = no preroll (sends early, reads low) and no `tt` = no warp
  (sends late, reads high). Not recoverable from those captures; only a re-capture fixes them.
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

## Round 3 (lockstep entries re-captured)

- Oracle install `/srv/agents/work/rust-builds/26139947-oracle` (docs/truth/LINUX-INSTALL.md §
  Oracle install); `out/vectors/npcw1` and `out/vectors/vehicles` re-captured from it.
  Baselines at dfc24d2c3: npc:world `npcs 335 state 295 container 295 pos_1m 188 health 313
  target 310`; vehicles:world 15711/25208 lines.
- Neither check reads wire bytes, so item 2's save clocks stay unverified against vanilla there.
- Sweep rows that were not clock bugs: `ServerFall`'s `now` is unused; `UpdateUnparentTime`,
  movement-violation times and the tick's antihack `now` are rsf-antihack's clock (left).
- `BaseVehicle.GetNetworkTime` = `Time.fixedTime` (`clocks::fixed::fixed_time`), was SimTime:
  abveh (A dfc24d2c3) 45 DIFF, only the vehicle update RPCs' time arg, now on vanilla's 1/16 s
  grid (clocks3-loot-w7: vanilla 607.75, 607.875 …; A 615.056 …; B 615.0, 615.125 …; the
  ~7 s offset is the pre-existing clock origin). vehicles:world unchanged.
- TimedExplosive fuse / dud kill on `Time.time` (NextDue shifts back to sim seconds): npc:world
  unchanged.
- Attack clock: `nextAttackTime`, `lastTickTime`, desync, stall on `Time.time` for every owner;
  `LockstepAttackClock` removed. npc:world unchanged (its players never tick); abtick + det-twice:
  see the report.
- Left: decay/privilege invoke stamps (`IsCacheValid`, `StartBeingDemolishable`,
  `DecayEntity.ServerInit`): same-domain compares, no lockstep entry builds.

## Round 4

- The ~7 s "offset" in round 3 was the tap's pre-window rows; there is none. The late first ram
  update (clocks3-loot-w7) was tools/replay `vehicle_tracks`: runs before the entity's first
  snapshot were dropped from the pins. Fixed for heard runs of saved vehicles (`Early`).
- Lagging `Time.time` without ClockTap `tt` (44 of 233 entries; 17 have window.end.sav): **not
  wired**. Scored offline against ClockTap truth on the 25 entries that lag > 0.15 s
  (scratch lageval.py: the save-to-save loss spread over tap gaps > `maximumDeltaTime` 0.125 s,
  saves placed at the median mark offsets −0.565 / +0.242 s): 14 better in mean and max error than
  no warp, 11 worse in one (itemphys-poses-s40 0.54 → 0.78 s mean, livestock-herd-navtiles
  0.09 → 0.60 s mean). Discriminators: the start save sits 0–4.6 s before the mark (save
  timing varies); the tap's send gaps only bound frame lengths (a gap holds several frames). Probe
  rets give `Time.time` only up to desync/deltaTime (CalculateCooldownTime). Needs per-frame
  records: re-capture with ClockTap.

## Round 5 (ClockTap re-captures)

- All 44 no-tt entries are botfarm windows. Re-captured as new `-tt` entries (staged in
  out/regress-stage/clocks5, pinned on 13a3322df; install is main's): mutate-r1..r6-tt,
  ballista-r2/r5/r10-tt, mortar-r1/r3/r6/r11/r12-tt (data/repro scripts, same seeds; siege-spawn-r7 has
  no script), and clocks5-hunt-s1..s4-tt (botfarm `--max-scenarios 5` run aimed at hunt-1's lagging
  entries; new windows, not twins). Entries lagging < 0.31 s got no new window.
- A warm repro/botfarm vanilla doesn't lag (new windows: tt loss 0.001–0.07 s). **warp.rs's lag path
  stays tested only by the existing lagging tt entries; keep those.**
- Retirement rule: twin's coverage.json ⊇ old's (or the loss is hit by another entry) and replays
  at least as close. Twins mostly lose world-state fns (turrets, mounts) other entries hit; mutate-r2/r3/r5
  windows came out 3–4× shorter. Scratch covcmp.py prints both per pair.

## Round 6 (MotorRowboat.Save, mb= captures)

- fix-clocks10 (landed 51f4324c4): `motorBoat` for spawned boats, `rsf.dumpveh`'s `mb=` token.
  out/vectors/{boats,vehicles-vendor,vehicles2,vehicles} were swapped (2026-12-03) for re-captures with
  the mb= tap (out/tap-bin/clocks10, `tools/determinism-run.sh`; the scenarios' `# World check` / vehicles2's `# Capture` lines).
  The old boats/vehicles dirs' probe.jsonl (vector sources, already in data/vectors) went with them.
- fix-clocks11: `BaseBoat.Save` (`baseBoat.shoreDriftTimerValue`); a spawned boat sent none, a loaded
  one its record's, frozen.

## Proof

ab-needed ALL (clans `Now` rename): full A/B vs c5fbeddb0 (= merge base 24524a967's binary),
out/clocks/abfull2 (report.txt, summary.txt): 137 DIFF, 0 ERROR of 232; B regress 232/232 pass.
Classified over ours.jsonl: `det-spawns.jsonl` site line numbers only; PlayerTeam `teamLifetime`
(RelationshipManager.cs:207, realtime − teamStartTime) in 115 entries — vanilla's differs from both
sides (team started before the window, see above); flamethrower condition / ammo remainder and the
`MountedWeapon` snapshot time move by ulps, each closer to vanilla's tap value (life5-tod,
decay-vehicles-s20). Prepush PASS after the merge.
