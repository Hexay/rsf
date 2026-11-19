# Oxide entity hooks: server fire sites

Part of `docs/server/PLUGINS.md`.

`plugins/hooks.rs`, one function per hook. Each starts with its `subscribed` bit, so a site costs
one load and branch when no plugin listens (plugins off: never set; no resource, query or draw is
added). Effects are queued and applied by the next `plugins::frame`, never inside a spawn, kill or
hit. During every managed call the host is out of `Plugins` and `plugins/view.rs` serves world
reads (entities by net id, `TOD_Sky.Cycle`); a hook reached from inside a call is skipped,
except inside a routed method's body (PLUGINS-HARMONY.md: CanLootPlayer fires inside a routed
CanBeLooted, OnCollectiblePickup inside DoPickup). A hook's `bool` result comes back
in `HookAbi.flag` (`HookOut::value`).

| vanilla point | ours | hook, semantics |
|---|---|---|
| BaseNetworkable.Spawn end | `Networkable` on_add notes it; fires at its `send_network_update_immediate`, else its kill or the step's end | `OnEntitySpawned` |
| ConnectionAuth.OnNewConnection, after the auth level | `conn::handshake` → `plugins::user_approve` | `IOnUserApprove(connection)` (RustCore: Oxide groups, covalence, CanClientLogin/CanUserLogin, OnUserApprove(d)); non-null refuses the join, with the `ConnectionAuth.Reject` reason if one was given |
| BaseNetworkable.Kill start | `entity::kill::kill_mode` | `OnEntityKill`; non-null cancels |
| BaseCombatEntity.Hurt start (non-players) | `combat::hurt::base_hurt` | `OnEntityTakeDamage` via `IOnBaseCombatEntityHurt`; non-null cancels, scaled damage is used |
| BasePlayer.Hurt start | `combat::player::hurt` | `OnEntityTakeDamage` via `IOnBasePlayerHurt`; as above |
| BasePlayer.OnHealthChanged start | `combat::state::set_any_health` (players, every setter path) | `OnPlayerHealthChange(player, old, new)`; non-null skips the life-story and metabolism updates |
| BaseCombatEntity.Die (alive) | `combat::hurt::die` (initiator = `lastAttacker`), `combat::wounded::base_die` | `OnEntityDeath` |
| BasePlayer.StartSleeping | `entity::respawn::start_sleeping`, `persist::sleeper::on_disconnected` | `OnPlayerSleep` |
| BasePlayer.EndSleeping end | `entity::player::end_sleeping` | `OnPlayerSleepEnded` |
| BasePlayer.RespawnAt end | `entity::respawn::respawn_at` | `OnPlayerRespawned` |
| BaseCombatEntity.CanCompletePickup start (after the subclass checks) | `base::pickup::pickup_start` | `CanPickupEntity(player, entity)`; `false` refuses with no toast |
| SaveRestore.Load (plugins load before it) | `plugins::boot`, before OnServerInitialized | `OnEntitySpawned` per entity, net id order |
| StorageContainer / ContainerIOEntity.PlayerOpenLoot start, LootableCorpse.RPC_LootCorpse | `loot::panel::open_loot_panel`, `container_io::rpc_open_loot`, `corpse_loot::rpc_loot_corpse` | `CanLootEntity(player, entity)`; non-null: not opened |
| PlayerLoot.StartLootingEntity | `loot::panel::start_looting` (every loot source) | `OnLootEntity(player, entity)` |
| PlayerStoppedLooting start | `loot::panel::clear` | `OnLootEntityEnd(player, entity)` |
| CollectibleEntity.DoPickup | `loot::pickup::collectible_pickup` | `OnCollectiblePickup(collectible, player, eat)`; non-null cancels |
| CollectibleEntity.DoPickup, per item before GiveItem | as above | `OnCollectiblePickedup(collectible, player, item)`; item changed in place |
| ResourceDispenser.GiveResourceFromItem, item created | `gather::resource::do_gather` → `give::through_hook` | `OnDispenserGather(dispenser, player, item)`; plugins change the item in place; non-null: not given |
| GiveResourceFromItem, before the give | as above | `OnDispenserGathered(dispenser, player, item)`; item changed in place |
| ResourceDispenser.AssignFinishBonus, per item | as above | `OnDispenserBonus(dispenser, player, item)`; a returned `Item` replaces it; then `OnDispenserBonusReceived` (same arguments) |
| Planner.DoBuild(CreateBuilding), target filled | `building::planner::do_build_msg` | `CanBuild(planner, construction, target)`; non-null: nothing built |
| Planner.DoBuild(Target), after DoPlacement | `building::build::do_build` | `OnEntityBuilt(planner, gameObject)` |
| BasePlayer.Die start | `combat::wounded::die` | `OnPlayerDeath(player, info)`; non-null: the player does not die |
| BaseMelee.DoAttackShared, after the Hammer/Handcuffs dispatch | `melee::do_attack_shared` | `OnPlayerAttack(owner, info)`; non-null: no attack |
| Hammer.DoAttackShared, hit a combat entity | `melee::hammer_attack_shared` | `OnHammerHit(owner, info)`; non-null: no repair |
| BasePlayer.CanBeLooted | `persist::sleeper_loot::can_be_looted_unrouted` | `CanLootPlayer(target, looter)`; a `bool` is the answer |
| BaseMountable.MountPlayer start / end | `vehicle::mount::mount_player` | `CanMountEntity(player, mountable)` (non-null: not mounted), `OnEntityMounted` |
| BaseMountable.DismountPlayer start / end | `vehicle::dismount::dismount_player` | `CanDismountEntity(player, mountable)` (non-null: stays), `OnEntityDismounted` |
| BaseOven.SVSwitch start | `base::oven::sv_switch` | `OnOvenToggle(oven, player)`; non-null: no switch |
| BuildingBlock.DoUpgradeToGrade, after CanChangeToGrade | `building::hammer::do_upgrade_to_grade` | `OnStructureUpgrade(block, player, grade, skin)`; non-null: no upgrade |
| ThrownWeapon.DoThrow after DoThrowImpl / DoDrop after SpawnThrownEntity | `weapons::thrown` | `OnExplosiveThrown` / `OnExplosiveDropped(player, entity, weapon)` |
| AutoTurret.SetTarget start | `autoturret::scan::set_target`, `clocks::sentry::scan::set_target` | `OnTurretTarget(turret, target)`; non-null: target kept |
| PlayerInventory.MoveItem, item found (player's or the open loot source's) | `entity::rpc_inventory::move_item`, `loot::panel::move_from_loot` | `CanMoveItem(item, inventory, container, slot, amount, modifier)`; non-null: not moved |
| BuildingPrivlidge.AddAuthorize (self / other) | `privilege::rpc::add_authorize` | `OnCupboardAuthorize(cupboard, player)` / `OnCupboardAssign(cupboard, id, player)`; non-null: not added |
| RemoveSelfAuthorize / ClearList after CanAdministrate | `privilege::rpc::on_rpc` | `OnCupboardDeauthorize` / `OnCupboardClearList(cupboard, player)`; non-null: unchanged |
| RelationshipManager.TryCreateTeam start / end | `teams::console::try_create_team` | `OnTeamCreate(player)` (non-null: no team), `OnTeamCreated(player, team)` |
| `leaveteam`, `acceptinvite`/`rejectinvite`, `kickmember` | `teams::console` | `OnTeamLeave(team, player)`, `OnTeamAcceptInvite(team, player)`, `OnTeamRejectInvite(player, team)`, `OnTeamKick(team, leader, target)`; non-null cancels |
| `sendinvite` / `sendofflineinvite`, target qualifies | `teams::console` | `OnTeamMemberInvite(team, leader, target, offline)`; non-null: no invite |
| PlayerTeam.SetTeamLeader start | `teams::set_leader` | `OnTeamMemberPromote(team, newLeader)`; non-null: leader kept |
| PlayerLoot.Clear, a source open | `loot::panel::clear` | `OnPlayerLootEnd(loot)` |
| BasePlayer.OnReceiveTick, after the input flip | `entity::tick` | `OnPlayerInput(player, serverInput)` (buttons, aim); non-null ends the tick |
| BasePlayer.OnReceivedVoice | `conn::voice::on_player_voice` | `OnPlayerVoice(player, bytes)`; non-null: not relayed (`conn::voice::received_voice`) |
| LootContainer.SpawnLoot start | `loot::refresh::spawn_loot`, the init fill in `loot/mod.rs` | `OnLootSpawn(container)`; non-null: not filled. The plugin's own fill of `inventory` applies at once (`player_hooks::loot_spawn_init`) |
| CodeLock / KeyLock.OnTryToOpen start | `base::lock::on_try_to_open` | `CanUseLockedEntity(player, lock)`; a `bool` is the answer |
| BasePlayer.RPC_ItemCmd, item found | `entity::rpc_item_cmd` | `OnItemAction(item, command, player)`; non-null: nothing done |
| PlayerBlueprints.CanCraft past the definition check | `craft::console::player_can_craft` | `CanCraft(blueprints, itemDefinition, skinItemId)` (a `bool` is the answer; host flag 2) |
| ItemCrafter.CraftItem start / task made | `craft::crafter::craft_item_with` | `CanCraft(crafter, blueprint, amount, free)` (a `bool` is the answer), `OnItemCraft(task, player, null)` (a `bool` returns early) |
| ItemCrafter.FinishCrafting, item created | `craft::update::finish_crafting` | `OnItemCraftFinished(task, item, crafter)`; item amount/skin changed in place |
| Deployer.DoDeploy_Slot, child slotted, before UseItemAmount | `base::deployer::deploy_slot` | `OnItemDeployed(deployer, parent, deployed)` |
| GrowableEntity.PickFruit, past CanPick | `farming::rpc::harvest` (`gather_hooked`) | `OnGrowableGather(growable, player, eat)`; non-null: not picked |
| BasePlayer.Respawn, before RespawnAt | `entity::respawn::respawn` | `OnPlayerRespawn(player, spawnPoint)`; a returned SpawnPoint is used (`HookOut::position`/`ints`) |
| SleepingBag.SpawnPlayer, bag found | `base::respawn::spawn_player` | `OnPlayerRespawn(player, bag)`; a returned SleepingBag replaces it (`HookOut::id`) |
| BaseCombatEntity.DoRepair, past `repair.enabled` | `combat::repair::do_repair` | `OnStructureRepair(entity, player)`; non-null: no repair |
| AntiHack.AddViolation start | `rsf_antihack::Env::on_violation` (`AntiHackState::add_violation`), server env `entity/antihack_hook.rs` | `OnPlayerViolation(player, type, amount, null)`; non-null: no violation (terrain_kill still applies) |
| Item.UseItem, `amount > 0` | `building::pay::use_items`, `guns::ammo::use_item`, `weapons::thrown::use_item_amount` (`plugins::item_hooks::item_use`) | `OnItemUse(item, amount)`; a returned `int` is the amount used |
| BaseOven.ConsumeFuel start | `rsf_deploy::ovens::cook::consume_fuel` → `OvenEnv::on_fuel_consume` | `OnFuelConsume(oven, fuel, burnable)`; non-null: skipped |
| ItemContainer.CanAcceptItem after `onlyAllowedItems` (Item.CanMoveTo in MoveToContainer) | `Containers::move_to_container_gated` (MoveItem within the player, loot → player, `give_gated`: BasePlayer.GiveItem), `loot::deposit::move_to_loot` (player → box), `base::storage::deposit` (ovens), `loot::swap` (both items of a swap), `base::locker`, `deployable::racks::env` put/give; `plugins::item_hooks::settle_accept` / `accepts_into` | `CanAcceptItem(container, item, targetPos, player)`; a CanAcceptResult other than CanAccept refuses |
| ItemContainer.Insert / Remove end (success) | `ItemContainer::insert`/`remove` note it (`item::container_log`); fired after each inbound message (`plugins::after_message`), the rest at `plugins::frame` | `OnItemAddedToContainer` / `OnItemRemovedFromContainer(container, item, null)`; players' containers and LootInventory ones (storage, ContainerIOEntity, dropped containers); a plugin's own Insert/Remove on the stand-in fires them there (`Standin/Impl/OxideHooks.cs`); items loaded from the save fire Added at boot after their entity's OnEntitySpawned (`item_hooks::loaded_items`) |
| RelationshipManager.DisbandTeam start / end | `teams::disband` (the last member left) | `OnTeamDisband(team)` (non-null: kept, empty), `OnTeamDisbanded(team)` (memberless proxy) |
| BasePlayer.UpdateActiveItem end | `entity::inventory::update_active_item` | `OnActiveItemChanged(player, old, new)` (the proxy's items by uid) |
| GrowableEntity.GiveFruit, item made | `farming::effects::give` (the plant's pickup item, to a player) | `OnGrowableGathered(growable, item, player)`; amount/skin changed in place |
| BasePlayer.EligibleForWounding start | `combat::wounded::die` | `CanBeWounded(player, info)`; a `bool` is the answer |
| BasePlayer.BecomeWounded, not wounded | `combat::wounded::become_wounded` | `OnPlayerWound(player, info)`; non-null: not wounded |
| BasePlayer.RecoverFromWounded start | `combat::wound_recovery` | `OnPlayerRecover(player)`; non-null: stays wounded |
| WorldItem.Pickup past its checks | `loot::pickup::world_item_pickup` | `OnItemPickup(item, player, worldItem)`; non-null: not picked up |
| DecayEntity.DoDemolish / DoImmediateDemolish past checks | `building::demolish` | `OnStructureDemolish(entity, player, immediate)`; non-null: kept |
| BuildingBlock.DoRotation past checks | `building::hammer::do_rotation` | `OnStructureRotate(block, player)`; non-null: not rotated |
| DestroyOnGroundMissing.OnGroundMissing | `building::ground_watch` | `OnEntityGroundMissing(entity)`; non-null: kept |
| SupplyDrop.OnCollisionEnter, landed | `events::supply_drop` | `OnSupplyDropLanded(drop)` |
| HackableLockedCrate.RPC_Hack, not hacking / StartHacking start | `loot::hackable` | `CanHackCrate(player, crate)` (non-null: refused), `OnCrateHack(crate)` |
| CodeLock.UnlockWithCode, code read | `base::code_lock` | `OnCodeEntered(lock, player, code)`; non-null: ignored |
| BaseLock.RPC_TakeLock past checks | `base::lock::take_lock` | `CanPickupLock(player, lock)`; non-null: refused |
| BasePlayer.RPC_LootPlayer, looting started | `persist::sleeper_loot` | `OnLootPlayer(target, looter)` |
| ElectricSwitch.RPC_Switch start / end | `deployable::electric::rpc_switch` | `OnSwitchToggle(entity, player)` (non-null: no switch), `OnSwitchToggled` |
| Door.RPC_OpenDoor end | `base::door::open` | `OnDoorOpened(door, player)` |
| AutoTurret.AddSelfAuthorize past checks | `deployable::electric::turret` | `OnTurretAuthorize(turret, player)`; non-null: not added |
| BaseLauncher.SV_Launch, projectile spawned | `weapons::launcher::sv_launch` | `OnRocketLaunched(player, entity)` |
| Item.Drop, world object made | `entity::world_item::drop_turned` | `OnItemDropped(item, worldEntity)` |
| PlayerMetabolism.RunMetabolism start | `metabolism::update::run_metabolism` | `OnRunPlayerMetabolism(metabolism, player, delta)`; non-null: skipped |
| ServerUsers.Set / Remove (from commands) | `users::set_hooked` / `remove_hooked` (ban, unban, owner/moderator/skipqueue) | RustCore `OnServerUserSet` / `OnServerUserRemove` → `OnPlayerBanned`/`OnUserBanned`, `OnPlayerUnbanned`/`OnUserUnbanned`; the host mirrors these into `ServerUsers.users` |
| ServerMgr.DoTick | `plugins::frame` (`InvokeRepeating(DoTick, 1, 1 / server.tickrate)` from the start, `world_hooks::tick`) | `OnTick` |
| ServerMgr.UpdateServerInformation | `plugins::frame` (`InvokeRepeating(UpdateServerInformation, 2, 30)` from the start, `server_hooks::server_information`; Steam keys not ported) | `OnServerInformationUpdated` |
| Door.RPC_CloseDoor end | `base::door::close` | `OnDoorClosed(door, player)` |
| Signage / PhotoFrame / CarvablePumpkin.CanUpdateSign start | `signs::access::can_update_hooked` (sign RPCs; not WantedPoster) | `CanUpdateSign(player, sign)`; a `bool` is the answer |
| Signage / PhotoFrame.UpdateSign end | `signs::signage` | `OnSignUpdated(sign, player[, frame])` (the frame: Signage only) |
| VendingMachine.CanPlayerAdmin start | `display::vending::can_player_admin` | `CanAdministerVending(player, vm)`; a `bool` is the answer |
| VendingMachine.RPC_RotateVM start / RPC_OpenShop end | `display::vending` | `OnRotateVendingMachine(vm, player)` (non-null: kept), `OnVendingShopOpened(vm, player)` |
| VendingMachine.BuyItem, request read past the wait | `display::vending::buy_item` | `OnBuyVendingItem(vm, player, sellOrderId, count)`; non-null: no order |
| StashContainer.RPC_HideStash start / SpinnerWheel.RPC_Spin past CanInteract / BaseVehicle.RPC_WantsPush past checks | `display::misc`, `games::spinner`, `vehicle::push` | `CanHideStash(player, stash)`, `OnSpinWheel(player, wheel)`, `OnVehiclePush(vehicle, player)`; non-null cancels |
| SleepingBag.AssignToFriend, target read | `base::bag_rpc` | `CanAssignBed(player, bag, targetId)`; non-null: not assigned |
| CodeLock.RPC_ChangeCode, code valid | `base::code_lock::change_code` | `CanChangeCode(player, lock, code, guest)`; non-null: unchanged |
| BasePlayer.OnMedicalToolApplied, revive / RecoverFromWounded end | `metabolism::medical`, `combat::wound_recovery` | `OnPlayerRevive(healer, target)` (non-null: nothing applied), `OnPlayerRecovered(player)` |
| MedicalTool.GiveEffectsTo, consumable found | `metabolism::medical::apply` | `OnHealingItemUse(tool, player)`; non-null: no effects (the item is still used) |
| ResearchTable.DoResearch past checks | `deployable::farm::bench` | `OnItemResearch(table, item, player)` |
| BuildingBlock.CanChangeToGrade / CanAffordUpgrade start | `building::hammer` | `CanChangeGrade` / `CanAffordUpgrade(player, block, grade, skin)`; a `bool` is the answer |
| BasePlayer.ShouldDropActiveItem start / PlayerBelt.DropActive, item found | `combat::wounded`, `combat::death::drop_active` | `CanDropActiveItem(player)` (a `bool`), `OnPlayerDropActiveItem(player, item)` (non-null: kept) |
| ItemCrafter.CancelTask, task cancelled | `craft::crafter::cancel_task` | `OnItemCraftCancelled(task, crafter)` |
| BaseMelee.PlayerAttack, HitInfo loaded | `melee::player_attack_checked` | `OnMeleeAttack(player, info)`; damage in place; non-null: no attack |
| FireBall.DoRadialDamage, per target | `weapons::fireball_damage` | `OnFireBallDamage(fireball, entity, info)`; damage in place |
| SupplySignal.Explode / CargoPlane.Update drop / UpdateDropPosition end | `events::supply_signal`, `events::cargo_plane` | `OnCargoPlaneSignaled(plane, signal)`, `OnSupplyDropDropped(drop, plane)`, `OnAirdrop(plane, position)` (plane not yet spawned: may be skipped) |
| CargoShip.StartEgress, not egressing | `events::cargo::loot::start_egress` | `OnCargoShipEgress(ship)`; non-null: no egress |
| CargoShip.StartHarborApproach start / OnArrivedAtHarbor end / LeaveHarbor end | `events::cargo::harbor` | `OnCargoShipHarborApproach(ship, null)` (non-null: no approach), `OnCargoShipHarborArrived(ship)`, `OnCargoShipHarborLeave(ship)` |
| PatrolHelicopterAI.PlayerVisible / ValidRocketTarget start | `events::heli::targets::player_visible`, `heli::strafe::valid_rocket_target` | `CanHelicopterTarget(ai, player)`, `CanHelicopterStrafeTarget(ai, player)`; a `bool` is the answer (`ai` = the heli's `myAI`, added on first use) |
| BradleyAPC.VisibilityTest, past the range checks | `events::bradley::targets::visibility_test` | `CanBradleyApcTarget(apc, entity)`; a `bool` is the answer |
| AutoTurret.ObjectVisible start (player turrets, NPC sentries) | `autoturret::scan::object_visible`, `clocks::sentry::scan::object_visible` | `CanBeTargeted(target, turret)`; a `bool` is the answer (`true` keeps the peek index) |
| VendingMachine.CanOpenLootPanel | `deployable::display::vending::open_shop` | `CanUseVending(player, vm)`; a `bool` is the answer |
| Chat.Broadcast start (the original, under Harmony) | `conn::chat::broadcast_unrouted` | `OnServerMessage(message, username, color, userId)`; non-null: not sent |
| ConsoleNetwork.OnClientCommand, before the run | `conn::console::on_client_command` (connections with a player) | `OnClientCommand(connection, command)`; non-null: not run |
| BaseMelee.CLProject end, the item released | `weapons::throw::cl_project` | `OnMeleeThrown(player, item)` (item = a copy under the server's uid) |
| FireBall.TryToSpread, the child made / FlameThrower.FlameTick, the fireball made | `weapons::fireball`, `weapons::flame_tick` | `OnFireBallSpread(fireball, child)` (spawned, creator set, as vanilla), `OnFlameThrowerBurn(flamethrower, fireball)` (vanilla: before `Spawn`; ours after it: effects queue either way) |
| VendingMachine.DoTransaction, after the index and distance checks | rsf-deploy `VendingEnv::on_transaction` → `interact_hooks::vending_transaction` | `OnVendingTransaction(vm, buyer, sellOrderId, n, null)`; a `bool` is returned |
| VendingMachine.DoTransaction, per sold part before RecordSaleAnalytics | rsf-deploy `VendingEnv::can_purchase` → `interact_hooks::can_purchase_item` | `CanPurchaseItem(buyer, item, null, vm, null)` (item = the part; a split part is already off the stock, and `give_sold` gives that one); non-null: DoTransaction returns its `bool` (else false), `transactionActive` left set |
| IOEntity.UpdateFromInput start; AutoTurret.SetIsOnline once `online != IsOn()` | rsf-io `HostHooks` on `Io::hooks`, lent by `io::plugin_hooks::scope` while subscribed (the world moves into a locked cell the hooks and `ServerEnv` share; an overlapping lock panics) | `OnInputUpdate(entity, inputAmount, inputSlot)` (overrides that skip base: none), `OnTurretToggle(turret)`; non-null: the method returns |
| ExcavatorSignalComputer.RequestSupplies: last in its ready check; after the plane spawns | `events::excavator_signal::request_supplies` | `OnExcavatorSuppliesRequest(computer, player)` (non-null: nothing), `OnExcavatorSuppliesRequested(computer, player, plane)` |
| MiningQuarry.ProcessResources, the item created | `deployable::quarry::tick` `to_hopper` → `gather::give::through_hook` | `OnQuarryGather(quarry, item)`; item changed in place; non-null: removed, the quarry stays on |
| BearTrap / Landmine.ObjectEntered, armed | rsf-deploy `TrapEnv::on_trigger` | `OnTrapTrigger(trap, gameObject)`; non-null: nothing |
| HelicopterTurret.InFiringArc start / SetTarget start | `events::heli::guns` | `CanBeTargeted(target, gun)` (a `bool` is the answer), `OnHelicopterTarget(gun, target)` (non-null: not set); the gun = the heli AI's `leftGun`/`rightGun`, added on first use |
| DudTimedExplosive.Explode, the dud roll passed | `weapons::explosive::dud::explode` | `OnExplosiveDud(explosive)`; non-null: it explodes |
| MLRS.Fire, checks passed / end | `vehicle::mlrs::fire` | `OnMlrsFire(mlrs, player)` (non-null: no fire), `OnMlrsFired(mlrs, player)` |
| BaseProjectile.StartReload, after VerifyClientRPC (opj: ProcessStartReload, a later build's) | `guns::reload::start_reload` | `OnWeaponReload(weapon, player)`; non-null: no reload |
| AutoTurret.InitiateStartup / InitiateShutdown, the state changing | `io::turret::run_effect` (the online/offline sound rsf-io queued) | `OnTurretStartup(turret)`, `OnTurretShutdown(turret)`: after the graph step, so non-null cancels nothing |
| Planner.PayForPlacement start | `building::build::do_build` (after OnEntityBuilt: ours pays last) | `OnPayForPlacement(player, planner, construction)`; non-null: nothing taken |
| CodeLock.TryLock / TryUnlock, KeyLock.Lock / RPC_Unlock: after CanInteract and the lock state, before the whitelist/permission | `base::code_lock`, `base::key_lock` | `CanLock(player, lock)`, `CanUnlock(player, lock)`; non-null: nothing |
| CodeLock.RPC_ChangeCode end | `base::code_lock::change_code` | `OnCodeChanged(player, lock, code, isGuest)` |
| Door.RPC_KnockDoor end / DoorKnocker.Knock end | `base::door` | `OnDoorKnocked(door or knocker, player)` |
| StashContainer.RPC_HideStash end | `deployable::display::misc::hide_stash` | `OnStashHidden(stash, player)` |
| PressButton.RPC_Press, MixingTable.SVSwitch, HotAirBalloon.EngineSwitch start | `deployable::electric::controls`, `deployable::farm::bench`, `vehicle::engine::boat` | `OnButtonPress`, `OnMixingTableToggle`, `OnHotAirBalloonToggle` (entity, player); non-null: nothing |
| HackableLockedCrate.HackProgress, the hack done / MLRS.EndFiring end | `loot::hackable`, `vehicle::mlrs::fire` | `OnCrateHackEnd(crate)`, `OnMlrsFiringEnded(mlrs)` |
| SleepingBag.Rename after the read / VendingMachine.RPC_UpdateShopName, admin passed | `base::bag_rpc`, `deployable::display::vending_admin` | `CanRenameBed(player, bag, name)`, `OnVendingShopRename(vm, name, player)`; non-null: unchanged |
| VendingMachine.RPC_Broadcast, the flag set | as above (after the marker update: vanilla before it) | `OnToggleVendingBroadcast(vm, player)` |
| PatrolHelicopterAI.CanStrafe / CanUseNapalm start (before the draw) | `events::heli::targets` | `CanHelicopterStrafe(ai)`, `CanHelicopterUseNapalm(ai)`; a `bool` is the answer |
| BasePlayer.EndSleeping, asleep | `entity::player::end_sleeping` | `OnPlayerSleepEnd(player)`; non-null: stays asleep |
| TerrainMeta.PostSetupComponents | `plugins::boot`, before the save's OnEntitySpawned | `OnTerrainInitialized()` |
| PlayerLoot.SendUpdate, the player valid | `loot::panel::send_update` | `OnLootNetworkUpdate(loot)` (the player's PlayerLoot, `entitySource` set); non-null: nothing sent |
| PlayerInventory.SendUpdatedInventoryInternal, before the send (main: LocalPlayer; belt: Everyone; wear: LocalPlayer, then EveryoneButLocal) | `entity::inventory::server_update_by` | `OnInventoryNetworkUpdate(inventory, container, update, type, mode)`; the plugin's edit of `update` is what goes out (a deserialized copy, re-serialized only if changed; at most 64 KiB more); non-null: nothing sent |
| DropUtil.DropItems after its guards (a LootContainer, or one item) | `loot::on_died` | `OnContainerDropItems(container)` (the storage proxy's `inventory`, every item in it); edits apply at once; non-null: nothing drops, DoServerDestroy frees the items |
| BradleyAPC.Initialize start (in ServerInit) | `events::bradley::server_init` | `OnBradleyApcInitialize(apc)`; non-null: destinations stay zero |
| DroppedItem.OnDroppedOn, both items present | `item_physics::merge::on_dropped_on` | `CanCombineDroppedItem(into, dropped)` (each proxy's `item` = the server's, with its uid); non-null: no merge |
| BasePlayer.Kick end (admin kicks/bans, AntiHack, unresponsive, invalid rotation) | `conn::kick_player` | `OnPlayerKicked(player, reason, false)` |
| RCON listener OnMessage start | `rcon::run_command` (sim thread) | `IOnRconMessage(ip, json)` → OnRconMessage, OnRconCommand; non-null: dropped |
| Mannequin.Server_RequestSwap after the dead check / Server_ChangePose after CanBuild | `MannequinEnv::plugin_refuses` (rsf-deploy) | `CanMannequinSwap`, `CanMannequinChangePose` (mannequin, player); non-null: nothing |
| BaseProjectile.TryReloadMagazine start | `guns::load::try_reload_magazine` | `OnMagazineReload(gun, owner.inventory, owner)`; non-null: no reload |
| SprayCan.CreateSpray, before the decal | `deployable::signs::spray::create_spray` | `OnSprayCreate(can, position, rotation)`; non-null: none made |
| ComputerStation.BeginControllingBookmark: camera checked / old one released / end | `deployable::electric::computer_rpc` | `OnBookmarkControl(station, player, name, camera)` (non-null: no control), `OnBookmarkControlEnded(station, player, old)`, `OnBookmarkControlStarted(station, player, name, camera)` |
| ComputerStation.StopControl start / end | `deployable::electric::computer::stop_control` | `OnBookmarkControlEnd` (non-null: no stop), `OnBookmarkControlEnded` (station, player, camera) |
| PowerCounter.SERVER_SetTarget / ToggleDisplayMode start (Oxide reads the first value before CanBuild) | `deployable::electric::controls` | `OnCounterTargetChange(counter, player, amount)`, `OnCounterModeToggle(counter, player, on)`; non-null: nothing |
| Deployer.DoDeploy after its reads | `base::deployer::do_deploy` | `CanDeployItem(player, deployer, entityId)`; non-null: nothing |
| BaseCombatEntity/BasePlayer.MarkHostileFor start | `combat::state::mark_hostile_for` | `OnEntityMarkHostile(entity, duration)`; non-null: not marked |
| HackableLockedCrate.SetWasDropped end | `loot::hackable::set_was_dropped` | `OnCrateDropped(crate)` (an entity without a network id yet fires none) |
| RPC_Server MaxDistance / IsVisible / FromOwner .Test, after the null checks | `rpc_surface::guards` (dispatch's conditionals, and `guards::test`/`test_named` for a port's inline guard) | `OnEntityDistanceCheck`, `OnEntityVisibilityCheck`, `OnEntityFromOwnerCheck` (ent, player, id, method[, max[, checkParent]]); a `bool` is the answer |
| VehicleEngineController.TryStartEngine, CanRunEngine passed / end; MotorRowboat.EngineToggle(true), fuel passed / flags set | `rsf_vehicle::engine` / `boat::engine_toggle` → `Env::engine_hook` → `interact_hooks::engine` | `OnEngineStart(vehicle, player)` (non-null: not started), `OnEngineStarted(vehicle, player)`; the rowboat passes `GetDriver()` |
| VehicleEngineController.FinishStartingEngine end; StopEngine past `IsOff` / end | as above | `OnEngineStartFinished(vehicle)`, `OnEngineStop(vehicle)` (non-null: keeps running), `OnEngineStopped(vehicle)` |
| PlayerInventory.CanWearItem start (the wear container's `canAcceptItem`) | `Containers::move_to_container_gated` (`Gate::wear`, answered before CanAcceptItem in `settle_accept`) | `CanWearItem(inventory, item, targetSlot, player)`; a `bool` replaces vanilla's check |
| PlayerInventory.CanEquipItem start (the belt's `canAcceptItem`) | as CanWearItem (`Gate::wear` on a belt container) | `CanEquipItem(inventory, item, targetSlot, player)`; a `bool` replaces vanilla's NotAllowedInBelt check |
| Item.CanStack start, in MoveToContainer's two stack tests | `Containers::move_to_container_gated` (`Gate::stacks`, answered with CanWearItem's); other CanStack callers (oven slots, loot merge, dropped items, RPC split checks) fire none | `CanStackItem(item, targetItem)`; a `bool` replaces vanilla's answer |
| Item.LoseCondition once `hasCondition` (Oxide's IOnLoseCondition) | `entity::held::owner_item_lose_condition` (weapons, tools, torches, keycards, boomboxes), `item_mod` consume, `combat::protection` armour, `io::fuse`/`grid_decay`, MLRS dashboard, RF frequency (`plugins::item_hooks::lose_condition`) | `OnLoseCondition(item, ref amount)`; the amount the plugins leave is lost |
| AutoTurret.RemoveSelfAuthorize / ClearList / SERVER_Peacekeeper / SERVER_AttackAll, checks passed | `deployable::electric::turret` | `OnTurretDeauthorize` / `OnTurretClearList` / `OnTurretModeToggle(turret, player)`; non-null: nothing |
| EngineSwitch.StartEngine / StopEngine, the parent a quarry | `deployable::quarry::switch_rpc` | `OnQuarryToggle(quarry, player)`; non-null: nothing |
| BasePlayer.CreateCorpse end | `combat::corpse::create` | `OnPlayerCorpseSpawned(player, corpse)` |
| CardReader.ServerCardSwiped, the card's item the player's | `deployable::electric::card_reader` | `OnCardSwipe(reader, keycard, player)`; non-null: no grant/fail |
| Elevator.RequestMoveLiftTo start; ElevatorLift.Server_RaiseLowerFloor after its reads | `deployable::elevator::lift` | `OnElevatorMove(elevator, floor)`, `OnElevatorButtonPress(lift, player, target, relative)`; non-null: nothing |
| BasePlayer.ApplyFallDamageFromVelocity, the fraction non-zero | `combat::fall` | `OnPlayerLand(player, fraction)`; non-null: no damage |
| BaseProjectile.CLProject after the projectile loop (Oxide's ProcessCLProject) | `guns::fire::cl_project` | `OnWeaponFired(gun, player, ItemModProjectile, ProjectileShoot)`; the RPC's bytes, deserialized by the host |
| LiquidContainer.SVDrink once CanConsume | `liquid::water::sv_drink_container` | `OnPlayerDrink(player, container)`; non-null: no drink |
| NPCPlayer.CreateCorpse after Spawn, before the clear and ApplyLoot | `npc::corpse::create_corpse` (subscribed: the loot goes in after the hook, on the spawned corpse) | `OnCorpsePopulate(npc, corpse)`; a BaseCorpse return skips the populate; container edits apply at once |
| BaseOven.FindBurnable start | `rsf_deploy::ovens::find_burnable` → `OvenEnv::on_find_burnable` → `action_hooks::find_burnable` | `OnFindBurnable(oven)`; a returned Item is the fuel (one outside the oven: none) |
| ResearchTable.DoResearch once not researching | `deployable::farm::bench::do_research` | `CanResearchItem(player, targetItem)` (null without a slot-0 item); non-null: no research |
| PatrolHelicopter.Hurt start | `events::heli::hits::hurt` | `OnPatrolHelicopterTakeDamage(heli, info)`; damage scaled in place, non-null: no hurt |
| PatrolHelicopter / BradleyAPC.OnDied, each crate once its fireball is set | `events::{heli,bradley}::death::on_died` | `OnCrateSpawned(heli or bradley, crate)` |
| CH47HelicopterAIController.DropCrate start | `events::ch47::crew::drop_crate` | `OnHelicopterDropCrate(ch47)` |
| BasePlayer.OnReceiveTick after the input flip | `entity::tick` (OnPlayerInput moved after the receiving-snapshot check, as vanilla's index 28) | `OnPlayerTick(player, PlayerTick, wasPlayerStalled)` (stall tracking not ported: false); non-null ends the tick |
| TriggeredEventPrefab.RunEvent start (EventSchedule.Trigger's pick) | `events::schedule::trigger` → `event_hooks::event_trigger` | `OnEventTrigger(eventPrefab)`: one TriggeredEventPrefab per (schedule, target), named the schedule's prefab path; non-null: no event |
| BasePlayer.ShouldNetworkTo start; BaseNetworkable.ShouldNetworkTo once BaseEntity's `limitNetworking` check passed (a held entity asks for its player) | `entity::save::should_network_to` (every caller but SendEntityUpdates' send, asked at its gather) → `net_hooks::can_network_to` | `CanNetworkTo(entity, player)`; a `bool` answers, replacing the group check too |
| Item.SplitItem past its amount checks | `plugins::stack_hooks::item_split` at MoveItem (player, deposit), ItemCmd drop, the loot moves (box, corpse, sleeper, oven), vending's take, ItemContainer.Take (`stack_hooks::take_split`: a dry run on a copy finds the one split, as vanilla splits mid-scan before removing anything; `item::take::splitter` applies it) | `OnItemSplit(item, split_Amount)`; a returned Item replaces the split: the source keeps what the plugin left (+ what did not fit), the part = its itemid, amount, skin, condition (name and other fields: vanilla's) |
| Item.MaxStackable end | MoveItem's clamp, MoveToContainer's stack tests and Item.CanStack (`Gate::max_stack`), GetIdealPickupContainer (`Gate::max_stack_loose`, the player as holder), the box deposit's stacking, a loose item into a known loot container (`loot::move_to_gated` / `move_or_remove`: turret reload, quarry hopper, car storage, liquid containers' start; `stack_hooks::settle_max`), vending/mailbox stock (`vending_items::stock_gate`), boat fuel, a world item's collision enter (`stack_hooks::world_item_collided`), and a plugin's own `item.MaxStackable()` (stand-in `Impl/OxideHooks.cs`). Per call: a gate settles each distinct question once, then `stack_hooks::repeat_max` fires the settled run's repeats. Not in item contents, containers without an entity yet (corpses, drop bags, loot spawns), AddItem/IsFull/HasPartialStack | `OnMaxStackable(item)`; an int replaces the max |
| SurveyCharge.Explode per created item, before its drop | `deployable::quarry::survey::throw_piece` (the charge as it was before its kill) | `OnSurveyGather(surveyCharge, item)`; the item changed in place |
| TriggerBase.OnEntityEnter before `entityContents.Add`; OnEntityLeave | `trigger_hooks::admit` in the turrets' TargetTrigger scans (`autoturret::scan`, `clocks::sentry::scan`) and the vehicles' TriggerHurtNotChild steps (`vehicle::hurt`); `trigger_hooks::moved` for a player's TriggerWorkbench (`craft::workbench::update_triggers`); TriggerParent's enter (after `Parent`) and leave (`parent::trigger`); the monuments' TriggerRadiation (players and NPCs by position) and TriggerSafeZone (collider overlap) per physics step (`plugins::zone_hooks`, only while subscribed; a killed entity leaves without a hook) | `OnEntityEnter(trigger, entity)`, `OnEntityLeave(trigger, entity)` (the host adds the trigger to the owner's GameObject; `SourceEntity` = the vehicle, `parentBench` = the bench; an entity-less trigger is one GameObject per kind and zone at its centre); enter non-null: kept out of a turret's / hurt trigger's contents until it leaves (workbench and parent go on: their overrides run after the base; radiation and safe zones go by position) |
| BaseNetworkable.ToStream for a connection, after `Save` | `entity::net_cache::plugin_saved` in `send_asked_snapshot`, when nothing is cached for the viewer; a cached send repeats the edit (`PluginSaved`) | `OnEntitySaved(entity, saveInfo)` (`msg` = the proto, `forConnection` = the viewer's); an edit of `msg` replaces it |
| ServerMgr.OnGiveUserInformation, the user read, before the protocol checks | `conn::handshake` → `plugins::client_auth` | `OnClientAuth(connection)`; a changed `username` is kept |
| ServerMgr.ClientReady, each client info before `info.Set` | `conn::ready` → `plugins::set_info` | `OnPlayerSetInfo(connection, key, value)` (the proxy's connection once one exists) |
| Planner.CanAffordToPlace for a construction, owner known | `building::planner::do_build_msg` → `hooks::can_afford_to_place` | `CanAffordToPlace(player, planner, construction)`; a `bool` answers |
| BasePlayer.EnablePlayerCollider, before its enabled guard | ServerInit and RespawnAt (`entity::respawn`), a loaded sleeper (`persist::sleeper`), players present at boot (`hooks::spawned_before_boot`) → `player_hooks::enable_player_collider`; a spawned player-type NPC (`npc::spawn::spawned`); Start/EndSleeping fire only (the collider is on) | `OnPlayerColliderEnable(player, collider)`; non-null: no colliders |
| Gen2 SenseComponent.CanTarget end (IOnNpcTarget) | `animal::brain::npc_target::ask` before each sense pass (near ids + target), FindTarget and Hurt; the answer reaches rsf-ai as `Facts::plugin_refused` | `OnNpcTarget(npc, target)`; non-null: not a target |
| LootFill.DelayFill, its StorageContainer present | `loot::fill::delay_fill` → `player_hooks::loot_fill` | `OnLootSpawn(lootFill)`; non-null: no fill |

## Coverage audit (2026-11-18, Rust.opj × top-500)

`out/plugins24/hook-audit.py <Rust.opj> <plugins dir> <fired.txt> <out.tsv>` (fired = the `hooks!`
names plus RsfHost's `CallHook` names; RustCore's I-hook re-emits are folded in) →
`out/plugins24/hook-audit.tsv` (hook, source hook, top-500 subscribers, fired, category, vanilla
methods). Subscribers = plugins declaring a method of the hook's name.

- 747 plugin-visible hooks; 352 have a top-500 subscriber. Fired: 239; of the subscribed, 220.
  Unfired subscriptions 202 (regenerate: `out/plugins32/audit.sh`: fired = the `hooks!`
  names + RsfHost's `CallHook` literals). The opj is a later build's: its injection points are
  read against 26139947's IL (`ProcessStartReload` = our build's `StartReload`).
- Fired elsewhere than vanilla's point: OnEntitySpawned (first network update), the container
  add/remove pair (after the message), CanAcceptItem (asked on a pre-move copy), OnTick (caught up at
  each step's end), OnServerUserSet/Remove (commands only; users loaded from cfg at boot are not in the host's
  `ServerUsers.users`, so unbanning one fires no OnUserUnbanned). The rest of the table: at the point.
- Not fired, ≥4 subscribers: OnMapMarkerAdded 5
  (no Server_AddMarker port), OnSamSiteTarget (no SamSite port), OnNpcConversationEnded,
  OnExcavatorGather (4 each). Partial sites (rows above): OnEntityEnter/Leave (turret, vehicle hurt,
  workbench, parent, monument radiation and safe-zone triggers; no comfort/temperature, ladder, water,
  no-respawn zone), OnNpcTarget (Gen2 animals; not HumanNPC, BaseNpc, WildlifeHazard, BoatAI),
  OnMaxStackable (not item contents, ownerless containers, AddItem/IsFull/HasPartialStack). OnCorpsePopulate fires at NPCPlayer's
  CreateCorpse only; its Gen2 State_Dead.StartRagdoll site is not wired. At 3: OnEntityReskin (no
  reskin port), OnRecyclerToggle (no Recycler.SVSwitch port); 1–2: the tsv, e.g. OnCardSwipe (no
  ServerCardSwiped port), OnTurretToggle (SetIsOnline is in rsf-io, no host callback).
  rsf-deploy hooks go through a defaulted env method (`VendingEnv::on_transaction`,
  `TrapEnv::on_trigger`, `MannequinEnv::plugin_refuses`): the vector harness keeps the default.

Item hooks pass a `HookItem` (id, amount, skin) in and out. The host creates an Item from it, and
the server applies what comes back: a new item id creates a new item, and amount 0 means nothing
is given. The `ResourceDispenser` argument is a component on the entity proxy, with `gatherType`
set. CanBuild's `Construction` carries `prefabID` and `fullName`; its `Target` carries `valid`,
`entity`, `position` and `player`. CanMoveItem's item is the player proxy's, or for a loot item
one built from its `HookItem` with the server's uid and no parent (not the container mirror's). A team hook's `PlayerTeam` is read from the server by id (`HookAbi.value2`).

Gaps: OnTeamMemberPromote and OnTeamDisband/Disbanded fire only while the (new or last) leader's
player entity exists, since a hook needs an entity; CanMoveItem's loot item has no `parent`.
The container hooks fire after the message's handler, not inside Insert/Remove (a container has
no world), and only where ours goes through `ItemContainer::insert`/`remove`; corpses', shop
fronts' customer and mailbox containers fire none. A corpse's `containers` are mirrored
(RsfHost/ContainerSync.cs, id `net id | (slot + 1) << 56`, `plugins::view::corpse_slot`): plugin
edits reach `PlayerCorpse`. OnItemUse at containers'
UseItem: `item_hooks::item_use_in` (turret ammo, vehicle turret reload, torpedoes and other
storage ammo, vehicle fuel, quarry diesel, coop eggs, fuse passthrough, fertilizer), and
`item_use_loose` for a craft's taken ingredients and the cupboard's upkeep payment
(`privilege::pay::take_and_use`; the amount is the whole taken item).
CanAcceptItem: a move asks an `item::gate::Gate`; `settle_accept` first runs the move on a copy
until it asks nothing new, firing each question on the world as it was before the move (vanilla
asks mid-move), then the real move reads the answers. Single-container deposits (ovens, swaps,
lockers, racks) ask once (`accepts_into`); locker and rack moves pass no player.

Decay (`privilege::decay::hurt_decay`) and the patrol heli's `Hurt` reach `base_hurt`, so they fire
OnEntityTakeDamage. A player's health set outside Hurt fires OnPlayerHealthChange. Non-player
setters outside Hurt fire no hook (horse/siege decay ticks, sign decor wear, traps' repair).
A plugin's `TOD_Sky.Cycle` write lands on `TodClock` (`plugins/effects.rs`).
