//! Oxide hooks on a player's interactions: doors, signs, vending, stashes, bags, code locks,
//! medical tools, research, the hammer's grade checks (docs/server/PLUGINS-HOOKS.md). As `hooks`:
//! each starts with its `subscribed` bit; a `bool` return = a plugin returned non-null (the
//! vanilla method returns). Slots: dotnet/RsfHost/InteractHooks.cs.

use bevy_ecs::prelude::*;
use rsf_plugins::{Args, Hook, HookItem, subscribed};

use super::hooks::{call, call_out};

/// `hook(e, other)`: OnDoorClosed, OnRotateVendingMachine, OnVendingShopOpened, CanHideStash,
/// OnSpinWheel, OnVehiclePush, OnPlayerRevive, OnHealingItemUse, CanCombineDroppedItem,
/// OnMlrsFire, OnTrapTrigger, OnWeaponReload.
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
/// of PatrolHelicopterAI.CanStrafe / CanUseNapalm, before their draws).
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

/// CanAssignBed(player, bag, targetPlayerId) — SleepingBag.AssignToFriend, the target read.
pub fn can_assign_bed(world: &mut World, player: Entity, bag: Entity, target: u64) -> bool {
    subscribed(Hook::CanAssignBed) && call(world, Hook::CanAssignBed, player, Some(bag), Args { value: target, ..Args::default() })
}

/// `hook(player, lock, code, isGuestCode)` of CodeLock.RPC_ChangeCode: CanChangeCode once the code
/// is accepted (non-null: unchanged), OnCodeChanged at the end.
pub fn change_code(world: &mut World, hook: Hook, player: Entity, lock: Entity, code: &str, guest: bool) -> bool {
    subscribed(hook) && call(world, hook, player, Some(lock), Args { text: code, ints: [i32::from(guest), 0, 0], ..Args::default() })
}

/// OnItemResearch(table, item, player) — ResearchTable.DoResearch past its checks.
pub fn item_research(world: &mut World, table: Entity, player: Entity, mut item: HookItem, uid: u64) {
    if subscribed(Hook::OnItemResearch) {
        call(world, Hook::OnItemResearch, table, Some(player), Args { item: Some(&mut item), value: uid, ..Args::default() });
    }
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
