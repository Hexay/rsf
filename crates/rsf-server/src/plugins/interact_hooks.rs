//! Oxide hooks on a player's interactions: doors, signs, vending, stashes, bags, code locks,
//! medical tools, research, the hammer's grade checks (docs/server/PLUGINS-HOOKS.md). As `hooks`:
//! each starts with its `subscribed` bit; a `bool` return = a plugin returned non-null (the
//! vanilla method returns). Slots: dotnet/RsfHost/InteractHooks.cs.

use bevy_ecs::prelude::*;
use rsf_plugins::{Args, Hook, HookItem, subscribed};

use super::hooks::{call, call_out};

/// `hook(e, other)`: OnDoorClosed, OnRotateVendingMachine, OnVendingShopOpened, CanHideStash,
/// OnSpinWheel, OnVehiclePush, OnPlayerRevive, OnHealingItemUse,
/// OnMlrsFire, OnTrapTrigger, OnWeaponReload, OnMagazineReload (gun, owner: the source is the
/// owner's inventory), CanMannequinSwap, CanMannequinChangePose.
pub fn pair(world: &mut World, hook: Hook, e: Entity, other: Entity) -> bool {
    subscribed(hook) && call(world, hook, e, Some(other), Args::default())
}

/// `hook(e, other)` with a string in `text`: CanRenameBed(player, bag, name) (SleepingBag.Rename
/// after the read), OnVendingShopRename(vm, name, player) (RPC_UpdateShopName, the admin check
/// passed); non-null: unchanged.
pub fn text(world: &mut World, hook: Hook, e: Entity, other: Entity, text: &str) -> bool {
    subscribed(hook) && call(world, hook, e, Some(other), Args { text, ..Args::default() })
}

/// `hook(e, other)` whose `bool` is the answer: CanUpdateSign, CanAdministerVending, CanUseVending,
/// the targeting checks (CanHelicopterTarget, CanHelicopterStrafeTarget, CanBradleyApcTarget,
/// CanBeTargeted).
pub fn answer(world: &mut World, hook: Hook, e: Entity, other: Entity) -> Option<bool> {
    if !subscribed(hook) {
        return None;
    }
    call_out(world, hook, e, Some(other), Args::default()).1
}

/// CanBeTargeted(target, gun) — start of HelicopterTurret.InFiringArc (`ints` = [left, 1]: the
/// heli's door gun); a `bool` is the answer.
pub fn heli_gun_can_target(world: &mut World, heli: Entity, left: bool, target: Entity) -> Option<bool> {
    if !subscribed(Hook::CanBeTargeted) {
        return None;
    }
    call_out(world, Hook::CanBeTargeted, target, Some(heli), Args { ints: [i32::from(left), 1, 0], ..Args::default() }).1
}

/// OnHelicopterTarget(gun, target) — start of HelicopterTurret.SetTarget (`ints[0]` = left);
/// non-null: the target is not set.
pub fn heli_gun_target(world: &mut World, heli: Entity, left: bool, target: Entity) -> bool {
    subscribed(Hook::OnHelicopterTarget)
        && call(world, Hook::OnHelicopterTarget, heli, Some(target), Args { ints: [i32::from(left), 0, 0], ..Args::default() })
}

/// `hook(e)` whose `bool` is the answer: CanDropActiveItem(player) (start of
/// BasePlayer.ShouldDropActiveItem), CanHelicopterStrafe / CanHelicopterUseNapalm(heli AI) (start
/// of PatrolHelicopterAI.CanStrafe / CanUseNapalm, before their draws); OnCrateDropped(crate)
/// (end of HackableLockedCrate.SetWasDropped, the answer unused).
pub fn answer_one(world: &mut World, hook: Hook, e: Entity) -> Option<bool> {
    if !subscribed(hook) {
        return None;
    }
    call_out(world, hook, e, None, Args::default()).1
}

/// OnPlayerDropActiveItem(player, item) — PlayerBelt.DropActive, the item found (by uid).
pub fn player_drop_active_item(world: &mut World, player: Entity, uid: u64) -> bool {
    subscribed(Hook::OnPlayerDropActiveItem)
        && call(world, Hook::OnPlayerDropActiveItem, player, None, Args { value: uid, ..Args::default() })
}

