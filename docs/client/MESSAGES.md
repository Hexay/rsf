# Client-bound messages

Generated: `cargo run --profile sim -p rsf-client --no-default-features --bin msgcensus`. Do not edit;
change `crates/rsf-client/src/bin/msgcensus.rs`. The state these decode into: crates/rsf-client/README.md.

## Census

`rsre xref <build> clientrpcs --json > data/client-rpc/<build>/clientrpcs.json` reads the server DLLs: every
call of a `BaseEntity.ClientRPC` overload, its RPC name (the string given to the `RpcTarget` factory before
it) and its argument layout (the `NetWrite` calls of that overload). rsf-client embeds the file
(`msg::census`). Seen = client-bound messages in the local captures (`out/tap/*/tap.jsonl`, docs/net/TAP.md).

## Layouts

Arguments follow the entity id and name id raw, little-endian, in order. `str` = `u32` byte length + UTF-8;
`bytes` = raw bytes with no length (the length is an earlier argument, or the rest of the packet);
`id` = `u64` (entity, item or container); `player` = `u64` userid; `list<T>` = `i32` count + items;
`proto:T` = one protobuf message written bare, so always last. A name sent with several layouts lists each.

Decoded: `typed` = an event of `msg::Event` with named fields, read strictly (wrong length or trailing
bytes is an error); `layout` = read strictly by the census layout into `Event::Rpc`, fields unnamed.
The writer column is one server method that sends it (`+n` more in the census).

## Gate

`task client:gate` check `msg` (tools/client-gate.sh `check_msg`, ratchet data/client-gate/msg.toml) runs
rsf-client's `msg_*` tests: every capture through the decoders with zero errors, typed fraction by message
count, client-sent builders byte-equal to captured client packets, and the decoders against rsf-server's
writers in-process (tests/msg_server.rs). Open names by capture frequency: `task client:queue`, lane M.

## Totals

Server build 26139947: 326 RPC names (336 name × layout rows, 2 layouts under a run-time name), 137 typed.
Captures (7): 25675327, 25675327-realclient, 26139947, m2-spectator, m2-vanilla, rand-test-26139947, w5-vanilla.
5507 RPC messages of 36 names: 5507 typed (100.0 %), 0 by layout, 0 unknown, 0 errors. 36 of the 36 names seen are typed.

## Message types

Client-bound, by `Message.Type`; all decode in rsf-net (`capcheck`).

| Type | Seen | Undecodable |
|---|---:|---:|
| EntityPosition | 243288 | 0 |
| Entities | 106969 | 0 |
| RPCMessage | 5507 | 0 |
| GroupEnter | 4859 | 0 |
| GroupChange | 3351 | 0 |
| EntityFlags | 2125 | 0 |
| Effect | 1428 | 0 |
| PackedSyncVar | 915 | 0 |
| GroupDestroy | 882 | 0 |
| GroupLeave | 882 | 0 |
| EntityDestroy | 522 | 0 |
| ConsoleCommand | 40 | 0 |
| World | 24 | 0 |
| ConsoleReplicatedVars | 18 | 0 |
| RequestUserInformation | 6 | 0 |
| Approved | 5 | 0 |
| ConsoleMessage | 1 | 0 |
| DisconnectReason | 1 | 0 |

## Console commands

Run on the client by the server (`msg::console`); typed = a `ConsoleEvent` other than `Other`.

| Command | Seen | Decoded |
|---|---:|---|
| note.inv | 32 | typed |
| note.craft_add | 2 | typed |
| note.craft_done | 2 | typed |
| note.craft_start | 2 | typed |
| debug.setcreative_ui | 1 | split |
| debug.setinvis_ui | 1 | split |
| baseplayer.showserverrestartwarning | 0 | typed |
| chat.add | 0 | typed |
| chat.add2 | 0 | typed |
| gametip.showtoast_translated | 0 | typed |
| note.craft_fasttracked | 0 | typed |

## Client-sent

`msg::send`: `Call` (server-bound RPCs, by handler) and `Command` (console). Seen = sent by the captured clients; every seen one a builder covers is rebuilt byte-equal (tests/msg_send.rs).

| Handler | Id | Seen |
|---|---:|---:|
| PlayerInventory.MoveItem | 3041092525 | 1 |
| PlayerInventory.ItemCmd | 3482449460 | 0 |
| WorldItem.Pickup | 2778075470 | 5 |
| StorageContainer.RPC_OpenLoot | 331989034 | 0 |
| BasePlayer.RPC_LootPlayer | 3692395068 | 0 |
| LootableCorpse.RPC_LootCorpse | 2278459738 | 0 |
| Door.RPC_OpenDoor | 3314360565 | 0 |
| Door.RPC_CloseDoor | 3999508679 | 0 |
| Door.RPC_KnockDoor | 1487779344 | 0 |
| BasePlayer.RPC_Assist | 970468557 | 0 |
| BasePlayer.RequestRespawnInformation | 52352806 | 1 |
| BaseEntity.BroadcastSignalFromClient | 1552640099 | 37 |
| BasePlayer.OnPlayerLanded | 1998170713 | 1 |
| BasePlayer.ClientLoadingComplete | 3782818894 | 1 |
| BasePlayer.ClientKeepConnectionAlive | 935768323 | 0 |

Server-bound RPCs seen without a `Call`: 41 messages (attacks, placement, tree and marker requests: `action`, `attack`, `gather`).

| Command sent | Seen |
|---|---:|
| combatlog | 1 |
| craft.add | 2 |
| global.teleportpos | 4 |
| swaptoseat | 1 |

## RPCs

