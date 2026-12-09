# Realtime-source sites (build 26139947)

Every vanilla caller of a realtime source (out/rtaudit/*.txt, `task rsre -- xref 26139947 callers …`), ours' port site
and what ours returns under `rsf.lockstep` against tools/tap DetClock. Verdicts: FIXED 27, budget 7, log 34, n/a 11, ok 3, ok-ep 15, ok-rt 129, rel 5, timeout 1, unported 312, unwired 15, wall 58.
Regenerate: out/rtaudit/{sites,classify,asm,table}.py (handover § Regenerate).

| vanilla caller | source | ours | verdict |
|---|---|---|---|
| AIBrainSenses.Init | rt | rsf-npc/src/senses.rs:118 | ok-rt |
| AIBrainSenses.get_TimeSinceThreat | rt |  | unported |
| AIInformationZone.BudgetedTick | rt | rsf-npc/src/zone_life.rs:220 | ok-rt |
| AIInformationZone.NavmeshBuildingComplete | rt |  | unported |
| AIInformationZone.PassesBudget | rt |  | unported |
| AIInformationZone.ProcessDistances | rt |  | unported |
| AIMemoryBank.GetTimeSinceSet | rt | rsf-npc/src/memory.rs:39 | ok-rt |
| AIMemoryBank.Set | rt | rsf-npc/src/memory.rs:26 | ok-rt |
| AIThinkManager.DoProcessing | rt | rsf-npc/src/think.rs:92 | ok-rt |
| AdventCalendar.AwardGift | Now |  | unported |
| AdventCalendar.WasAwardedTodaysGift | Now |  | unported |
| AnimalBrain.IdleState.FaceNewDirection | rt |  | unported |
| AnimalBrain.IdleState.StateThink | rt |  | unported |
| AntiHack.AddViolation | rt | rsf-antihack/src/state.rs:215 | FIXED: antihack::clock (rsf-server passed SimTime) |
| AntiHack.Cycle | unscaled |  | unported |
| AntiHack.FadeViolations | rt | rsf-antihack/src/validate.rs:217 | FIXED: antihack::clock |
| AntiHack.GroupedLog.SetInitial | unscaled |  | unported |
| AntiHack.ResetTimer | rt | rsf-antihack/src/state.rs:173 | FIXED: antihack::clock |
| AntiHack.ShouldIgnore | rt | rsf-antihack/src/ignore.rs:26 | FIXED: antihack::clock (LastAdminCheatTime) |
| AntiHack.TestAreFlying | rt |  | FIXED: antihack::clock (LastInAirTime) |
| AppIOEntity.GetBuildingPrivilege | rt | rsf-io/src/remote.rs:46 | FIXED: io::clock realtime (was SimTime's, a step ahead in lockstep) |
| AttackEntity.CalculateCooldownTime | unscaled | rsf-server/src/entity/attack.rs:32 | ok: callers pass start::time (unscaled=false) or unscaled_time (reload) |
| Auth_CentralizedBans.CheckIfPlayerBanned | Epoch |  | unported |
| Auth_PremiumServer.Run | rtD |  | unported |
| Auth_Steam.Run | sw.Elapsed | rsf-server/src/conn/auth/routine.rs:27 | timeout 30 s: det never times out; ours has no wall timeout |
| AutoTurret.IdleTick | rtD | rsf-server/src/autoturret/aim.rs:125 | ok-rt |
| AutoTurret.OnAttacked | rtD | rsf-server/src/autoturret/mod.rs:151 | ok-rt |
| AutoTurret.SetTarget | rtD | rsf-io/src/turret.rs:113 | FIXED: io::clock realtime (was SimTime's, a step ahead in lockstep) |
| AutoTurret.TargetScan | rtD | rsf-server/src/autoturret/scan.rs:208 | ok-rt |
| AutoTurret.TargetTick | rtD | rsf-server/src/autoturret/tick.rs:21 | ok-rt |
| BaseAIBrain.DoMovementTick | rt | rsf-npc/src/brain_life.rs:221 | ok-rt |
| BaseAIBrain.StartMovementTick | rt | rsf-npc/src/brain_life.rs:196 | ok-rt |
| BaseBoat.DriftDelayed | rt | rsf-vehicle/src/marine.rs:78 | ok-rt |
| BaseBoat.SetDriftDelayAmount | rt |  | unported |
| BaseCombatEntity.IsHostile | rt | rsf-server/src/combat/state.rs:174 | ok-rt |
| BaseCombatEntity.MarkHostileFor | rt | rsf-server/src/combat/state.rs:152 | ok-rt |
| BaseEntity.IsUnderground | rt | rsf-server/src/entity/underground.rs:27 | ok-rt |
| BaseEntity.PendingFileRequest..ctor | rt |  | unported |
| BaseGameMode.OnMatchBegin | rt |  | unported |
| BaseGameMode.OnThink | rt |  | unported |
| BaseLiquidVessel.ClearBusy | rt |  | unported |
| BaseLiquidVessel.FillCheck | rt | rsf-server/src/liquid/fill.rs:88 | ok-rt (fill.rs now = realtime) |
| BaseLiquidVessel.IsWeaponBusy | rt |  | unported |
| BaseLiquidVessel.SetBusyFor | rt |  | unported |
| BaseLiquidVessel.StartFilling | rt | rsf-server/src/liquid/fill.rs:63 | ok-rt (fill.rs now) |
| BaseMission.AssignMission | DTO.UtcNow |  | unported |
| BaseMission.MissionEnded | DTO.UtcNow |  | unported |
| BaseMission.MissionInstance.ServerThink | DTO.UtcNow |  | unported |
| BaseMission.PlayerRequestedValidStatesUpdate | rt | rsf-server/src/notify/missions.rs:97 | ok-rt |
| BaseMission.Server_StartMissionValidStateWorkQueue | rt | rsf-server/src/notify/missions.rs:137 | ok-rt (caller's now = realtime) |
| BaseMission.Server_UpdateMissionValidState | rt | rsf-server/src/truth/missions.rs:85 | ok-rt (stamp = last_queue, realtime) |
| BaseNetworkable.ThreadSafeTime.TakeSnapshot | Now,rt |  | unported |
| BaseNpc.Attack | rt |  | unported |
| BaseNpc.AttackReady | rt |  | unported |
| BaseNpc.BlockEnemyTargeting | rt |  | unported |
| BaseNpc.BlockFoodTargeting | rt |  | unported |
| BaseNpc.StartAggro | rt |  | unported |
| BaseNpc.StartAttack | rt |  | unported |
| BaseNpc.StartEating | rt |  | unported |
| BaseNpc.TickBehaviourState | rt |  | unported |
| BaseNpc.TickBlockEnemyTargeting | rt |  | unported |
| BaseNpc.TickBlockFoodTargeting | rt |  | unported |
| BaseNpc.TickEating | rt |  | unported |
| BaseNpc.TickSenses | rt |  | unported |
| BaseNpc.TickWakeUpBlockMove | rt |  | unported |
| BaseNpc.TryAggro | rt |  | unported |
| BaseNpc.WakeUpBlockMove | rt |  | unported |
| BaseNpc.WantsToFlee | rt |  | unported |
| BasePet.ProcessMovementQueue | rt | rsf-ai/src/pet.rs:17 | ok-rt |
| BasePlayer.ApplyWoundedStartTime | rt |  | unported |
| BasePlayer.CanAcceptMission | DTO.UtcNow |  | unported |
| BasePlayer.CanRespawn | rt | rsf-server/src/entity/player_lookup.rs:103 | ok-rt (player_lookup now = realtime) |
| BasePlayer.CanSuicide | rt | rsf-server/src/entity/player_lookup.rs:87 | ok-rt |
| BasePlayer.CleanupExpiredProjectiles | rt | rsf-server/src/guns/fired.rs:102 | ok-rt |
| BasePlayer.EligibleForWounding | rt | rsf-server/src/combat/wounded.rs:142 | ok-rt (since_wounded) |
| BasePlayer.EnsureUpdated | rt |  | unported |
| BasePlayer.EnterGame | TimeEx.ts | rsf-server/src/combat/state.rs:220 | rel: UnHostile on SimTime both sides (sentinel 0 never hostile either way) |
| BasePlayer.FinalizeTickParallel | rt |  | unported |
| BasePlayer.GatherPlayersToUpdate | rtD | rsf-server/src/entity/admission.rs:37 | rel: SimTime f64 vs RealtimeD; NEG_INFINITY sentinel draws as vanilla's 0 does; rounding-level only |
| BasePlayer.GetHostileDuration | TimeEx.ts |  | unported |
| BasePlayer.IsHostile | TimeEx.ts | rsf-server/src/combat/state.rs:175 | rel: as EnterGame; non-player arm ok-rt |
| BasePlayer.IsHostilePaused | rt | rsf-server/src/entity/player_state.rs:51 | ok-rt |
| BasePlayer.LifeStoryLogDeath | Epoch | rsf-server/src/combat/death.rs:47 | ok-ep (death.rs timeDied = epoch_now) |
| BasePlayer.LifeStoryStart | Epoch | rsf-server/src/entity/player_life.rs:101 | unwired (no caller); RespawnAt's born is start::frame_time, saved via epoch_at |
| BasePlayer.Load | rtu,rtu= | rsf-server/src/persist/sleeper.rs:88 | ok: a loaded currentLife keeps its timeBorn (life_story_proto); timeUntilLoadingExpires via player_disk/save_clock |
| BasePlayer.MarkHostileFor | TimeEx.ts | rsf-server/src/combat/state.rs:155 | rel: as EnterGame; non-player arm ok-rt |
| BasePlayer.MarkRespawn | rt | rsf-server/src/entity/player_lookup.rs:109 | ok-rt |
| BasePlayer.MarkSuicide | rt | rsf-server/src/entity/player_lookup.rs:96 | ok-rt |
| BasePlayer.NoteFiredProjectile | rt | rsf-server/src/guns/fired.rs:128 | ok-rt |
| BasePlayer.OnProjectileAttack | rt | rsf-server/src/guns/attack.rs:40 | ok-rt (fired::expired) |
| BasePlayer.OnProjectileRicochet | rt | rsf-server/src/guns/update.rs:235 | ok-rt (fired::expired) |
| BasePlayer.OnProjectileUpdate | rt | rsf-server/src/guns/update.rs:52 | ok-rt (fired::expired) |
| BasePlayer.RecentlyInAir | rt | rsf-antihack/src/state.rs:179 | FIXED: antihack::clock |
| BasePlayer.Save | rtu | rsf-server/src/entity/save_player.rs:59 | ok: timeUntilLoadingExpires via save_clock (0 for a player of this run) |
| BasePlayer.SendRespawnOptions | Epoch | rsf-server/src/combat/respawn.rs:95 | ok-ep (fadeIn on epoch_now) |
| BasePlayer.ServerNoteFiredProjectile | rt |  | unported |
| BasePlayer.ServerUpdatePlayerMutes | DTO.UtcNow,rt | rsf-server/src/admin/mute.rs:86 | ok-rt |
| BasePlayer.SetHostileDuration | TimeEx.ts |  | unported |
| BasePlayer.SetHostilePauseTime | rt |  | unported |
| BasePlayer.StartServerDemoRecording | Now |  | unported |
| BasePlayer.StartTutorial | rt |  | unported |
| BasePlayer.TriggeredAntiHack | rt | rsf-antihack/src/state.rs:184 | FIXED: antihack::clock |
| BasePlayer.TriggeredMovementAntiHack | rt | rsf-server/src/entity/player_misc.rs:12 | FIXED: antihack::clock = realtime (was SimTime: true in the first `seconds` of a lockstep run off the 0 stamp) |
| BasePlayer.TriggeredNoclip | rt | rsf-server/src/entity/player_flags.rs:162 | FIXED: antihack::clock |
| BasePlayer.UsedAdminCheat | rt | rsf-antihack/src/ignore.rs:43 | FIXED: antihack::clock (ragdoll passed SimTime) |
| BasePlayer.get_TimeSinceWoundedStarted | rt |  | unported |
| BasePlayer.get_currentCraftLevel | rt | rsf-server/src/craft/workbench.rs:173 | ok-rt |
| BaseProjectile.GetReloadCooldown | unscaled | rsf-server/src/guns/reload.rs:50 | ok-rt (reload.rs now = unscaled_time) |
| BaseProjectile.GetReloadIdle | unscaled |  | unported |
| BaseProjectile.HasReloadCooldown | unscaled | rsf-server/src/guns/reload.rs:56 | ok-rt (unscaled_time) |
| BaseProjectile.ServerFractionalReloadInsert | unscaled | rsf-server/src/guns/reload.rs:176 | ok-rt (unscaled_time) |
| BaseSiegeWeapon.ServerInit | rt |  | unported |
| BaseVehicle.IsDespawnEligable | rt | rsf-server/src/vehicle/owner.rs:54 | ok-rt |
| BaseVehicle.SetupOwner | rt | rsf-server/src/vehicle/owner.rs:39 | ok-rt |
| BenchmarkInfo.Update | Now,rts,rts= |  | unported |
| BiofuelGenerator.Stir | rt | rsf-io/src/biofuel_process.rs:129 | FIXED: io::clock realtime (was SimTime's, a step ahead in lockstep) |
| BiofuelGenerator.UpdateStirCharge | rt | rsf-io/src/biofuel_process.rs:116 | FIXED: io::clock realtime (was SimTime's, a step ahead in lockstep) |
| Bootstrap.LogLoadingStep | rts,rts= |  | unported |
| Bootstrap.Start | rts,rts= |  | unported |
| BuildingPrivlidge.ClearAuthList | Epoch | rsf-server/src/privilege/cupboard.rs:253 | ok-ep (cupboard::epoch = epoch_now) |
| BuildingPrivlidge.GetProtectedMinutes | rt | rsf-server/src/privilege/upkeep.rs:247 | ok-rt |
| BuildingPrivlidge.MarkProtectedMinutesDirty | rt |  | unported |
| BuildingPrivlidge.RecalculateGroupUpkeep | Epoch | rsf-server/src/privilege/cupboard.rs:125 | ok-ep (cupboard::epoch) |
| BuildingPrivlidge.RemovePlayer | Epoch | rsf-server/src/privilege/cupboard.rs:239 | ok-ep (cupboard::epoch) |
| BuriedItem.Create | DTO.UtcNow | rsf-server/src/deployable/small/buried_items_port.rs:92 | unwired (BuriedItems not spawned) |
| BuriedItems.PruneExpiredItems | DTO.UtcNow | rsf-server/src/deployable/small/buried_items_port.rs:183 | unwired |
| BuriedItems.Register | DTO.UtcNow | rsf-server/src/deployable/small/buried_items_port.rs:136 | unwired |
| BuriedItems.Save | DTO.UtcNow | rsf-server/src/deployable/small/buried_items_port.rs:244 | unwired |
| CarPhysics..ctor | rt | rsf-vehicle/src/car_physics_update.rs:10 | FIXED: lastMovingTime stamped with realtime (was Time.time; vanilla's sleep check then waits ~3610 s in det) |
| ClanAsyncResult.get_Elapsed | sw.Elapsed |  | unported |
| ClanManager.Server_GetLeaderboard | rts,rts= | rsf-server/src/clans/rpc.rs:231 | ok-rt (clans::now real = realtime) |
| ClanUtility.Timestamp | DTO.UtcNow |  | wall: not rewritten (Rust.Clans) |
| CodeLock.UnlockWithCode | rt | rsf-server/src/base/code_lock.rs:194 | ok-rt |
| CollectableEasterEgg.RPC_PickUp | rt | rsf-server/src/events/hunt/eggs.rs:173 | ok-rt |
| CollectableEasterEgg.RPC_StartPickUp | rt | rsf-server/src/events/hunt/eggs.rs:165 | ok-rt |
| CombatLog.Get | rt | rsf-server/src/combat/combat_log_port.rs:51 | unwired (port fns, no caller) |
| CombatLog.Log | rt | rsf-server/src/combat/combat_log_port.rs:72 | unwired |
| CompanionServer.BanList.Ban | TimeEx.rt |  | unported |
| CompanionServer.BanList.Cleanup | TimeEx.rt |  | unported |
| CompanionServer.BanList.IsBanned | TimeEx.rt |  | unported |
| CompanionServer.CameraRendererManager.CompleteRenderers | sw.Elapsed |  | unported |
| CompanionServer.Cameras.CameraRenderer.CanRender | TimeEx.rt |  | unported |
| CompanionServer.Cameras.CameraRenderer.CompleteRender | TimeEx.rt |  | unported |
| CompanionServer.Listener.Update | rts,rts=,sw.Elapsed |  | unported |
| CompanionServer.NotificationList.SendNotification | TimeEx.rt |  | unported |
| CompanionServer.SubscriberList.Add | TimeEx.rt |  | unported |
| CompanionServer.SubscriberList.CleanupExpired | TimeEx.rt,sw.Elapsed |  | unported |
| CompanionServer.SubscriberList.HasAnySubscribers | TimeEx.rt |  | unported |
| CompanionServer.SubscriberList.HasSubscriber | TimeEx.rt |  | unported |
| CompanionServer.SubscriberList.Send | TimeEx.rt |  | unported |
| CompanionServer.TokenBucket.Reset | TimeEx.rt |  | unported |
| CompanionServer.TokenBucket.Update | TimeEx.rt |  | unported |
| CompanionServer.Util.BroadcastTeamChat | Epoch |  | unported |
| ComputerStation.AddBookmark | rt | rsf-server/src/deployable/electric/computer_rpc.rs:71 | ok-rt |
| ComputerStation.CanAddBookmark | rt |  | unported |
| ConVar.Admin.ServerInfo | UtcNow,rt |  | unported |
| ConVar.Admin.SetUserAuthorized | Epoch |  | unported |
| ConVar.Admin.TryGetBanExpiry | Epoch | rsf-server/src/admin/kick.rs:59 | ok-ep (callers pass users::now = epoch_now) |
| ConVar.Admin.mute | DTO.UtcNow | rsf-server/src/admin/mute.rs:37 | FIXED via epoch_now (users::now): was SimTime, a step ahead of vanilla's frame |
| ConVar.Admin.skick | Epoch | rsf-server/src/admin/kick.rs:35 | n/a: the Epoch read is the chat record (unported) |
| ConVar.App.GetPublicIPAsync | sw.Elapsed |  | unported |
| ConVar.Chat.Broadcast | Epoch |  | unported |
| ConVar.Chat.RecordPlayerAction | Epoch | rsf-server/src/conn/chat_history_port.rs:48 | unwired (no caller) |
| ConVar.Chat.sayAs | Epoch | rsf-server/src/conn/chat_say.rs:102 | ok-ep (rcon::chat stamps users::now) |
| ConVar.Chat.sayImpl | rt | rsf-server/src/conn/chat_say.rs:62 | ok-rt (chat_say.rs:76) |
| ConVar.Debugging.console_spam | sw.Ms |  | unported |
| ConVar.Decay.addfakeauthhistory | Epoch |  | unported |
| ConVar.DoorStress.BuildEnvRoutine | rt |  | unported |
| ConVar.DoorStress.MeasurePlacement | sw.Elapsed |  | unported |
| ConVar.DoorStress.MeasureRoutine | rt,sw.Elapsed |  | unported |
| ConVar.DoorStress.RunArm | rt,sw.Elapsed |  | unported |
| ConVar.DoorStress.RunFinalArm | sw.Elapsed |  | unported |
| ConVar.DoorStress.RunProposalArm | sw.Elapsed |  | unported |
| ConVar.DoorStress.SweepReassert | sw.Elapsed |  | unported |
| ConVar.DoorStress.TogglePass | sw.Elapsed |  | unported |
| ConVar.DoorStress.TogglePassRaw | sw.Elapsed |  | unported |
| ConVar.MemSnap.full | Now |  | unported |
| ConVar.MemSnap.managed | Now |  | unported |
| ConVar.MemSnap.native | Now |  | unported |
| ConVar.Nexus.broadcast_ping | rt |  | unported |
| ConVar.Nexus.ping | rt |  | unported |
| ConVar.RoomOcclusion.DrawLiveTick | rt |  | unported |
| ConVar.Satellite.LaunchValidated | sw.Elapsed |  | unported |
| ConVar.Server.save | sw.Elapsed |  | unported |
| ConVar.Softcore.raidwindow_status | Now |  | unported |
| ConnectionAuth.GetMinClientRequirement | rts,rts= |  | unported |
| ConnectionAuth.OnNewConnection | Epoch | rsf-server/src/conn/handshake.rs:101 | ok-ep (ban expiry on users::now) |
| ConnectionQueue.AddReservation | rt | rsf-server/src/conn/connection_queue_port.rs:160 | unwired (port fns, no caller) |
| ConnectionQueue.CanJumpQueue | rt | rsf-server/src/conn/connection_queue_port.rs:192 | unwired |
| ConnectionQueue.CleanupExpiredReservedSlots | rt | rsf-server/src/conn/connection_queue_port.rs:173 | unwired |
| ConnectionQueue.Cycle | rt | rsf-server/src/conn/connection_queue_port.rs:97 | unwired |
| ConnectionQueue.SendQueueUpdates | rt | rsf-server/src/conn/connection_queue_port.rs:114 | unwired |
| ConsoleNetwork.OnClientCommand | sw.Elapsed | rsf-server/src/conn/console.rs:16 | log: profiling/timing only |
| ConsoleSystem.Arg.GetTimestamp | DTO.UtcNow | rsf-server/src/console_args.rs:126 | FIXED via epoch_now (callers pass users::now) |
| ConsoleSystem.GetLogStream | UtcNow |  | unported |
| ConsoleSystem.LogToFile | UtcNow |  | unported |
| ConsoleSystem.OpenLogFile | UtcNow |  | unported |
| ContainerCorpse.GetCachedTc | rt |  | unported |
| DeliveryDrone.Setup | rts= |  | unported |
| DeliveryDrone.Think | rts,rts= |  | unported |
| DirectoryEx.Backup | Now |  | unported |
| Door.RPC_KnockDoor | rt | rsf-server/src/base/door.rs:158 | ok-rt |
| Door.RPC_OpenDoor | rt | rsf-server/src/base/door.rs:84 | ok-rt (touch_decay) |
| Drone.FixedUpdate | TimeEx.ts |  | unported |
| Drone.Hurt | TimeEx.ts |  | unported |
| Drone.OnCollisionEnter | TimeEx.ts |  | unported |
| Drone.OnCollisionStay | TimeEx.ts |  | unported |
| Drone.TryStorageDrop | TimeEx.ts |  | unported |
| DudTimedExplosive.Load | rt |  | unported |
| DudTimedExplosive.SetFuse | rt | rsf-server/src/weapons/explosive/mod.rs:137 | ok-rt |
| DungeonNavmesh.FinishBuildingNavmesh | sw.Elapsed |  | unported |
| DungeonNavmesh.UpdateNavMeshAsync | rt |  | unported |
| DynamicNavMesh.FinishBuildingNavmesh | sw.Elapsed |  | unported |
| DynamicNavMesh.UpdateNavMeshAsync | rt |  | unported |
| EOS.OnLogMessage | Now |  | wall: not rewritten (Assembly-CSharp-firstpass) |
| EggHuntEvent.SpawnInitialEggs | sw.Elapsed | rsf-server/src/events/hunt/eggs.rs:77 | budget: det never yields on time; ours batches all |
| EntityDebug.Update | sw.Elapsed |  | unported |
| EnvSync.UpdateNetwork | DTO.UtcNow | rsf-server/src/metabolism/env_sync.rs:29 | n/a: Nexus branch only, not ported |
| F15.FixedUpdate | rt | rsf-server/src/events/f15.rs:162 | unported field (nextMissileTime) |
| FIMSpace.FDebug.EndMeasureAndGetTicks | sw.Ms,sw.Ticks |  | unported |
| FIMSpace.FDebug.EndMeasureAndLog | sw.Ms,sw.Ticks |  | unported |
| FIMSpace.FEditor_OneShotLog.CanDrawLog | Now |  | unported |
| FIMSpace.FProceduralAnimation.LegsAnimator.Leg.SendRaiseEvent | unscaled |  | unported |
| FIMSpace.FProceduralAnimation.LegsAnimator.Leg.SendStepEvent | unscaled |  | unported |
| FIMSpace.FProceduralAnimation.LegsAnimator.Leg.StepEventRestore | unscaled | rsf-vehicle/src/legs/leg_glue.rs:187 | ok-rt |
| FIMSpace.FProceduralAnimation.LegsAnimator.Leg.StepEventSentInCustomWay | unscaled |  | unported |
| FPSText.Update | sw.Elapsed |  | unported |
| Facepunch.BenchmarkData.Frame | rt |  | log: Facepunch.Unity telemetry/reporting |
| Facepunch.BenchmarkData.WriteJSON | Now |  | log: Facepunch.Unity telemetry/reporting |
| Facepunch.CardGames.CardGameController.ReceivedInputFromPlayer | unscaled |  | unported |
| Facepunch.CardGames.CardGameController.TryStartNewRound | unscaled |  | unported |
| Facepunch.CardGames.CardPlayerData.AddUser | unscaled | rsf-server/src/deployable/games/card_data_port.rs:151 | ok-rt |
| Facepunch.CardGames.CardPlayerData.HasBeenIdleFor | unscaled | rsf-server/src/deployable/games/card_data_port.rs:145 | ok-rt |
| Facepunch.CrashSessionMarker.RefreshFromServerTags | rt |  | log: Facepunch.Unity telemetry/reporting |
| Facepunch.CrashSessionMarker.Start | UtcNow |  | log: Facepunch.Unity telemetry/reporting |
| Facepunch.ExceptionReporter.SendReport | rt |  | log: Facepunch.Unity telemetry/reporting |
| Facepunch.ExceptionReporter.ShouldReportAgain | sw.Elapsed |  | log: Facepunch.Unity telemetry/reporting |
| Facepunch.Manifest.LoadManifest | UtcNow |  | log: Facepunch.Unity telemetry/reporting |
| Facepunch.Math.Epoch.get_Current | UtcNow |  | n/a: a source itself (Facepunch.Unity, which DetClock rewrites) |
| Facepunch.MinidumpScanner.ScanAndUploadAsync | UtcNow |  | log: Facepunch.Unity telemetry/reporting |
| Facepunch.Output.LogHandler | Epoch |  | log: Facepunch.Unity telemetry/reporting |
| Facepunch.Performance.Frame | sw.Elapsed |  | log: Facepunch.Unity telemetry/reporting |
| Facepunch.RCon.BanIP | rt |  | unported |
| Facepunch.RCon.IsBanned | rt |  | unported |
| Facepunch.RCon.OnCommand | sw.Elapsed |  | unported |
| Facepunch.RCon.Update | rt |  | unported |
| Facepunch.RCon.print_rcon_clients | UtcNow |  | unported |
| Facepunch.RCon.print_rcon_failed_logins | UtcNow |  | unported |
| Facepunch.Rcon.Listener.IsBannedIP | UtcNow |  | wall: not rewritten (Assembly-CSharp,Facepunch.Rcon) |
| Facepunch.Rcon.Listener.OnConnection | UtcNow |  | wall: not rewritten (Assembly-CSharp,Facepunch.Rcon) |
| Facepunch.Rcon.RconConnection..ctor | UtcNow |  | wall: not rewritten (Facepunch.Rcon) |
| Facepunch.Rust.Analytics.Azure.AggregateEntitiesAndItems | UtcNow,sw.Ms |  | unported |
| Facepunch.Rust.Analytics.Azure.AggregatePlayers | sw.Ms |  | unported |
| Facepunch.Rust.Analytics.Azure.AggregateTeams | sw.Ms |  | unported |
| Facepunch.Rust.Analytics.Azure.OnPlayerTick | UtcNow |  | unported |
| Facepunch.Rust.Analytics.Azure.PushPendingItemsLoopAsync | sw.Ms |  | unported |
| Facepunch.Rust.Analytics.TableStats | Now |  | unported |
| Facepunch.Rust.Analytics.UploaderStats | Now |  | unported |
| Facepunch.Rust.AnalyticsManager..ctor | Now |  | unported |
| Facepunch.Rust.AnalyticsManager.DoWork | Now |  | unported |
| Facepunch.Rust.AnalyticsTable..ctor | Now |  | unported |
| Facepunch.Rust.AnalyticsTable.Flush | Now |  | unported |
| Facepunch.Rust.AnalyticsTable.UpdateNextUploadTime | Now |  | unported |
| Facepunch.Rust.AnalyticsTable.get_WantsUpload | Now |  | unported |
| Facepunch.Rust.EventRecord.New | UtcNow |  | unported |
| Facepunch.Rust.PerformanceLogging.FlushMainThread | UtcNow,rt,sw.Ms |  | unported |
| Facepunch.Rust.PerformanceLogging.OnFrame | UtcNow,sw.Elapsed |  | unported |
| Facepunch.Rust.PerformanceLogging.ResetMeasurements | UtcNow |  | unported |
| Facepunch.Rust.Profiling.EntityProfiler.TrySerializeEntityAggregates | UtcNow |  | unported |
| Facepunch.Rust.Profiling.RuntimeProfiler..cctor | UtcNow |  | unported |
| Facepunch.Rust.Profiling.RuntimeProfiler.SerializeCommon | rt |  | unported |
| Facepunch.Rust.Profiling.RuntimeProfiler.SerializeInvokeExecutionTime | sw.Elapsed |  | unported |
| Facepunch.Rust.Profiling.RuntimeProfiler.WriteFrameData | UtcNow,sw.Elapsed |  | unported |
| Facepunch.Unity.RenderInfo.GenerateReport | Now |  | unported |
| Facepunch.WebUtil.DownloadString | sw.Elapsed |  | log: Facepunch.Unity telemetry/reporting |
| Facepunch.WebUtil.Post | sw.Elapsed |  | log: Facepunch.Unity telemetry/reporting |
| Facepunch.WebUtil.PostAsync | sw.Elapsed |  | log: Facepunch.Unity telemetry/reporting |
| Facepunch.WebUtil.PostDataAsync | sw.Elapsed |  | log: Facepunch.Unity telemetry/reporting |
| FileEx.Backup | Now |  | unported |
| FileSystem_Warmup.PrefabWarmup | sw.Elapsed |  | unported |
| FileSystem_Warmup.RunForAssets | sw.Elapsed |  | unported |
| FireBall.ServerInit | rt | rsf-server/src/weapons/fire_pins.rs:60 | ok-rt |
| FireBall.TimeAlive | rt |  | unported |
| FireBall.TimeLeft | rt | rsf-server/src/weapons/fireball_merge.rs:26 | ok-rt |
| FlameThrower.ClearBusy | rt |  | unported |
| FlameThrower.FlameTick | rt | rsf-server/src/weapons/flame_tick.rs:26 | ok-rt |
| FlameThrower.IsWeaponBusy | rt |  | unported |
| FlameThrower.SetBusyFor | rt |  | unported |
| FlameThrower.SetFlameState | rt | rsf-server/src/weapons/flamethrower.rs:117 | ok-rt |
| FlameTurret.CheckTrigger | rt | rsf-deploy/src/turrets/flame.rs:173 | ok-rt |
| FlameTurret.DoFlame | rt | rsf-deploy/src/turrets/flame.rs:228 | ok-rt (turrets env realtime) |
| FlameTurret.GetCachedPrivilege | rt | rsf-deploy/src/turrets/trigger.rs:48 | ok-rt |
| FlameTurret.MovementUpdate | rt | rsf-deploy/src/turrets/flame.rs:127 | ok-rt |
| FlameTurret.ServerThink | rt | rsf-deploy/src/turrets/flame.rs:186 | ok-rt |
| FlameTurret.SetTriggered | rt | rsf-deploy/src/turrets/flame.rs:162 | ok-rt |
| Fleck.ConnectionLimiter.TryAdd | UtcNow | rsf-server/src/rcon/listener.rs:48 | wall: not rewritten (Fleck) |
| FogMachine.GetCachedTc | rt |  | unported |
| FrankensteinPet.Attack | rt |  | unported |
| FrankensteinPet.IsOnCooldown | rt |  | unported |
| FreeableLootContainer.RPC_FreeCrate | rt |  | unported |
| FreeableLootContainer.RPC_FreeCrateTimer | rt |  | unported |
| GlobalNetworkHandler.LoadEntitiesOnStartup | sw.Ms | rsf-server/src/entity/global_handler_port.rs:148 | log: profiling/timing only |
| GlobalNetworkHandler.SendSnapshot | sw.Ms | rsf-server/src/entity/global_handler_port.rs:204 | log: profiling/timing only |
| GunTrap.GetCachedPrivilege | rt | rsf-deploy/src/turrets/trigger.rs:49 | ok-rt |
| GunTrap.ServerThink | rt | rsf-deploy/src/turrets/gun_trap.rs:138 | ok-rt |
| GunTrap.SetTriggered | rt | rsf-deploy/src/turrets/gun_trap.rs:116 | ok-rt |
| Handcuffs.InterruptUnlockMiniGame | rt |  | unported |
| Handcuffs.StartUnlockMiniGame | rt |  | unported |
| HelicopterTurret.TimeSinceTargetLastSeen | rt |  | unported |
| HelicopterTurret.UpdateTargetVisibility | rt | rsf-server/src/events/heli/guns.rs:71 | ok-rt |
| HotAirBalloon.IsDespawnEligable | rt | rsf-server/src/vehicle/owner.rs:55 | ok-rt |
| HotAirBalloon.SetupOwner | rt |  | unported |
| IMissionProvider.HasPlayerRecentlyCompletedMission | DTO.UtcNow |  | unported |
| IOEntity.IOStateChanged | rt | rsf-io/src/base.rs:154 | FIXED: io::clock realtime (was SimTime's, a step ahead in lockstep) |
| IOEntity.IsFlickering | rt | rsf-io/src/base.rs:12 | FIXED: io::clock realtime (was SimTime's, a step ahead in lockstep) |
| IOEntity.ProcessQueue | rt,rtD | rsf-io/src/base.rs:255 | FIXED: io::clock realtime on vanilla's Time.time (was SimTime's, a step ahead in lockstep) |
| IOEntity.ShouldUpdateOutputs | rt | rsf-io/src/base.rs:214 | FIXED: io::clock realtime (was SimTime's, a step ahead in lockstep) |
| IndustrialConveyor.RunConveyor | sw.Elapsed | rsf-io/src/conveyor.rs:133 | budget: strict-mode stop never fires in det; ours has none |
| InvokeHandlerBase.DoTick | sw.Elapsed | rsf-server/src/entity/invoke_tick.rs:57 | log: profiling/timing only |
| InvokeHandlerUnscaledTime.GetTime | unscaled |  | unported |
| ItemCrafter.Load | rt | rsf-server/src/persist/player_disk.rs:189 | FIXED: end times on SimTime while Save subtracted realtime (remainingTime off by the skew, 3600 s in lockstep) |
| ItemCrafter.Save | rt | rsf-server/src/persist/player_disk.rs:156 | ok-rt (Load/ServerUpdate now on the same clock) |
| ItemCrafter.ServerUpdate | rt | rsf-server/src/craft/update.rs:45 | FIXED: realtime (was SimTime) |
| ItemManager.Initialize | sw.Elapsed | rsf-server/src/item/graph/manager.rs:23 | log: profiling/timing only |
| LargeShredder.OnEntityEnteredTrigger | rt |  | unported |
| LargeShredder.ServerUpdate | rt | rsf-server/src/deployable/small/misc_port.rs:45 | ok-rt |
| LeanTester.timeoutCheck | rt |  | unported |
| LiquidContainer.UpdateOutputs | rt | rsf-io/src/liquid.rs:261 | FIXED: io::clock realtime (was SimTime's, a step ahead in lockstep) |
| LiquidWeapon.OnCooldown | rt |  | unported |
| LiquidWeapon.StartCooldown | rt |  | unported |
| LoadBalancer.LateUpdate | sw.Elapsed |  | unported |
| LocalClan..ctor | rts= |  | wall: not rewritten (Rust.Clans.Local) |
| LocalClan.RefreshIfStale | rts,rts= | rsf-server/src/clans/backend.rs:163 | wall: not rewritten (Rust.Clans.Local) |
| LocalClan.SendChatMessage | DTO.UtcNow |  | wall: not rewritten (Rust.Clans.Local) |
| MagnetCrane.PlayerServerInput | rt | rsf-vehicle/src/crane_input.rs:13 | ok-rt (crane env real_time) |
| MagnetCrane.ServerInit | rt | rsf-server/src/vehicle/crane_params.rs:20 | ok-rt |
| MagnetCrane.VehicleFixedUpdate | rt | rsf-vehicle/src/crane_port.rs:155 | ok-rt |
| MarketTerminal.GetDeliveryEligibleVendingMachines | rts,rts= |  | unported |
| MenuDiskData.AddRecentServer | Epoch |  | unported |
| MenuTip.Update | rt |  | unported |
| MissionObjective_HurtMissionEntity.DoServerThink | rts,rts= |  | unported |
| MissionObjective_KillEntity.DoServerThink | rts,rts= |  | unported |
| MissionObjective_MountMissionEntity.DoServerThink | rts,rts= |  | unported |
| MixingTable.StartMixing | rt |  | unported |
| MixingTable.TickMix | rt |  | unported |
| ModularCar.ServerInit | rt | rsf-vehicle/src/ground.rs:166 | ok-rt |
| ModularCarCodeLock.TryOpenWithCode | rt |  | unported |
| MonumentNavMesh.FinishBuildingNavmesh | sw.Elapsed |  | unported |
| MonumentNavMesh.UpdateNavMeshAsync | rt |  | unported |
| MountedWeapon.SV_ReceiveClientAim | rt |  | unported |
| MountedWeapon.ServerInit | rt | rsf-server/src/vehicle/mounted_weapon.rs:45 | ok-rt |
| MountedWeapon.UpdateClient | rt | rsf-server/src/vehicle/mounted_weapon.rs:98 | ok-rt |
| NPCPlayer.GetNetworkTime | rt | rsf-npc/src/npc_player.rs:278 | ok-rt |
| NPCPlayer.TickMovement | rt | rsf-npc/src/npc_player.rs:190 | ok-rt |
| NPCVendingMachine.Refill | rt | rsf-deploy/src/vending/npc.rs:193 | ok-rt |
| NavMeshTools.CollectSourcesAsync | rt |  | unported |
| Network.BaseNetwork.Cycle | UtcNow,sw.Elapsed |  | wall: not rewritten (Facepunch.Network) |
| Network.BaseNetwork.RunSimulatedLatencyRead | sw.Elapsed,sw.GetTimestamp |  | wall: not rewritten (Facepunch.Network) |
| Network.Connection.GetSecondsConnected | TimeEx.rt |  | wall: not rewritten (Assembly-CSharp,Facepunch.Network,Facepunch.Steamworks.Posix) |
| Network.Connection.RecordPacket | sw.Elapsed |  | wall: not rewritten (Assembly-CSharp,Facepunch.Network,Facepunch.Steamworks.Posix) |
| Network.Connection.StopRecording | sw.Elapsed |  | wall: not rewritten (Assembly-CSharp,Facepunch.Network,Facepunch.Steamworks.Posix) |
| Network.Connection.get_RecordTimeElapsed | sw.Elapsed |  | wall: not rewritten (Assembly-CSharp,Facepunch.Network,Facepunch.Steamworks.Posix) |
| Network.NetPacketCapture..ctor | sw.GetTimestamp |  | wall: not rewritten (Facepunch.Network) |
| Network.NetPacketCapture.DefaultPath | Now |  | wall: not rewritten (Facepunch.Network) |
| Network.NetPacketCapture.Tick | sw.GetTimestamp |  | wall: not rewritten (Facepunch.Network) |
| Network.NetProfileSession..ctor | UtcNow,sw.GetTimestamp |  | wall: not rewritten (Facepunch.Network) |
| Network.NetProfileSession.get_NowSeconds | sw.GetTimestamp |  | wall: not rewritten (Facepunch.Network) |
| Network.NetProfileSnapshot.DefaultPath | Now |  | wall: not rewritten (Facepunch.Network) |
| Network.NetWrite.SendImmediate | UtcNow |  | wall: not rewritten (Facepunch.Network) |
| Network.Relay.RustRelay.AddRelayHeaders | UtcNow |  | wall: not rewritten (Facepunch.Network) |
| Network.Relay.RustRelay.GetStatusReport | UtcNow |  | wall: not rewritten (Facepunch.Network) |
| Network.Relay.RustRelay.SendThread | UtcNow |  | wall: not rewritten (Facepunch.Network) |
| Network.Relay.RustRelay.TryReconnect | UtcNow |  | wall: not rewritten (Facepunch.Network) |
| Network.Server.OnNewConnection | TimeEx.rt | rsf-server/src/conn/handshake.rs:19 | wall: Facepunch.Network, not rewritten |
| Network.TimeAverageValueData.Calculate | TimeEx.rt | rsf-server/src/entity/time_average.rs:13 | wall: not rewritten (Facepunch.Network) |
| Network.TimeEx.get_currentTimestamp | DTO.UtcNow |  | wall: not rewritten (Facepunch.Network) |
| Network.TimeEx.get_realtimeSinceStartup | sw.Elapsed |  | wall: not rewritten (Facepunch.Network) |
| NexusClanWrapper..ctor | rts= |  | unported |
| NexusClanWrapper.RefreshIfStale | rts,rts= |  | unported |
| NexusClanWrapper.SendChatMessage | DTO.UtcNow |  | unported |
| NexusDB.SeenJournaled | DTO.UtcNow |  | unported |
| NexusFerry.Initialize | DTO.UtcNow,rts= |  | unported |
| NexusFerry.ServerInit | rts= |  | unported |
| NexusFerry.UpdateNextScheduleIndex | rts |  | unported |
| NexusServer..cctor | rts= |  | unported |
| NexusServer.AddZonePlayerManifest | rts= |  | unported |
| NexusServer.CallRpcImpl | rtu= |  | unported |
| NexusServer.CheckForRpcTimeouts | rts,rts=,rtu |  | unported |
| NexusServer.RebuildPlayerManifestIfDirty | rts= |  | unported |
| NexusServer.RefreshCompanionVariables | rts,rts= |  | unported |
| NexusServer.RefreshZoneStatus | rts,rts= |  | unported |
| NexusServer.RemoveInvalidPlayerManifests | rts |  | unported |
| NexusServer.TransferEntityImpl | DTO.UtcNow |  | unported |
| NexusServer.TryGetZoneStatus | rts= |  | unported |
| NexusServer.UpdatePlayerManifest | rts,rts= |  | unported |
| NexusServer.get_NeedTransferFlush | DTO.UtcNow |  | unported |
| NexusServer.get_NeedsJournalFlush | DTO.UtcNow |  | unported |
| ObjectWorkQueue.RunQueue | sw.Elapsed | rsf-server/src/io/industrial/mod.rs:38 | budget: fix-detqueues |
| ObjectWorkQueue.TryShrink | Now |  | unported |
| PatrolHelicopter.Update | rt | rsf-server/src/events/heli/frame.rs:81 | ok-rt |
| PatrolHelicopterAI.Awake | rt | rsf-server/src/events/heli/mod.rs:214 | ok-rt |
| PatrolHelicopterAI.CanStrafe | rt | rsf-server/src/events/heli/targets.rs:82 | ok-rt |
| PatrolHelicopterAI.CanUseNapalm | rt | rsf-server/src/events/heli/targets.rs:92 | ok-rt |
| PatrolHelicopterAI.DangerZone..ctor | rt |  | unported |
| PatrolHelicopterAI.DangerZone.IsStale | rt |  | unported |
| PatrolHelicopterAI.DangerZone.set_Score | rt |  | unported |
| PatrolHelicopterAI.FireRocket | rt | rsf-server/src/events/heli/strafe.rs:210 | ok-rt |
| PatrolHelicopterAI.GetTime | rt | rsf-server/src/events/heli/states.rs:46 | ok-rt |
| PatrolHelicopterAI.InitializeAI | rt | rsf-server/src/events/heli/init_port.rs:7 | ok-rt |
| PatrolHelicopterAI.OrbitInit | rt | rsf-server/src/events/heli/states.rs:204 | ok-rt |
| PatrolHelicopterAI.OrbitUpdate | rt | rsf-server/src/events/heli/states.rs:223 | ok-rt |
| PatrolHelicopterAI.StartSpinout | rt | rsf-server/src/events/heli/death.rs:55 | ok-rt |
| PatrolHelicopterAI.StartStrafe | rt | rsf-server/src/events/heli/strafe.rs:38 | ok-rt |
| PatrolHelicopterAI.State_Death_Think | rt | rsf-server/src/events/heli/death.rs:70 | ok-rt |
| PatrolHelicopterAI.State_OrbitStrafe_Enter | rt | rsf-server/src/events/heli/strafe.rs:139 | ok-rt |
| PatrolHelicopterAI.State_OrbitStrafe_Leave | rt | rsf-server/src/events/heli/strafe.rs:199 | ok-rt |
| PatrolHelicopterAI.State_OrbitStrafe_Think | rt | rsf-server/src/events/heli/strafe.rs:164 | ok-rt (rocket_ready) |
| PatrolHelicopterAI.State_Patrol_Think | rt | rsf-server/src/events/heli/states.rs:142 | ok-rt |
| PatrolHelicopterAI.State_Strafe_Leave | rt | rsf-server/src/events/heli/strafe.rs:61 | ok-rt |
| PatrolHelicopterAI.State_Strafe_Think | rt | rsf-server/src/events/heli/strafe.rs:98 | ok-rt (rocket_ready) |
| PatrolHelicopterAI.TryStrafePlayer | rt |  | unported |
| PatrolHelicopterAI.Update | rt | rsf-server/src/events/heli/frame.rs:44 | ok-rt |
| PatrolHelicopterAI.UpdateTargetLineOfSightTime | rt | rsf-server/src/events/heli/targets.rs:108 | ok-rt |
| PatrolHelicopterAI.UpdateTargetList | rt | rsf-server/src/events/heli/targets.rs:162 | ok-rt |
| PatrolHelicopterAI.targetinfo..ctor | rt |  | unported |
| PatrolHelicopterAI.targetinfo.TimeSinceSeen | rt |  | unported |
| PerformanceMetrics.AddCPUTimeStopwatch | sw.Elapsed |  | unported |
| PerformanceMetrics.AddStopwatch | sw.Elapsed |  | unported |
| PersistentObjectWorkQueue.RunList | sw.Elapsed | rsf-io/src/workq.rs:75 | budget: fix-detqueues |
| PersistentObjectWorkQueueListBacked.RunList | sw.Elapsed |  | unported |
| PhoneController.SaveVoicemail | Now |  | unported |
| PlacementTest.Update | rt |  | unported |
| PlayerBelt.DropActive | UtcNow | rsf-server/src/combat/death.rs:18 | n/a: DroppedTime only feeds EventRecord analytics |
| PlayerBoat.OnNoPlayersAboard | rt |  | unported |
| PlayerBoatLock.TryOpenWithCode | rt |  | unported |
| PlayerHelicopter.ServerInit | rt | rsf-server/src/vehicle/update.rs:75 | ok-rt (engine/init.rs real_time; OnFlagsChanged's Time.time as vanilla) |
| PlayerInventory.IsBirthday | Now | rsf-server/src/entity/player_inv_find.rs:54 | unwired (no caller); det date 2026-01-01 → false, as ours never sets it |
| PlayerInventory.ItemCmd | UtcNow | rsf-server/src/entity/rpc_item_cmd.rs:16 | n/a: DroppedTime (EventRecord) |
| PlayerNetworkingProfiler.Serialize | UtcNow |  | unported |
| PlayerStateManager.OnPlayerStateLoaded | TimeEx.ts | rsf-server/src/users/player_state_port.rs:202 | rel (now_timestamp from caller) |
| PowergridStageChangeWorkQueue.RunList | sw.Elapsed | rsf-server/src/io/grid_queue.rs:49 | budget: fix-detqueues |
| PrefabPoolWarmup.Run | sw.Elapsed |  | unported |
| RFTimedExplosive.Pickup | rt |  | unported |
| RFTimedExplosive.PickupTimer | rt |  | unported |
| RaidWindow.IsWindowOpenNow | Now |  | unported |
| RaidWindow.NextChangeUnixUtc | Now |  | unported |
| RaidWindow.SecondsUntilNextChange | Now |  | unported |
| RealTimeSince.ToString | rt |  | n/a: a source itself (Facepunch.Unity, which DetClock rewrites) |
| RealTimeSince.op_Implicit | rt |  | n/a: a source itself (Facepunch.Unity, which DetClock rewrites) |
| RealTimeSinceEx.ToString | TimeEx.rt |  | unported |
| RealTimeSinceEx.op_Implicit | TimeEx.rt |  | unported |
| RealTimeUntil.ToString | rt |  | n/a: a source itself (Facepunch.Unity, which DetClock rewrites) |
| RealTimeUntil.op_Implicit | rt |  | n/a: a source itself (Facepunch.Unity, which DetClock rewrites) |
| ReclaimManager.TickEntries | rt |  | unported |
| RelationshipManager.CleanupOldContacts | rt | rsf-server/src/notify/relationship_port.rs:190 | ok-rt |
| RelationshipManager.CreateTeam | rt | rsf-server/src/teams/mod.rs:107 | ok-rt |
| RelationshipManager.PlayerRelationshipInfo.FromProto | rt |  | unported |
| RelationshipManager.PlayerRelationshipInfo.ToProto | rt | rsf-server/src/notify/contacts.rs:47 | ok-rt |
| RelationshipManager.PlayerTeam.get_teamLifetime | rt |  | unported |
| RelationshipManager.SetRelationship | rt | rsf-server/src/notify/contacts_seen.rs:149 | ok-rt |
| RelationshipManager.SetSeen | rt | rsf-server/src/notify/contacts.rs:166 | ok-rt |
| RelationshipManager.UpdateAcquaintancesFor | rt | rsf-server/src/notify/contacts_seen.rs:99 | ok-rt (callers pass realtime) |
| RentableShop.get_CurrentTime | UtcNow |  | unported |
| RepairBench.ChangeSkin | rt | rsf-server/src/deployable/farm/bench.rs:213 | unported (skins) |
| ResearchTable.DoResearch | rt | rsf-server/src/deployable/farm/bench.rs:148 | unported field (researchFinishedTime; saves_port unwired) |
| ResearchTable.Load | rt | rsf-server/src/deployable/small/saves_port.rs:185 | unwired (saves_port) |
| ResourceContainer.StartLootingContainer | rt |  | unported |
| ResourceContainer.get_accessedSecondsAgo | rt |  | unported |
| RoomOcclusionDelivery.RebuildAll | rt |  | unported |
| RoomOcclusionManager.Cycle | sw.Elapsed |  | log: profiling/timing only |
| RoomOcclusionManager.OnPortalOpened | sw.Elapsed | rsf-deploy/src/doors/lifecycle.rs:173 | log: profiling/timing only |
| Rust.Ai.CoverPointVolume.ExecuteUpdate | rt |  | unported |
| Rust.Ai.CoverPointVolume.GenerateCoverPoints | rt |  | unported |
| Rust.Ai.Gen2.LivestockProfiler.Scope..ctor | sw.GetTimestamp |  | unported |
| Rust.Ai.Gen2.LivestockProfiler.Scope.Dispose | sw.GetTimestamp |  | unported |
| Rust.Ai.Gen2.Nav.BackgroundTileBuilder.OnNavmeshSaveGateLifted | sw.GetTimestamp | rsf-nav/src/build/builder.rs:70 | log: profiling/timing only |
| Rust.Ai.Gen2.Nav.BackgroundTileBuilder.ReportSaveGateCatchUpIfDrained | sw.GetTimestamp | rsf-nav/src/build/builder.rs:89 | log: profiling/timing only |
| Rust.Ai.Gen2.Nav.BackgroundTileBuilder.TickOnMainThread | sw.Elapsed | rsf-server/src/npc/navbuild/queue.rs:221 | budget: fix-detqueues (navtiles sync) |
| Rust.Ai.Gen2.Nav.BakeStats.BuildReport | rtD |  | unported |
| Rust.Ai.Gen2.Nav.BakeStats.Reset | rtD |  | unported |
| Rust.Ai.Gen2.Nav.BakeStats.Timestamp | sw.GetTimestamp |  | unported |
| Rust.Ai.Gen2.Nav.RustNavDoorGates.ApplyDoors | sw.GetTimestamp | rsf-server/src/npc/navbuild/doorapply.rs:32 | log: profiling/timing only |
| Rust.Ai.Gen2.Nav.RustNavDoorGates.ApplyGroupToNavmesh | sw.GetTimestamp |  | unported |
| Rust.Ai.Gen2.Nav.RustNavDoorGates.SetDoorObbFlags | sw.GetTimestamp |  | unported |
| Rust.Ai.Gen2.Nav.RustNavmesh..ctor | rtD |  | unported |
| Rust.Ai.Gen2.Nav.RustNavmesh.BeginSave | sw.GetTimestamp | rsf-nav/src/managed/flight.rs:91 | log: profiling/timing only |
| Rust.Ai.Gen2.Nav.RustNavmesh.Load | sw.GetTimestamp |  | unported |
| Rust.Ai.Gen2.Nav.RustNavmesh.MarkTileAsBuilt | rtD | rsf-nav/src/managed/mod.rs:93 | ok-rt |
| Rust.Ai.Gen2.Nav.RustNavmeshSaveJob.RunOnSaveThread | sw.GetTimestamp |  | unported |
| Rust.Ai.Gen2.Nav.RustNavmeshSaveJob.TryAppendDelta | sw.GetTimestamp |  | unported |
| Rust.Ai.Gen2.NavStressStats.FrameEnd | sw.Elapsed |  | unported |
| Rust.Ai.Gen2.NavStressStats.PathQueryEnd | sw.Elapsed |  | unported |
| Rust.Ai.Gen2.NpcGrenade.ServerInit | rtD |  | unported |
| Rust.Ai.Gen2.NpcGrenade.Update | rtD |  | unported |
| Rust.Ai.Memory.AddDanger | rt |  | unported |
| Rust.Ai.Memory.Forget | rt |  | unported |
| Rust.Ai.Memory.Update | rt |  | unported |
| Rust.Ai.SimpleAIMemory.Forget | rt | rsf-npc/src/sense_memory.rs:82 | ok-rt (callers pass npc host rt) |
| Rust.Ai.SimpleAIMemory.SetKnown | rt | rsf-npc/src/sense_memory.rs:35 | ok-rt (callers pass npc host rt) |
| RustRelayFakePlayer.Ensure | TimeEx.rt |  | unported |
| SatelliteControlComputer.GenerateSatellites | rt |  | unported |
| SatelliteControlComputer.TargetingSearchRoutine | sw.Elapsed |  | unported |
| SaveRestore.ClearMapEntities | sw.Elapsed | rsf-server/src/physics/map_entities.rs:30 | log: profiling/timing only |
| SaveRestore.GetSaveCache | sw.Elapsed |  | unported |
| SaveRestore.InitializeEntityConditionals | sw.Elapsed | rsf-server/src/building/skin/mod.rs:165 | log: profiling/timing only |
| SaveRestore.InitializeEntityLinks | sw.Elapsed | rsf-server/src/stability/mod.rs:72 | log: profiling/timing only |
| SaveRestore.InitializeEntitySupports | sw.Elapsed | rsf-server/src/stability/mod.rs:75 | log: profiling/timing only |
| SaveRestore.Load | UtcNow,sw.Elapsed | rsf-server/src/children/restored.rs:24 | ok-rt |
| SaveRestore.Save | sw.Elapsed | rsf-server/src/persist/mod.rs:139 | log: profiling/timing only |
| SaveRestore.SaveRegularly | rts,rts= | rsf-server/src/persist/mod.rs:167 | ok-rt |
| SaveRestore.WarmUpEntityCaches | sw.Elapsed | rsf-server/src/livestock/save_pose.rs:30 | log: profiling/timing only |
| SeekingServerProjectile.UpdateTarget | rt |  | unported |
| ServerConsole.UpdateStatus | rt |  | unported |
| ServerConsole.get_currentGameTime | Now |  | unported |
| ServerFileRequestQueue.ConnectionState.LeavePool | rtD |  | unported |
| ServerFileRequestQueue.RefillBudget | rtD |  | unported |
| ServerMgr.Initialize | UtcNow |  | unported |
| ServerMgr.OnRPCMessage | sw.Elapsed | rsf-server/src/rpc_router.rs:20 | log: profiling/timing only |
| ServerMgr.RecheckPremiumStatus | rtD |  | unported |
| ServerMgr.Update | sw.Elapsed | rsf-server/src/entity/life_story.rs:172 | log: profiling/timing only |
| ServerMgr.UpdateServerInformation | rt |  | unported |
| ServerOcclusion.GenerateOcclusionGrid | sw.Elapsed |  | unported |
| ServerOcclusion.ReadGridFromFile | sw.Elapsed | rsf-server/src/occlusion/grid.rs:48 | log: profiling/timing only |
| ServerPerformance.DoReport | Now |  | unported |
| ServerPerformance.Start | Now |  | unported |
| ServerProfiler..cctor | rtu= |  | unported |
| ServerProfiler.ExportRecording | rtu= |  | unported |
| ServerProfiler.OnFrameEnd | rtu |  | unported |
| ServerProfiler.ResetExportInterval | rtu= |  | unported |
| ServerProfiler.SlowScopeRecorder..ctor | Now |  | unported |
| ServerProfiler.SlowScopeRecorder.System.IDisposable.Dispose | Now |  | wall: not rewritten (mscorlib) |
| ServerUsers.BanListString | Epoch | rsf-server/src/users/mod.rs:156 | ok-ep (callers pass users::now) |
| ServerUsers.User.get_IsExpired | Epoch | rsf-server/src/users/mod.rs:47 | ok-ep (callers pass users::now) |
| Shield.ShieldBlockTick | rt |  | unported |
| SimpleShark.AttackState.State_Think | rt |  | unported |
| SimpleShark.CanAttack | rt | rsf-ai/src/animal/shark.rs:109 | ok-rt |
| SimpleShark.DoAttack | rt | rsf-ai/src/animal/shark_states.rs:54 | ok-rt |
| SimpleShark.IsStartled | rt | rsf-ai/src/animal/shark.rs:119 | ok-rt |
| SimpleShark.OnAttacked | rt | rsf-ai/src/animal/shark.rs:162 | ok-rt |
| SimpleShark.SimpleState.State_Enter | rt |  | unported |
| SimpleShark.SimpleState.TimeInState | rt |  | unported |
| SimpleShark.Startle | rt | rsf-ai/src/animal/shark.rs:114 | ok-rt |
| SimpleShark.TimeSinceAttacked | rt | rsf-ai/src/animal/shark.rs:124 | ok-rt |
| SimpleShark.UpdateTarget | rt | rsf-ai/src/animal/shark.rs:177 | ok-rt |
| SleepingBag.GetUnlockSeconds | rt | rsf-server/src/base/bag.rs:93 | ok-rt (bag.rs now = realtime) |
| SleepingBag.SetBagTimer | rt | rsf-server/src/base/bag.rs:122 | ok-rt |
| SleepingBag.SpawnPlayer | rt | rsf-server/src/base/respawn.rs:87 | ok-rt |
| SleepingBag.ValidForPlayer | rt | rsf-server/src/base/bag.rs:107 | ok-rt |
| SleepingBag.get_unlockSeconds | rt |  | unported |
| SlidingProgressDoor.ServerUpdate | rt | rsf-io/src/kinetic.rs:139 | FIXED: io::clock realtime (was SimTime's, a step ahead in lockstep) |
| SmartAlarm.IOStateChanged | rt | rsf-io/src/device/sensors.rs:27 | n/a: the realtime read is the Companion notification (unported) |
| SpinUpWeapon.Server_SetSpinButton | rt | rsf-server/src/autoturret/spin.rs:107 | ok-rt |
| SpinUpWeapon.WarmupTick | rt | rsf-server/src/autoturret/spin.rs:47 | ok-rt |
| SprayCanSpray.OnDeployed | Now |  | unported |
| StashContainer.SetHidden | rt | rsf-server/src/deployable/small/sail_stash_port.rs:76 | ok-rt |
| Steamworks.Epoch.get_Current | UtcNow |  | wall: not rewritten (Facepunch.Steamworks.Posix) |
| Steamworks.InventoryItem.get_Acquired | UtcNow |  | wall: not rewritten (Facepunch.Steamworks.Posix) |
| Steamworks.ServerList.Base.RunQueryAsync | sw.Elapsed |  | wall: not rewritten (Facepunch.Steamworks.Posix) |
| Steamworks.SteamInventory.WaitForDefinitions | sw.Elapsed |  | wall: not rewritten (Assembly-CSharp,Facepunch.Steamworks.Posix,Rust.Platform.Steam) |
| Steamworks.SteamUser.GetAuthSessionTicketAsync | sw.Elapsed |  | wall: not rewritten (Facepunch.Steamworks.Posix) |
| Steamworks.SteamUser.GetAuthTicketForWebApiAsync | sw.Elapsed |  | wall: not rewritten (Facepunch.Steamworks.Posix) |
| StorageMonitor.FillEntityPayload | DTO.UtcNow |  | unported |
| StorageMonitor.UpdateHasPower | TimeEx.rt |  | unported |
| SurveyCharge.Explode | rt | rsf-deploy/src/quarry/survey.rs:8 | ok-rt |
| SynchronizedClock.get_CurrentTime | rt |  | unported |
| System.DateTime.get_Now | UtcNow |  | wall: not rewritten (mscorlib) |
| System.DateTime.get_Today | Now |  | wall: not rewritten (mscorlib) |
| System.DateTimeFormat.FormatCustomizedTimeZone | Now |  | wall: not rewritten (mscorlib) |
| System.DateTimeOffset.get_Now | Now |  | wall: not rewritten (mscorlib) |
| System.DateTimeOffset.get_UtcNow | UtcNow |  | wall: not rewritten (mscorlib) |
| System.DateTimeParse.AdjustTimeZoneToLocal | Now |  | wall: not rewritten (mscorlib) |
| System.DateTimeParse.GetDateTimeNow | Now,UtcNow |  | wall: not rewritten (mscorlib) |
| System.Reflection.Emit.AssemblyBuilder.create_assembly_version | Now |  | wall: not rewritten (mscorlib) |
| System.Runtime.Remoting.Lifetime.Lease..ctor | UtcNow |  | wall: not rewritten (mscorlib) |
| System.Runtime.Remoting.Lifetime.Lease.Renew | UtcNow |  | wall: not rewritten (mscorlib) |
| System.Runtime.Remoting.Lifetime.Lease.get_CurrentLeaseTime | UtcNow |  | wall: not rewritten (mscorlib) |
| System.Runtime.Remoting.Lifetime.Lease.set_InitialLeaseTime | UtcNow |  | wall: not rewritten (mscorlib) |
| System.TimeZoneInfo..ctor | UtcNow |  | wall: not rewritten (mscorlib) |
| System.TimeZoneInfo.CreateLocalUnity | UtcNow |  | wall: not rewritten (mscorlib) |
| TOD_Time.Awake | Now |  | wall: not rewritten (Assembly-CSharp-firstpass) |
| Terminal.ConsoleInput.ExpireEscapeSequence | sw.Ms |  | unported |
| Terminal.ConsoleWindow.GetSize | sw.GetTimestamp |  | unported |
| ThreadUtil.IterateBudgetUnbuffered | sw.Elapsed |  | unported |
| TimerSwitch.AdvanceTime | rt | rsf-io/src/switches.rs:177 | FIXED: io::clock realtime (was SimTime's, a step ahead in lockstep) |
| TimerSwitch.StartTimer | rt | rsf-io/src/switches.rs:192 | FIXED: io::clock realtime (was SimTime's, a step ahead in lockstep) |
| Timing.End | sw.Elapsed |  | unported |
| TinCanAlarm.OnObjectAdded | rt | rsf-server/src/deployable/small/entities_port.rs:50 | ok-rt |
| TreeEntity.DoBirds | rt | rsf-server/src/gather/tree.rs:153 | ok-rt |
| TreeManager.SendPendingTrees | sw.Elapsed | rsf-server/src/entity/trees.rs:204 | budget: fix-detqueues (unbudgeted) |
| TreeManager.SendSnapshot | sw.Elapsed |  | unported |
| TreeManager.StartTreesBatch | sw.Elapsed |  | unported |
| UnityEngine.DebugEx.StartTiming | rt |  | unported |
| UnityEngine.DebugEx.StopTiming | rt |  | unported |
| UnityEngine.Networking.PlayerConnection.PlayerConnection.BlockUntilRecvMsg | Now |  | wall: not rewritten (UnityEngine.CoreModule) |
| UnityEngine.Rendering.PostProcessing.GrainRenderer.Render | rt |  | unported |
| UnityEngine.SystemClock.get_now | Now |  | wall: not rewritten (UnityEngine.CoreModule) |
| UnityEngine.UnitySynchronizationContext.ExecutePendingTasks | sw.Ms |  | wall: not rewritten (UnityEngine.CoreModule) |
| UnityEngine.WaitForSecondsRealtime.get_keepWaiting | rt |  | wall: not rewritten (UnityEngine.CoreModule) |
| UnityEngine.WaitForSecondsRealtimeEx.get_keepWaiting | rt |  | n/a: a source itself (Facepunch.Unity, which DetClock rewrites) |
| UnityEngine.WaitUntil.GetTime | rtD |  | wall: not rewritten (UnityEngine.CoreModule) |
| UnityEngine.WaitWhile.GetTime | rtD |  | wall: not rewritten (UnityEngine.CoreModule) |
| UserPersistance.SetPlayerInfo | Epoch |  | unported |
| VDDraw.GetNewLogFilePath | Now |  | unported |
| VDDraw.StopRecording | sw.Ms |  | unported |
| VendingMachine.AddPurchaseHistory | Epoch | rsf-deploy/src/vending/transaction.rs:136 | ok-ep (vending env epoch = epoch_now) |
| VendingMachine.GetBestSoldItems | Epoch | rsf-deploy/src/vending/history.rs:46 | ok-ep (vending_admin passes epoch_now) |
| VendingMachine.GetMostRevenueGeneratingItems | Epoch | rsf-deploy/src/vending/history.rs:60 | ok-ep (vending_admin passes epoch_now) |
| VendingMachine.GetPeakSaleHourTimestamp | Epoch | rsf-deploy/src/vending/history.rs:75 | ok-ep (vending_admin passes epoch_now) |
| VendingMachine.GetRecentPurchases | Epoch | rsf-deploy/src/vending/history.rs:41 | ok-ep (vending_admin passes epoch_now) |
| WaterSystem.UpdateOceanSimulation | rt | rsf-server/src/world/water_system_port.rs:108 | ok-rt |
| WipeTimer.GetTimeSpanUntilWipe | DTO.UtcNow |  | unported |
| WipeTimer.GetWipeTime | Epoch |  | unported |
| WipeTimer.PrintWipe | DTO.UtcNow |  | unported |
| World.Spawn | sw.Elapsed |  | unported |
| World.SpawnPrefab | sw.Elapsed |  | unported |
| WorldItem.Pickup | rt | rsf-server/src/loot/pickup.rs:171 | unported branch (pickupInWorldDelay) |
| WorldItem.PickupTimer | rt |  | unported |