/// OnSignUpdated(sign, player[, textureIndex]) — end of Signage/PhotoFrame.UpdateSign (frame:
/// Signage's only).
pub fn sign_updated(world: &mut World, sign: Entity, player: Entity, frame: Option<i32>) {
    if subscribed(Hook::OnSignUpdated) {
        let ints = [frame.unwrap_or(0), i32::from(frame.is_some()), 0];
        call(world, Hook::OnSignUpdated, sign, Some(player), Args { ints, ..Args::default() });
    }
}

/// OnBuyVendingItem(vm, player, sellOrderId, numberOfTransactions) — VendingMachine.BuyItem,
/// the request read.
pub fn buy_vending_item(world: &mut World, vm: Entity, player: Entity, index: i32, count: i32) -> bool {
    subscribed(Hook::OnBuyVendingItem)
        && call(world, Hook::OnBuyVendingItem, vm, Some(player), Args { ints: [index, count, 0], ..Args::default() })
}

/// OnVendingTransaction(vm, player, sellOrderId, numberOfTransactions, null) —
/// VendingMachine.DoTransaction after the index and distance checks; a `bool` is returned.
pub fn vending_transaction(world: &mut World, vm: Entity, player: Entity, index: i32, count: i32) -> Option<bool> {
    if !subscribed(Hook::OnVendingTransaction) {
        return None;
    }
    call_out(world, Hook::OnVendingTransaction, vm, Some(player), Args { ints: [index, count, 0], ..Args::default() }).1
}

/// CanPurchaseItem(buyer, item, null, vm, null) — VendingMachine.DoTransaction per sold part,
/// before RecordSaleAnalytics; `item` = that part. Non-null: DoTransaction returns its `bool`, else false.
pub fn can_purchase_item(world: &mut World, vm: Entity, player: Entity, item: &crate::item::Item) -> Option<bool> {
    let mut h = HookItem { item_id: item.itemid, amount: item.amount, skin: item.skin };
    let (handled, value) = call_out(world, Hook::CanPurchaseItem, vm, Some(player), Args { item: Some(&mut h), value: item.uid, ..Args::default() });
    handled.then(|| value.unwrap_or(false))
}

/// CanAssignBed(player, bag, targetPlayerId) — SleepingBag.AssignToFriend, the target read.
pub fn can_assign_bed(world: &mut World, player: Entity, bag: Entity, target: u64) -> bool {
    subscribed(Hook::CanAssignBed) && call(world, Hook::CanAssignBed, player, Some(bag), Args { value: target, ..Args::default() })
}

/// `hook(player, lock, code, isGuestCode)` of CodeLock.RPC_ChangeCode: CanChangeCode once the code
/// is accepted (non-null: unchanged), OnCodeChanged at the end.
pub fn change_code(world: &mut World, hook: Hook, player: Entity, lock: Entity, code: &str, guest: bool) -> bool {
    subscribed(hook) && call(world, hook, player, Some(lock), Args { text: code, ints: [i32::from(guest), 0, 0], ..Args::default() })
}

/// CanCombineDroppedItem(into, dropped) — DroppedItem.OnDroppedOn, both items present; `items` =
/// their items (uids in `value`, `value2`), set as the proxies' `item`. Non-null: no merge.
pub fn combine_dropped(world: &mut World, (into, a): (Entity, &crate::item::Item), (from, b): (Entity, &crate::item::Item)) -> bool {
    if !subscribed(Hook::CanCombineDroppedItem) {
        return false;
    }
    let hook = |i: &crate::item::Item| HookItem { item_id: i.itemid, amount: i.amount, skin: i.skin };
    let mut items = [hook(a), hook(b)];
    call(world, Hook::CanCombineDroppedItem, into, Some(from), Args { items: &mut items, value: a.uid, value2: b.uid, ..Args::default() })
}

/// OnSprayCreate(can, position, rotation) — SprayCan.CreateSpray before the decal is made
/// (`ints` = the rotation's Euler degrees as f32 bits); non-null: none made.
pub fn spray_create(world: &mut World, can: Entity, at: [f32; 3], euler: [f32; 3]) -> bool {
    subscribed(Hook::OnSprayCreate)
        && call(world, Hook::OnSprayCreate, can, None, Args { position: at, ints: euler.map(|d| d.to_bits() as i32), ..Args::default() })
}

