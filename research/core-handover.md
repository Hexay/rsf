# Core-type breadth ports (rsf-server)

Core types port into rsf-server itself (decision 2026-11-21): new files only, `pub fn` + `/// port:` +
`#[crate::probe::hit]`, unwired; every tag gets a `Vector-Skip` trailer. One section per agent.

## Players

Branch `fix-port-player` (worktree /srv/agents/work/rf-port-player). Types: BasePlayer (+nested),
PlayerInventory, PlayerEyes, PlayerLoot, PlayerMetabolism, PlayerModifiers, PlayerBelt.

Start here
- Work list: BasePlayer.* is a `[closure] shared` glob, so `task port:queue -- BasePlayer` errors and
  `--ready` skips it. Sweep each census-called name instead: scratch `queue-all.sh <names> <out>`
  (rsre queue per name, `DOTNET_ROLL_FORWARD=Major` as Taskfile sets it; ~7 s/name). Output of the
  2026-11-21 sweep: out/port-player/queue-all.txt, own-type rows out/port-player/own-queue.tsv
  (235 queued, 198 ready). Names = census (out/census/26139947.json) minus tags on master + fix-port-*.
- Trivial getters (≤12 IL bytes: IsSleeping, IsAdmin…) aren't queued; ported anyway as callees.

Files (all unwired)
- entity/player_flags.rs — full `PlayerFlags` (`pf`), HasPlayerFlag, Is* predicates, isMounted/GetMounted/
  GetMountedVehicle, InSafeZone, TriggeredNoclip.
- entity/player_eyes.rs — PlayerEyes positions/rotations; `view_offset` derives NetworkUpdate's viewOffset.
- entity/player_move.rs — GetOffset/GetCenter, GetSpeed*, swimming, WaterFactor, AirFactor; `MoveScales`
  component holds clothing/weapon speed fields.
- entity/player_lookup.rs — FindSleeping/FindBot*, GetInfoInt/Bool, ConsoleMessage, Can/Mark Suicide/Respawn
  (on `CombatState`), EndLooting. player_net.rs — InjureState, network cache, spectators (none modelled).
- entity/player_held.rs, player_model.rs, player_misc.rs, player_life.rs, player_cleanup.rs, player_inv_find.rs,
  player_inv_events.rs, player_belt.rs, player_clothing.rs, player_triggers.rs (ladder count),
  player_missions.rs (`Missions`, no instances), player_stall.rs (stall/idle-kick, gesture stubs),
  player_state.rs (displayName, injure state, achievements: never, not official); loot/player_loot.rs;
  metabolism/player_core.rs; clans/player_kill.rs (HandleClanPlayerKilled).
- Tests: tests/server/unit/entity_player_misc.rs.

Done inline elsewhere (left; tag/merge in the exact pass)
- AntiHackPadding (entity/bounds.rs antihack_padding), WorldSpaceBounds (bounds.rs world_bounds),
  OnHealthChanged + LifeStoryHurt/Heal (combat/state.rs set_any_health), LifeStoryGenericStat (life_story.rs
  add_life_stat), LifeStoryKill players-only (combat/death.rs), EnsureUpdated (events/heli/targets.rs
  threat_level), UpdateWorkbenchFlags (craft/workbench.rs), ComputeObserverShouldSkipOcclusion +
  OcclusionShouldSeeAllPlayers (occlusion/pairs.rs), PlayerLoot.Check (loot/panel.rs loot_tick),
  UpdateRotationFromTick/OnReceivedTick (entity/tick.rs), PlayerEyes.position w/o crawl (bounds.rs eyes_position),
  PlayerMetabolism.ServerUpdate (metabolism/update.rs), PlayerModifiers.ServerUpdate (modifiers/tick.rs),
  PlayerLoot.AddContainer (ours has no container list), ServerEnforceViolations (rsf-antihack validate.rs enforce).
- Also inline: WoundInsteadOfDying (combat/wounded.rs), AttackerInfo (combat/attacker_info.rs), RunOfflineMetabolism
  (metabolism/offline.rs, flag-driven), tickHistoryCapacity (entity/tick_history.rs record), NetworkQueueList
  (groups.rs Subscriber.queue), NeedsSerialization* (net_cache.rs cached_for), fog lists/OnFogOfWarStale/
  SendFogImagesToClient (entity/loading.rs), ServerCurrentDeathNote (combat/death_marker.rs), BaseNetworkable
  CanUseNetworkCache's player branch (net_cache.rs can_use; player_net.rs mirrors it).
- Left (state not modelled): gestures, pings (TotalPingCount), receive-tick listeners, rigidbody, fog upload,
  UpdatePlayerStateMissionsData, Server_RequestValidMissionsUpdate, tickHistoryMatrix, PreInitShared.
- SetHostileDuration not ported: `UnHostile`'s map is private to combat/state.rs (needs a setter there).
- The PlayerServerStates frame loop (ServerCycle, ServerUpdateParallel, CachePlayerTransforms, GetWaterFactors×3,
  ServerCachePlayerInfo, ServerPreFinalize, FinalizeTickParallel, SendNetworkPositions, SendEntitySnapshots…)
  is ours' schedule (schedule/mod.rs, entity/admission.rs, entity/network.rs): not ported standalone.

Gotchas
- Private helpers can't be reused without editing existing files: VehicleParent and parentRotation are
  re-derived (commented) in player_flags.rs / player_eyes.rs.
- Clock: vanilla realtimeSinceStartup sites use SimTime here, matching ours' violation/suicide stamps (TODO(exact)).

Queue position / counts: see the latest SendMessage to main; regenerate with the sweep above.