| RPC | Id | Layout | Writer | Seen | Decoded |
|---|---:|---|---|---:|---|
| CLIENT_ReceiveAimDir | 1671178114 | `(vec3)` `(vec3, bool)` | AutoTurret.SendAimDirImmediate +1 | 3277 | typed |
| UpdatedItemContainer | 1571447769 | `(UpdateItemContainer)` | PlayerInventory.SendUpdatedInventoryInternal | 732 | typed |
| CL_PlayMontageDelayed | 3725377128 | `(i32)` | Rust.Ai.Gen2.RootMotionPlayer.PlayServer | 479 | typed |
| OnModelState | 1779218792 | `(ModelState)` | BasePlayer.SendModelState | 378 | typed |
| CL_StopMontage | 520200773 | `()` | Rust.Ai.Gen2.RootMotionPlayer.StopServer | 153 | typed |
| CLIENT_CancelVendingSounds | 3920571215 | `()` | VendingMachine.ClearPendingOrder | 64 | typed |
| UpdateItem | 3559537971 | `(UpdateItem)` | WorldItem.SendItemUpdate | 64 | typed |
| Client_PlayAudioFrom | 3779275033 | `(id)` | ConnectedSpeaker.OnFlagsChanged +1 | 48 | typed |
| UpdateMetabolism | 858557799 | `(PlayerMetabolism)` | PlayerMetabolism.SendChanges +1 | 44 | typed |
| SignalFromServerEx | 2406343387 | `(i32, string, u64)` | BaseEntity.SignalBroadcast | 41 | typed |
| CLIENT_ReceiveTrees | 2644606552 | `()` `(TreeList)` | TreeManager.SendSnapshot +2 | 38 | typed |
| ForcePositionToParentOffset | 616869704 | `(vec3, id)` | BasePlayer.ServerFinalizePlayers +3 | 35 | typed |
| CLIENT_StopFillingSounds | 1937391306 | `()` | BaseLiquidVessel.StopFilling | 29 | typed |
| CL_Punch | 471191426 | `(vec3, f32)` | HeldEntity.SendPunch | 21 | typed |
| BaseTrainUpdate | 1950961424 | `(f32, f32, f32)` | TrainCar.UpdateClients | 12 | typed |
| StartLoading | 2808526587 | `()` | BasePlayer.PlayerInit +2 | 9 | typed |
| Client_SetJustAttacked | 438642430 | `()` | BaseCombatEntity.SetJustAttacked | 8 | typed |
| HotspotHit | 3363416995 | `(vec3, vec3, i32)` | TreeEntity.OnAttacked | 7 | typed |
| OnRespawnInformation | 1760224946 | `(RespawnInformation)` | BasePlayer.SendRespawnOptions | 6 | typed |
| CLIENT_ClearTeam | 3534739241 | `()` | BasePlayer.ClearTeam | 5 | typed |
| Client_RemoteCancelledGesture | 2884948651 | `()` | BasePlayer.Server_CancelGesture | 5 | typed |
| CLIENT_SetPetPrefabID | 416930135 | `(u32, u64)` `(u32, id)` | BasePlayer.SendClientPetLink +1 | 5 | typed |
| FinishLoading | 2811987493 | `()` | BasePlayer.EnterGame | 5 | typed |
| ForceViewAnglesTo | 2929370717 | `(vec3)` | BasePlayer.EnterGame +1 | 5 | typed |
| ReceiveCargoPatrolPath | 1703557393 | `(OceanPaths)` | BasePlayer.SendCargoPatrolPath | 5 | typed |
| ReceiveFogOfWarImages | 1125079051 | `([u32])` | BasePlayer.SendFogImagesToClient | 5 | typed |
| UpdateRichPresenceState | 746372041 | `(i32)` | BasePlayer.UpdateTimeCategory | 5 | typed |
| ForcePositionTo | 3278437942 | `(vec3)` | AntiHack.ValidateMoves +5 | 4 | typed |
| UpdateModifiers | 3040857031 | `(PlayerModifiers)` | PlayerModifiers.SendChangesToClient | 4 | typed |
| PlayBonusLevelSound | 3437749222 | `(i32, vec3)` | OreResourceEntity.OnAttacked | 3 | typed |
| CLIENT_EntityUpdates | 2906339164 | `(GlobalEntityCollection)` | GlobalNetworkHandler.SendGlobalEntities | 2 | typed |
| Client_OnRepairFailedResources | 801213590 | `(ItemAmountList)` | BaseCombatEntity.OnRepairFailedResources +2 | 2 | typed |
| Client_ReceiveValidMissionStates | 2105185306 | `(MissionAcceptStatesList)` | BasePlayer.Server_SendValidMissionStates | 2 | typed |
| PickupSound | 1868777234 | `()` | WorldItem.Pickup | 2 | typed |
| RPC_ReceiveQualityUpdate | 1525348910 | `(GrowableEntity)` | GrowableEntity.RPC_RequestQualityUpdate | 2 | typed |
| Client_ReceiveMarkers | 2807226359 | `(MapNoteList)` | BasePlayer.SendMarkersToClient | 1 | typed |
| ActionFailed | 1201029899 | `(u8, bool)` | CoalingTower.EndEmptyProcess +3 | 0 | layout |
| AddUI | 804751572 | `(string)` | cui.cui_test +1 | 0 | typed |
| AdminReceivedPatternFirework | 4035033078 | `(id, bytes)` | ConVar.Admin.AdminUI_RequestFireworkPattern | 0 | layout |
| AdminReceivedUGC | 3255738590 | `(u32, u32, bytes, u32, u8)` | ConVar.Admin.AdminUI_RequestUGCContent | 0 | layout |
| Attack | 2140700412 | `(vec3)` | BaseNpc.Attack +1 | 0 | layout |
| BeginHosting | 2309368220 | `()` | BaseArcadeMachine.PlayerMounted | 0 | layout |
| BikeUpdate | 3127406688 | `(f32, f32, u8, f32, f32)` | Bike.SendClientRPC | 0 | typed |
| BikeUpdateSC | 833747055 | `(f32, f32, u8, f32, f32, f32)` | Bike.SendClientRPC | 0 | typed |
| BikeUpdateSP | 476774667 | `(f32, f32, u8, f32, f32, f32)` | Bike.SendClientRPC | 0 | typed |
| CancelRPSGame | 1738879891 | `()` | BasePlayer.MonitorRPSGame | 0 | layout |
| CL_AddPredatorHuntingPlayer | 3696388598 | `(bool)` | Rust.Ai.Gen2.TigerSneakTelegraphGrowl.UpdateTarget | 0 | typed |
| CL_Attack | 2875383459 | `()` | Rust.Ai.Gen2.NpcShootingComponent.Update +1 | 0 | layout |
| CL_CancelUnlockMiniGame | 1226879656 | `(f32)` | Handcuffs.InterruptUnlockMiniGame | 0 | layout |
| CL_Died | 2548475935 | `()` | WildlifeHazard.OnDied | 0 | layout |
| CL_DrawNavmeshManifest | 2148651336 | `(bytes)` | BasePlayer.SendNavmeshManifest | 0 | layout |
| CL_DrawNavmeshTile | 4040881163 | `(i32, i32, i32, vec3, u32, bytes, u32, bytes, u32, bytes, u32, bytes)` | BasePlayer.SendNavmeshTile | 0 | layout |
| CL_EngineStartFailed | 2223776054 | `()` | DiverPropulsionVehicle.OnEngineStartFailed | 0 | typed |
| CL_Hurt | 3556097401 | `()` | WildlifeHazard.Hurt | 0 | layout |
| CL_MountingBlocked | 3524814635 | `()` | DiverPropulsionVehicle.AttemptMount | 0 | typed |
| CL_OnAttack | 2232614559 | `()` | MountedWeapon.Fire +1 | 0 | typed |
| CL_OnDryFire | 3509609269 | `(userid)` | MountedWeapon.TryFireWeapon | 0 | typed |
| CL_PlayAdditiveMontage | 358758114 | `(i32)` | Rust.Ai.Gen2.RootMotionPlayer.PlayServerAdditive | 0 | typed |
| CL_PlayBark | 1683889043 | `(i32)` | Rust.Ai.Gen2.NpcBarkComponent.PlayVoiceline | 0 | layout |
| CL_PlayerDetected | 1701122220 | `()` | TravellingVendor.StartHorn | 0 | layout |
| CL_PlayTigerSneakTelegraphGrowl | 554773898 | `()` | Rust.Ai.Gen2.TigerSneakTelegraphGrowl.Tick | 0 | layout |
| CL_ReceiveLongTermData | 1022285684 | `(VendingMachineLongTermStats)` | VendingMachine.SV_RequestLongTermData | 0 | layout |
| CL_ReceivePurchaseData | 1176129269 | `(i32, VendingMachinePurchaseHistoryMessage)` | VendingMachine.SV_RequestPurchaseData | 0 | layout |
| CL_Reload | 4226748557 | `()` | Rust.Ai.Gen2.NpcShootingComponent.Reload | 0 | layout |
| CL_RepositionDisappear | 2290033220 | `(vec3)` | SnakeHazard.StartReposition | 0 | layout |
| CL_RepositionReappear | 472506342 | `(vec3)` | SnakeHazard.EndDelayedTeleport | 0 | layout |
| CL_SetFuel | 4183485450 | `(u16, u8)` | DiverPropulsionVehicle.SendClientFuelInfo | 0 | typed |
| CL_SetLocked | 1117177007 | `(bool)` | Handcuffs.SetLocked | 0 | layout |
| CL_ShowStateDebugInfo | 3879783257 | `(id, string)` | Rust.Ai.Gen2.FSMComponent.ShowDebugInfoAroundLocation | 0 | layout |
| CL_SnakeHazardFailed | 3317437697 | `()` | SnakeHazard.OnHazardFailed | 0 | layout |
| CL_StartReloading | 1700346248 | `(f32, f32)` | MountedWeapon.StartReload +1 | 0 | typed |
| CL_StartUnlockMiniGame | 4224175614 | `()` | Handcuffs.SV_StartUnlockMiniGame | 0 | layout |
| CL_TooShallowToMount | 1457374035 | `()` | DiverPropulsionVehicle.AttemptMount | 0 | typed |
| CL_UpdateCosmetics | 402968380 | `(i32)` | DiverPropulsionVehicle.SendClientUpdate | 0 | layout |
| CL_UpdateNearest | 2506529900 | `(f32, f32)` | BaseMetalDetector.SendNearestDistance | 0 | layout |
| CL_WakeFrankenstein | 2970009799 | `()` | FrankensteinTable.WakeFrankenstein | 0 | layout |
| Client_AddNewDeathMarker | 1090824565 | `(MapNote)` | BasePlayer.Server_LogDeathMarker | 0 | typed |
| CLIENT_Attack | 829985960 | `()` | BatteringRam.SERVER_WantsAttack | 0 | layout |
| CLIENT_AttackResult | 2796155134 | `(bool, bool)` | BatteringRam.ScanEntities | 0 | layout |
| CLIENT_BatteringRamUpdate | 519360313 | `(f32, f32, u8, f32, u8, f32)` | BatteringRam.UpdateClients | 0 | typed |
| Client_BodyVelocity | 2135077932 | `(vec3, vec3)` | TimedExplosive.TransformChanged | 0 | layout |
| CLIENT_CanTow | 1222463793 | `(bool)` | RidableHorse.HandleTowTrigger +2 | 0 | layout |
| CLIENT_ChangeSkin | 306700635 | `(u64, i32)` | WallpaperPlanner.SERVER_ChangeWallpaperToolSkin | 0 | layout |
| Client_ChangeSprayColour | 1685296262 | `(i32)` | SprayCan.BeginFreehandSpray +2 | 0 | layout |
| CLIENT_ClearDeepSeaShoreData | 3374694394 | `()` | DeepSeaManager.KillAllEntitiesAsync | 0 | layout |
| Client_CloseMarketUI | 1913629199 | `(u64)` | MarketTerminal.RestrictToPlayer | 0 | layout |
| Client_CurrentClanChanged | 3630732723 | `()` | ClanManager.OnClanChanged +1 | 0 | typed |
| Client_DoFlash | 3441384812 | `(vec3)` | Flashbang.Explode | 0 | layout |
| CLIENT_DoMugshot | 4047075254 | `(u64)` | RelationshipManager.SetRelationship | 0 | layout |
| Client_DoWorldNotification | 3933702875 | `(i32, vec3)` | BasePlayer.Server_SendWorldNotification | 0 | typed |
| Client_EndConversation | 303583430 | `()` | NPCTalking.ForceEndConversation | 0 | layout |
| Client_EndHazard | 2002654372 | `()` | WildlifeHazard.OnHazardEnded | 0 | layout |
| CLIENT_Fire | 1657440890 | `()` | Catapult.SERVER_WantsFire | 0 | layout |
| CLIENT_FireGun | 1127653975 | `(vec3)` `(u32, vec3)` `(bool, vec3)` | AutoTurret.FireGun +2 | 0 | typed |
| Client_ForceSpeechNode | 2681673177 | `(i32, ConversationResponseStatesList)` | NPCTalking.ForceSpeechNode | 0 | layout |
| Client_FuseExpended | 4233498974 | `(i32)` | PowergridFuseBox.Server_DeteriorateFuse | 0 | layout |
| Client_GetClanMetadataResponse | 3207269006 | `(i64, string, i32, color32)` | ClanManager.Server_GetClanMetadata | 0 | typed |
| CLIENT_GetWoundedInformation | 337840744 | `(f32, f32, f32)` | BasePlayer.SendWoundedInformation | 0 | typed |
| Client_HookedSomething | 4226128848 | `()` | BaseFishingRod.CatchProcessBudgeted | 0 | layout |
| CLIENT_HorseEat | 1771029182 | `()` | RidableHorse.ReplenishFromFood | 0 | layout |
| CLIENT_HorseUpdate | 3433865087 | `(f32, f32, u8, u8, u8)` | RidableHorse.UpdateClients | 0 | typed |
| Client_MissionComplete | 1997051135 | `(u32)` | BaseMission.MissionComplete | 0 | typed |
| Client_OnCassetteInserted | 485388604 | `(id)` | BoomBox.OnCassetteInserted +2 | 0 | layout |
| Client_OnCassetteRemoved | 2283381807 | `()` | BoomBox.OnCassetteRemoved +2 | 0 | layout |
| Client_OnCaughtFish | 3898917504 | `(i32)` | BaseFishingRod.CatchProcessBudgeted | 0 | layout |
| Client_OnConstructableBuildFailed | 363171325 | `(i32)` | ConstructableEntity.OnBuildFailedResources | 0 | layout |
| CLIENT_OnDeployed | 3324927948 | `()` | OrientableLight.OnDeployed +1 | 0 | layout |
| Client_OnPreDestroyViaItemSpent | 1258833308 | `()` | HeldEntity.UseItemAmount | 0 | layout |
| CLIENT_OpenAdminMenu | 1729284359 | `()` | VendingMachine.RPC_OpenAdmin | 0 | layout |
| Client_OpenMarket | 741604906 | `(EntityIdList)` | MarketTerminal.Server_TryOpenMarket | 0 | layout |
| CLIENT_OpenPanel | 2423010339 | `(string)` `(i32)` | RFBroadcaster.SERVER_RequestOpenPanel +2 | 0 | typed |
| CLIENT_OpenRCPanel | 1753285269 | `(string)` | AutoTurret.SERVER_RequestOpenRCPanel +2 | 0 | layout |
| CLIENT_PendingInvite | 744853362 | `(string, u64, u64)` | RelationshipManager/PlayerTeam.SendInvite +2 | 0 | typed |
| CLIENT_PlayerEnterOrLeaveDeepSea | 1490862412 | `(bool)` | DeepSeaManager.PreTeleportPlayer +1 | 0 | typed |
| Client_PlayNote | 778653373 | `(i32, i32, i32, f32)` | InstrumentTool.ServerUse +2 | 0 | layout |
| Client_ReceiveActionResult | 2527996437 | `(ClanActionResult)` | ClanManager.CheckClanResult +21 | 0 | typed |
| Client_ReceiveAdditionalData | 4227434274 | `(i32, i32, f32, f32)` | ElectricBattery.SendAdditionalData +1 | 0 | layout |
| Client_ReceiveBufferInfo | 3074556198 | `(IndustrialConveyor.ItemFilterList)` | IndustrialConveyor.Server_RequestUpToDateFilters | 0 | layout |
| Client_ReceiveCastPoint | 3246077954 | `(id)` | BaseFishingRod.Server_RequestCast | 0 | layout |
| Client_ReceiveClanInvitation | 4076413063 | `(i64)` | ClanManager.SendClanInvitation | 0 | typed |
| Client_ReceiveClanInvitations | 2071286325 | `(ClanInvitations)` | ClanManager.Server_GetInvitations | 0 | typed |
| Client_ReceiveClanLeaderboard | 2273013124 | `(ClanLeaderboard)` | ClanManager.Server_GetLeaderboard | 0 | typed |
| Client_ReceiveClanLogs | 1895693020 | `(ClanLog)` | ClanManager.Server_GetLogs | 0 | typed |
| Client_ReceiveClanScoreEvents | 718098343 | `(ClanScoreEvents)` | ClanManager.Server_GetScoreEvents | 0 | typed |
| Client_ReceiveMissionFailed | 724030646 | `(u32, i32)` | BasePlayer.Server_SendMissionFailed | 0 | typed |
| Client_ReceiveMissionStatesForProvider | 742082580 | `(MissionAcceptStatesList)` | BasePlayer.Server_SendCanAcceptMissionsFromProvider | 0 | typed |
| CLIENT_ReceiveOwnerData | 2677910476 | `()` | ContainerCorpse.SendOwnerData | 0 | layout |
| Client_ReceivePaintballColorUpdate | 333893173 | `(i32)` | BasePlayer.Server_SendPaintballColorUpdate | 0 | layout |
| CLIENT_ReceivePaste | 2593888299 | `(string, CopyPasteEntityInfo)` | ConVar.CopyPaste.CopyEntities +1 | 0 | layout |
| Client_ReceivePings | 2187892395 | `(MapNoteList)` | BasePlayer.SendPingsToClient | 0 | typed |
| CLIENT_ReceivePlayers | 2438600542 | `(id, id)` | ShopFront.UpdatePlayers | 0 | layout |
| CLIENT_ReceiveProperties | 2918180042 | `(ApartmentTerminalData)` | ApartmentTerminal.SERVER_RequestProperties | 0 | layout |
| CLIENT_ReceiveSellOrders | 1689377500 | `(VendingMachine.SellOrderContainer)` | VendingMachine.SendSellOrders | 0 | layout |
| CLIENT_ReceiveTeamInfo | 1029908264 | `(PlayerTeam)` | BasePlayer.TeamUpdate | 0 | typed |
| CLIENT_RecieveLocalRelationships | 838632766 | `(RelationshipManager.PlayerRelationships)` | RelationshipManager.SendRelationshipsFor | 0 | typed |
| Client_ResetLine | 3835896090 | `(i32)` | BaseFishingRod.FailedCast +1 | 0 | layout |
| Client_ReskinResult | 714486874 | `(i32, id)` | SprayCan.ChangeItemSkin +1 | 0 | typed |
| CLIENT_SetPetPetLoadedStateIndex | 1585954025 | `(i32)` | BasePlayer.SendClientPetStateIndex | 0 | layout |
| CLIENT_SetTowId | 630560881 | `(id)` | RidableHorse.TowAttach +1 | 0 | layout |
| CLIENT_ShowBlockedByToast | 2421635690 | `(id, string, string)` | BasePlayer.ShowBlockedByEntityToast | 0 | typed |
| Client_ShowFormattedErrorToast | 594927044 | `(string, string)` | BaseCombatEntity.RPC_PickupStart | 0 | typed |
| Client_ShowItemNotice | 2982478907 | `(i32, i32, bool)` | MarketTerminal.OnItemPurchased +2 | 0 | typed |
| CLIENT_Skid | 115733971 | `()` | RidableHorse.MovementsUpdate | 0 | layout |
| Client_SpawnGibStage | 438897472 | `(i32)` | MonumentBlocker.UpdateNetworkStage | 0 | layout |
| CLIENT_Stand | 242195921 | `()` | RidableHorse.MovementsUpdate | 0 | layout |
| CLIENT_StartArming | 3374838184 | `()` | TinCanAlarm.PlayerStartsArming | 0 | layout |
| Client_StartConversation | 2037426856 | `(i32, i32, bool, ConversationResponseStatesList)` | NPCTalking.Server_BeginTalking | 0 | layout |
| CLIENT_StartDeploying | 1441189797 | `()` | StringLights.PlayerStartsDeploying | 0 | layout |
| CLIENT_StartFillingSoundsContainer | 287506851 | `()` | BaseLiquidVessel.StartFilling | 0 | typed |
| CLIENT_StartFillingSoundsWorld | 1893330219 | `()` | BaseLiquidVessel.StartFilling | 0 | typed |
| Client_StartGesture | 2929871358 | `(u32)` | BasePlayer.Server_StartGesture | 0 | typed |
| Client_StartHazard | 2817617491 | `(f32)` | WildlifeHazard.OnHazardStarted | 0 | layout |
| CLIENT_StartLeading | 2344772654 | `()` | RidableHorse.SetLeading | 0 | layout |
| CLIENT_StartReloading | 852907633 | `(id)` | BallistaGun.SERVER_ReloadStart | 0 | layout |
| CLIENT_StartSink | 1187385725 | `()` | JunkPile.SinkAndDestroy | 0 | layout |
| CLIENT_StartVendingSounds | 1253216304 | `(i32)` | VendingMachine.SetPendingOrder | 0 | typed |
| CLIENT_StopArming | 3084092748 | `()` | TinCanAlarm.PlayerStopsArming | 0 | layout |
| CLIENT_StopDeploying | 2423986957 | `()` | StringLights.PlayerStopsDeploying | 0 | layout |
| CLIENT_StopLeading | 2180909592 | `()` | RidableHorse.SetLeading | 0 | layout |
| Client_StopNote | 4138505233 | `(i32, i32, i32)` | InstrumentTool.Server_StopNote +2 | 0 | layout |
| Client_StopPlayingAudio | 1660407281 | `(id)` | ConnectedSpeaker.OnFlagsChanged | 0 | typed |
| CLIENT_StopPulling | 1609857295 | `()` | BaseSiegeWeapon.StopPulling | 0 | layout |
| CLIENT_SwitchMode | 4169464551 | `(u64, i32)` | WallpaperPlanner.SERVER_SwitchMode | 0 | layout |
| Client_ThrowResult | 2621152793 | `(u32, id, vec3, vec3, vec3)` | ThrownWeapon.SendThrowResult | 0 | typed |
| CLIENT_TreeDestroyed | 3375778829 | `(id)` | TreeManager.OnTreeDestroyed | 0 | typed |
| CLIENT_TreeSpawned | 32051427 | `(Tree)` | TreeManager.OnTreeSpawned | 0 | typed |
| Client_UpdateFishState | 821463699 | `(i32, f32)` | BaseFishingRod.CatchProcessBudgeted | 0 | layout |
| ClientChangeState | 3890451101 | `(i32)` | BaseAIBrain.OnStateChanged | 0 | typed |
| ClientFlareFireFailed | 3477581241 | `()` | PlayerHelicopterWithFlares.FlareFireFailed | 0 | layout |
| ClientKnock | 2329670328 | `(vec3)` | DoorKnocker.Knock | 0 | typed |
| ClientNotifyShopEvent | 2156334822 | `(i32)` | NPCShopKeeper.Greeting +1 | 0 | layout |
| ClientOnCassetteChanged | 3571447270 | `(id)` | Telephone.OnCassetteInserted +1 | 0 | layout |
| ClientOnDialFailed | 2348341491 | `(i32)` | PhoneController.OnDialFailed | 0 | layout |
| ClientOnGameEnded | 2483744864 | `(u64)` | PoolTableGameController.EndGame | 0 | layout |
| ClientOnGameStarted | 3462023694 | `(u64, u64)` | PoolTableGameController.AddSecondPlayer +1 | 0 | layout |
| ClientOnGroupsAssigned | 3043158916 | `(i32, i32)` | PoolTableGameController.EvaluateShot | 0 | layout |
| ClientOnPlayerBuiltConstruction | 429532948 | `()` | TutorialIsland.OnPlayerBuiltConstruction | 0 | layout |
| ClientOnPlayerLeft | 3979974768 | `(u64)` | Facepunch.CardGames.BlackjackController.OnTurnTimeout +1 | 0 | layout |
| ClientOnShotFired | 3387430366 | `(vec3, f32, u32)` | Pooltable.RPC_RequestShoot | 0 | layout |
| ClientPhysPush | 101495390 | `(id, vec3, vec3)` | CeilingLight.OnAttacked +1 | 0 | typed |
| ClientPlayAnsweringMessage | 3157656914 | `(id, u32, u32, i32, i32)` | PhoneController.ServerPlayAnsweringMessage | 0 | layout |
| ClientPlayHoHoHo | 1273609064 | `()` | SantaSleigh.SendHoHoHo | 0 | layout |
| ClientPlaySound | 1677421665 | `(i32)` | Facepunch.CardGames.CardGameController.ServerPlaySound | 0 | layout |
| ClientReceiveEmojiData | 155186080 | `(u32, bytes, string, u32, i32)` | BasePlayer.ServerRequestEmojiData | 0 | layout |
| ClientReceiveEmojiList | 2525210380 | `([string])` | BasePlayer.RequestServerEmoji | 0 | layout |
| ClientRPC_OnPowergridStageChanged | 241034214 | `(i32)` | PowergridFuseBox.Server_OnPowergridStageChanged | 0 | layout |
| ClientRPC_ReceivePaintballColorChanged | 2064289861 | `(i32)` | PaintballGun.OnHeldChanged | 0 | layout |
| ClientShieldHit | 1466895492 | `(bool, u64)` | Shield.ServerSideAttack | 0 | layout |
| ClientStartTurnTimer | 3437579185 | `(i32, f32)` | Facepunch.CardGames.CardGameController.StartTurnTimer | 0 | layout |
| ClientToggleVoicemail | 3879464316 | `(i32, u32)` `(i32, i32)` | PhoneController.ServerPlayVoicemail +1 | 0 | layout |
| ClientUpdateCraftTimeRemaining | 2025211404 | `(f32, f32)` | IndustrialCrafter.RunJob | 0 | typed |
| ClientUpdateShieldPowerTime | 3588481014 | `(f32)` | Shield.ServerSideAttack +1 | 0 | layout |
| CodeEntryFailed | 2368982450 | `()` | ModularCar.RPC_TryMountWithKeycode +2 | 0 | typed |
| CrackSound | 1414662401 | `(i32)` | TreeEntity.OnAttacked | 0 | typed |
| DestroyEntity | 828829342 | `(u32)` | BaseArcadeMachine.DestroyMessageFromHost | 0 | typed |
| DestroyUI | 3571246553 | `(string)` | cui.endtest | 0 | typed |
| DestroyUIs | 2458396303 | `(CommunityEntity_DestroyUIs)` | CommunityEntity.SendDestroyUIs | 0 | typed |
| DirectionalDamage | 397787795 | `(vec3, i32, i32)` | BasePlayer.Hurt | 0 | typed |
| DoHornSound | 1778023151 | `()` | CargoShip.PlayHorn | 0 | typed |
| DoUpgradeEffect | 620565651 | `(i32, u64)` | BuildingBlock.DoUpgradeToGrade | 0 | typed |
| Eat | 2800588698 | `(vec3)` | BaseNpc.Eat | 0 | layout |
| EffectSpawn | 1061965081 | `(vec3, vec3)` | Toolgun.DoAttackShared | 0 | layout |
| EndHosting | 197841572 | `()` | BaseArcadeMachine.PlayerDismounted | 0 | layout |
| EngineStartFailed | 4214796746 | `()` `(bool)` | ModularCar.OnEngineStartFailed +4 | 0 | typed |
| FaceEggPosition | 2428970681 | `(vec3)` | RustigeEgg.RPC_Open | 0 | layout |
| FireGun | 3857190246 | `(bool, vec3)` | PatrolHelicopterAI.FireGun | 0 | typed |
| FlareFireFailed | 1387396463 | `()` | AttackHelicopter.FlareFireFailed | 0 | layout |
| ForceLinesUpdate | 3242008927 | `()` | IOEntity.NotifyClientsLineChanged | 0 | layout |
| ForceResetRotation | 914305656 | `()` | BaseMountable.DismountPlayer | 0 | layout |
| GetEntityMessage | 117550770 | `(u32, string)` | BaseArcadeMachine.BroadcastEntityMessage | 0 | typed |
| GetPerformanceReport | 1156888408 | `(string, i32)` | ConVar.Admin.clientperf | 0 | layout |
| GetSnapshotFromServer | 758618871 | `(ArcadeGame)` | BaseArcadeMachine.GetSnapshotFromClient | 0 | layout |
| HandleCompanionPairingResult | 2062629427 | `(i32)` | AppIOEntity.PairWithApp +1 | 0 | layout |
| HitEffect | 2157068783 | `(id)` | ReactiveTarget.OnHitShared | 0 | typed |
| HitNotify | 3063539021 | `(bool)` | BaseCombatEntity.DoHitNotify | 0 | typed |
| IssueDuringShunt | 1761845831 | `()` | CoalingTower.ShuntEnded | 0 | layout |
| MarkerUpdate | 1743973926 | `(vec3, f32, vec3, f32, f32)` | MapMarkerGenericRadius.SendUpdate | 0 | typed |
| ModularCarUpdate | 1186174071 | `(f32, u8, f32, u8, bool)` | ModularCar.UpdateClients | 0 | typed |
| NotifyTutorialCompleted | 2727961892 | `()` | TutorialIsland.KillPlayerAtEndOfTutorial +1 | 0 | layout |
| OnAttack | 1835735163 | `()` | FrankensteinPet.Attack | 0 | layout |
| OnCommandGiven | 1164249607 | `()` | PetBrain.OnAIDesignLoadedAtIndex | 0 | layout |
| OnDebugAIEventTriggeredStateChange | 1684162267 | `(i32, i32, i32)` | BaseAIBrain.SendStateChangeEvent | 0 | layout |
| OnDied | 1710591064 | `()` | BasePlayer.SendDeathInformation | 0 | typed |
| OnDoorInterrupted | 611766455 | `(bool, bool)` | Door.OnObjects | 0 | typed |
| OnIncomingCallDuringCall | 130226302 | `()` | PhoneController.OnIncomingCallWhileBusy | 0 | layout |
| OnPaddled | 3828984207 | `(i32)` `(i32, i32)` | Kayak.DriverInput +2 | 0 | typed |
| OnPetted | 916069366 | `()` | FarmableAnimal.ServerPetChicken | 0 | layout |
| OnRadioIPChanged | 3688901796 | `(string)` | BoomBox.Server_UpdateRadioIP | 0 | layout |
| OnReceivedAnimalStats | 2245112170 | `(LivestockAnimal)` | Rust.Ai.Gen2.LivestockAnimal.RequestAnimalStats | 0 | layout |
| OnReceivedChickenStats | 4171438307 | `(ChickenCoopStatusUpdate)` | ChickenCoop.RequestAnimalStats | 0 | layout |
| OnReceivedVoice | 4268527958 | `(i32, bytes)` | PhoneController.OnReceivedDataFromConnectedPhone | 0 | layout |
| OnResultsDeclared | 1899434005 | `(CardGame.RoundResults)` | Facepunch.CardGames.BlackjackController.SubEndRound +1 | 0 | layout |
| OnRPSResult | 313155704 | `(i32, i32)` | BasePlayer.MonitorRPSGame | 0 | layout |
| OnStungByBees | 2231494420 | `()` | BasePlayer.Hurt | 0 | layout |
| OnTutorialStarted | 1514777472 | `(f32, string)` | TutorialIsland.RestoreOrCreateIslandForPlayer | 0 | layout |
| OpenDesigner | 3850901127 | `()` | PatternFirework.StartOpenDesigner | 0 | layout |
| OpenPie | 3113680518 | `(CustomPie)` | CommunityEntity.SendPie | 0 | typed |
| PlayAmmoSound | 75086219 | `(i32, i32)` | WeaponRack.LoadWeaponAmmo +1 | 0 | layout |
| PlayAnimation | 2631603182 | `()` | FishMount.UseFish | 0 | layout |
| PlayBells | 2490240562 | `()` | XMasRefill.SendBells | 0 | layout |
| PlayBullseyeEffect | 4080305752 | `()` | DartsGameBoard.SendBullseye | 0 | layout |
| PlayGrabSound | 1987956798 | `(i32)` | WeaponRack.GivePlayerWeapon | 0 | layout |
| PlayMountSound | 4156712233 | `(i32)` | WeaponRack.MountWeapon +1 | 0 | layout |
| PlaySound | 1114840787 | `(f32)` | NewYearGong.Hurt | 0 | layout |
| PlaySpookySound | 2884648246 | `()` | SpookySpeaker.SendPlaySound | 0 | layout |
| PromptToPickRPSHand | 2495416444 | `(f32)` | BasePlayer.RequestJoinGesture | 0 | layout |
| PromptToStartTutorial | 961626659 | `()` | BasePlayer.EndSleeping +1 | 0 | layout |
| ReceiveBookmarks | 1245397973 | `(string)` | ComputerStation.SendControlBookmarks | 0 | layout |
| ReceiveCardsForPlayer | 1030376714 | `(CardGame.CardList)` | Facepunch.CardGames.CardGameController.SyncLocalPlayerCards | 0 | layout |
| ReceiveImage | 396646659 | `(u32, bytes)` | ImageStorageEntity.SendRequestedImage | 0 | layout |
| ReceiveItemTransferDetails | 3963207161 | `(IndustrialConveyorTransfer)` | IndustrialConveyor.RunConveyor | 0 | layout |
| ReceivePhoneDirectory | 691780240 | `(PhoneDirectory)` | PhoneController.Server_RequestPhoneDirectory | 0 | layout |
| ReceiveSpectateTeamInfo | 819151342 | `(SpectateTeamInfo)` | BasePlayer.Tick_Spectator | 0 | typed |
| RecieveAchievement | 2532400422 | `(string)` | BasePlayer.GiveAchievement | 0 | typed |
| RefreshSkin | 1307514308 | `()` | BuildingBlock.DoRotation +3 | 0 | typed |
| Reset | 3916310150 | `()` | MedicalTool.UseOther +1 | 0 | layout |
| ResetFiringTimes | 3707650036 | `()` | AttackHelicopterRockets.OnItemAddedOrRemoved | 0 | layout |
| RingBell | 4223490166 | `()` | Bike.PlayerServerInput | 0 | layout |
| RPC_AnimateUnload | 1616388816 | `(f32)` | TrainCarUnloadable.BeginUnloadAnimation | 0 | layout |
| RPC_Caught | 3753943982 | `(bool)` | Boomerang.SetHasThrown | 0 | layout |
| RPC_ClientLootCorpse | 2915451487 | `()` | LootableCorpse.RPC_LootCorpse | 0 | typed |
| RPC_ControlPhaseStarted | 902218952 | `(f32, i32, f32, i32)` | SatelliteControlComputer.RPC_SelectSatellite +1 | 0 | layout |
| RPC_DoRestrainedPush | 432930613 | `(vec3)` | BasePlayer.DoPush | 0 | layout |
| RPC_InvalidThrusters | 741574975 | `(i32)` | SatelliteControlComputer.SendInvalidThrustersToPlayer | 0 | layout |
| RPC_OnDig | 808741386 | `(i32, i32)` | BaseDiggableEntity.Dig | 0 | layout |
| RPC_OnSpin | 1916918830 | `(i8, i8, i8)` | SlotMachine.RPC_Spin | 0 | layout |
| RPC_OnWireDisconnected | 1104635715 | `(WireReconnectMessage)` | WireTool.RPC_RequestClear | 0 | layout |
| RPC_OpenLootPanel | 3394540410 | `(string)` | BasePlayer.RPC_LootPlayer +9 | 0 | typed |
| RPC_OpenPoolUI | 3408991362 | `()` | Pooltable.MountPlayerAtTable | 0 | layout |
| RPC_PlayNPCAttackImpactSound | 2440197469 | `()` | Rust.Ai.Gen2.State_DeadlyAttack.DoDamage | 0 | layout |
| RPC_PopulationChange | 3876775741 | `(f32)` | BeeSwarmMaster.SpawnSwarm | 0 | layout |
| RPC_PrototypeFailed | 1185609669 | `()` | Workbench.RPC_TechTreeUnlock | 0 | typed |
| RPC_ReceiveSatelliteList | 2787367966 | `(string)` | SatelliteControlComputer.SendSatelliteListToPlayer | 0 | layout |
| RPC_ReceiveSaturationUpdate | 870531335 | `(i32)` | PlanterBox.RPC_RequestSaturationUpdate | 0 | layout |
| RPC_ScoreSplash | 3323187474 | `(string, i32, bool)` | BaseGameMode.OnPlayerDeath | 0 | layout |
| RPC_SetActiveWorkbench | 765105157 | `(id)` | BasePlayer.SendActiveWorkbenchIfChanged | 0 | typed |
| RPC_StartRinging | 543933570 | `()` | DigitalClock.Ring | 0 | layout |
| RPC_StopAnimateUnload | 3677249358 | `(f32)` | TrainCarUnloadable.EndEmptyProcess | 0 | layout |
| RPC_StopRinging | 1841547736 | `()` | DigitalClock.StopRinging | 0 | layout |
| RPC_TechTreeMultiplier | 931039725 | `(f32)` | Workbench.RPC_SendTechTreeMultiplier +1 | 0 | typed |
| RPC_ThrusterFailed | 410851549 | `(i32)` | SatelliteControlComputer.SendThrusterFailedToPlayer | 0 | layout |
| RPC_ThrusterFired | 1414595028 | `(i32, i32, f32, f32, f32, i32, f32, f32)` | SatelliteControlComputer.SendTargetingToPlayer | 0 | layout |
| RPC_TrajectoryLocked | 696986116 | `(f32, f32, f32, f32, i32, f32, f32)` | SatelliteControlComputer.SendTrajectoryLockedToPlayer | 0 | layout |
| RPC_TriggerAlarm | 2179748479 | `()` | TinCanAlarm.TriggerAlarm | 0 | layout |
| RPC_UpdateAmount | 1128608072 | `(i32)` | SlotMachineStorage.UpdateAmount | 0 | layout |
| RPC_UpdateVitals | 3877111376 | `(CustomVitals)` | CommunityEntity.SendCustomVitals | 0 | typed |
| RPCAmmo | 2727664958 | `(i16, i16)` | AttackHelicopterTurret.TryFireWeapon | 0 | layout |
| RPCFire | 2212453749 | `()` | RepeatingFirework.SendFire | 0 | layout |
| RPCFlareFired | 1189194723 | `(bool)` | AttackHelicopterRockets.TryFireFlare +1 | 0 | layout |
| RPCRocketFired | 2693025616 | `(i16, i32, i32)` | AttackHelicopterRockets.StartReload +1 | 0 | layout |
| RPCRotation | 3723266438 | `(f32, f32, f32)` | AttackHelicopterTurret.InputTick | 0 | layout |
| RPCSyncJoints | 1932499835 | `(Ragdoll)` | Ragdoll.SyncJointsToClients | 0 | layout |
| SetActiveBeltSlot | 1334806139 | `(i32, id)` | WeaponRack.GivePlayerWeapon +1 | 0 | typed |
| SetClientPlayer | 3659310958 | `(u64)` | ThrownBoomerang.LateRPC | 0 | layout |
| SetClientState | 3318053640 | `(i32, i32)` | PhoneController.SetPhoneState +1 | 0 | layout |
| SetFrame | 2259377252 | `(i32)` | NeonSign.SwitchToFrame +1 | 0 | layout |
| SetFuelAmount | 2365021761 | `(i32)` | Tugboat.VehicleFixedUpdate | 0 | typed |
| SetHostileLength | 2932979989 | `(f32)` | BasePlayer.SetHostileDuration +2 | 0 | typed |
| SetInheritedVelocity | 2726561546 | `(vec3, id)` | BasePlayer.ApplyInheritedVelocity | 0 | typed |
| SetThrottle | 3038722273 | `(i8)` | TrainEngine.SetThrottle | 0 | typed |
| SetTimeUntilNextSpin | 2394178227 | `(f32)` | BigWheelGame.QueueSpin | 0 | layout |
| SetTrackSelection | 3716075636 | `(i8)` | TrainCar.SetTrackSelection | 0 | typed |
| SetTransferProtectionDuration | 2244864840 | `(f32)` | BasePlayer.EnterGame | 0 | typed |
| SetupNotification | 2747554558 | `(string, string)` | SmartAlarm.StartSetupNotification | 0 | typed |
| SetWeaponDrawnDuration | 1029673592 | `(f32)` | BasePlayer.MarkWeaponDrawnDuration | 0 | typed |
| SignalFromServer | 1474532722 | `(i32, u64)` | BaseEntity.SignalBroadcast | 0 | typed |
| SnapPositionTo | 254277015 | `(vec3, vec3)` | DeepSeaManager.TeleportEntity | 0 | typed |
| SnowmobileUpdate | 4144890721 | `(f32, u8, f32, f32)` | Snowmobile.UpdateClients | 0 | typed |
| SpectatedPlayerHeadshot | 2939605392 | `()` | BasePlayer.OnAttacked | 0 | layout |
| SpectateTarget | 412460138 | `(id)` | BasePlayer.SpectatePlayer | 0 | typed |
| StartDesigningAI | 831220872 | `(AIDesign)` | BaseAIBrain.RequestAIDesign | 0 | layout |
| Startled | 3965393509 | `(vec3)` | BaseNpc.Startled | 0 | layout |
| StartLoading_Quick | 2789988929 | `(bool)` | BasePortal.UsePortal | 0 | typed |
| StopDrawingNavmesh | 361961366 | `()` | ConVar.RustNav.Draw | 0 | layout |
| SubmarineUpdate | 4046578624 | `(f32, u8, i32, f32)` | BaseSubmarine.UpdateClients | 0 | typed |
| TakeDamageHit | 2317739434 | `()` | BasePlayer.OnAttacked | 0 | typed |
| TogglePlayerMovement | 2672182293 | `(bool)` | ConVar.Debugging.enable_player_movement | 0 | typed |
| TorpedoFired | 4212352790 | `()` | BaseSubmarine.VehicleFixedUpdate | 0 | layout |
| TorpedoFireFailed | 1041464429 | `()` | BaseSubmarine.VehicleFixedUpdate | 0 | layout |
| TreeFall | 2817179413 | `(vec3)` | TreeEntity.OnDied | 0 | typed |
| UnlockedBlueprint | 2433356304 | `()` `(i32)` | PlayerBlueprints.Unlock +2 | 0 | typed |
| UpdateAuthState | 1770920902 | `(DisplayingBoxStorage)` | DisplayingBoxStorage.OnPrivilegeUpdated | 0 | layout |
| UpdateHackProgress | 2961367905 | `(i32, i32)` | HackableLockedCrate.HackProgress +1 | 0 | typed |
| UpdateLoot | 1748134015 | `(PlayerUpdateLoot)` | PlayerLoot.SendUpdate | 0 | typed |
| WeaponFireFailed | 917424434 | `()` | AttackHelicopter.WeaponFireFailed | 0 | layout |
| WinOrLoseSound | 3184631126 | `(bool)` | BigWheelGame.Payout | 0 | layout |

Sent under a name built at run time (read by neither path):

- `()` from BaseArcadeMachine.NearbyClientMessage
- `(u32, u32, bytes, u32, u8)` from BaseEntity.SendRequestedFile