/// ComputerStation's `hook(station, player, [bookmarkName,] controllable)` (`text` = the name;
/// empty: no name argument): BeginControllingBookmark's OnBookmarkControl (the camera checked;
/// non-null: no control), OnBookmarkControlEnded (the old camera released) and
/// OnBookmarkControlStarted (end); StopControl's OnBookmarkControlEnd (start; non-null: no stop)
/// and OnBookmarkControlEnded (end).
pub fn bookmark(world: &mut World, hook: Hook, station: Entity, player: Option<Entity>, name: &str, cam: Option<Entity>) -> bool {
    if !subscribed(hook) {
        return false;
    }
    let third = cam.and_then(|c| super::view::info(world, c));
    call(world, hook, station, player, Args { third, text: name, ..Args::default() })
}

/// `hook(e, other, n)` with `n` in `ints[0]`: OnCounterTargetChange(counter, player, amount) and
/// OnCounterModeToggle(counter, player, bool) — start of PowerCounter.SERVER_SetTarget /
/// ToggleDisplayMode, the message's first value read (before CanBuild); non-null: nothing.
/// CanDeployItem(player, deployer, entityId) uses `value` — Deployer.DoDeploy after its reads.
pub fn with_value(world: &mut World, hook: Hook, e: Entity, other: Entity, n: i32, value: u64) -> bool {
    subscribed(hook) && call(world, hook, e, Some(other), Args { ints: [n, 0, 0], value, ..Args::default() })
}

/// OnEntityMarkHostile(entity, duration) — start of BaseCombatEntity/BasePlayer.MarkHostileFor;
/// non-null: not marked.
pub fn mark_hostile(world: &mut World, e: Entity, duration: f32) -> bool {
    subscribed(Hook::OnEntityMarkHostile)
        && call(world, Hook::OnEntityMarkHostile, e, None, Args { position: [duration, 0.0, 0.0], ..Args::default() })
}

/// The engine hooks at `rsf_vehicle::engine::EngineHook`'s sites: OnEngineStart /
/// OnEngineStarted(vehicle, the starter, else `GetDriver()`), OnEngineStartFinished /
/// OnEngineStop / OnEngineStopped(vehicle). Non-null from Start/Stop cancels.
pub fn engine(world: &mut World, v: Entity, hook: rsf_vehicle::engine::EngineHook, player: Option<Entity>) -> bool {
    use rsf_vehicle::engine::EngineHook as E;
    let (h, starter) = match hook {
        E::Start => (Hook::OnEngineStart, true),
        E::Started => (Hook::OnEngineStarted, true),
        E::StartFinished => (Hook::OnEngineStartFinished, false),
        E::Stop => (Hook::OnEngineStop, false),
        E::Stopped => (Hook::OnEngineStopped, false),
    };
    if !subscribed(h) {
        return false;
    }
    let player = if starter { player.or_else(|| crate::vehicle::driver(world, v)) } else { None };
    call(world, h, v, player, Args::default())
}

/// OnItemResearch(table, item, player) — ResearchTable.DoResearch past its checks.
pub fn item_research(world: &mut World, table: Entity, player: Entity, mut item: HookItem, uid: u64) {
    if subscribed(Hook::OnItemResearch) {
        call(world, Hook::OnItemResearch, table, Some(player), Args { item: Some(&mut item), value: uid, ..Args::default() });
    }
}

/// CanResearchItem(player, targetItem) — ResearchTable.DoResearch once not researching, before its
/// checks (no item in slot 0: null). Non-null: no research.
pub fn can_research(world: &mut World, table: Entity, player: Entity) -> bool {
    if !subscribed(Hook::CanResearchItem) {
        return false;
    }
    let it = world.get::<crate::loot::LootInventory>(table).and_then(|i| i.0.slot(0).map(|ix| i.0.items[ix].clone()));
    let mut item = it.as_ref().map(|it| HookItem { item_id: it.itemid, amount: it.amount, skin: it.skin });
    let uid = it.map_or(0, |it| it.uid);
    call(world, Hook::CanResearchItem, table, Some(player), Args { item: item.as_mut(), value: uid, ..Args::default() })
}

/// CanChangeGrade(player, block, grade, skin) — start of BuildingBlock.CanChangeToGrade;
/// CanAffordUpgrade(player, block, grade, skin) — start of BuildingBlock.CanAffordUpgrade. A
/// `bool` is the answer.
pub fn grade_check(world: &mut World, hook: Hook, player: Entity, block: Entity, grade: i32, skin: u64) -> Option<bool> {
    if !subscribed(hook) {
        return None;
    }
    call_out(world, hook, player, Some(block), Args { ints: [grade, 0, 0], value: skin, ..Args::default() }).1
}
