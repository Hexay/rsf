//! Mannequin: poses (the `PoseIndex` sync var), the clothing swap with a player, its item filter
//! and Save.

use serde_json::Value;

use crate::env::{Env, can_build, traced};

/// `Mannequin.MannequinFlags.IsEquipping` (`Reserved1`).
pub const IS_EQUIPPING: i32 = 0x80;
/// `Mannequin.BACKPACK_SLOT_INDEX`
const BACKPACK_SLOT: i32 = 7;
/// `clothingBuffer` / `lockerBuffer` length.
const BUFFER: i32 = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Mannequin {
    pub id: u64,
    pub flags: i32,
    /// `PoseIndex`
    pub pose: i32,
    /// `AvailablePoses.Length`
    pub poses: i32,
    /// `inventory.capacity`
    pub capacity: i32,
}

/// Where a swapped item goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum To {
    /// The mannequin's inventory.
    Mannequin,
    Wear,
    Main,
}

pub trait MannequinEnv: Env {
    /// The player's wear slot `i`: (uid, itemid).
    fn wear(&mut self, player: u64, i: i32) -> Option<(u64, i32)>;
    /// The mannequin inventory's slot `i`: (uid, itemid).
    fn slot(&mut self, m: u64, i: i32) -> Option<(u64, i32)>;
    fn remove_from_container(&mut self, uid: u64);
    /// `MoveToContainer` of a loose item (`slot` -1: any).
    fn move_to(&mut self, uid: u64, m: u64, player: u64, to: To, slot: i32) -> bool;
    fn drop(&mut self, m: u64, uid: u64);
    /// `info.category == ItemCategory.Attire`
    fn is_attire(&mut self, itemid: i32) -> bool;
    /// `info.ItemModWearable?.blockFromMannequin`
    fn block_from_mannequin(&mut self, itemid: i32) -> bool;
    /// The `ItemModWearable`'s target occupation (over, under).
    fn wearable(&mut self, itemid: i32) -> Option<(i32, i32)>;
    /// `Item.IsBackpack()`
    fn is_backpack(&mut self, itemid: i32) -> bool;
    /// StorageContainer.ItemFilter (`onlyAcceptCategory`).
    fn category_ok(&mut self, m: u64, itemid: i32) -> bool;
    /// `CanBeLooted(player) && !player.IsDead()`
    fn can_loot(&mut self, m: u64, player: u64) -> bool;
    /// `GetLock()` refuses (`!OnTryToOpen`): the caller toasts ContainerLocked.
    fn lock_refuses(&mut self, m: u64, player: u64) -> bool;
    fn toast_locked(&mut self, player: u64);
    /// `Effect.server.Run(EquipSound, player, spine3)` / `(ChangePoseSound, position)`.
    fn effect(&mut self, m: u64, player: u64, equip: bool);
    /// A flag change through `StartSetFlags(SendNetworkUpdate)`.
    fn set_flag(&mut self, m: &mut Mannequin, flag: i32, on: bool);
    fn invoke(&mut self, m: u64, method: &'static str, delay: f32);
    /// The `CanMannequinSwap` (`swap`) / `CanMannequinChangePose(m, player)` plugin hooks:
    /// true = a plugin refused.
    fn plugin_refuses(&mut self, _m: u64, _player: u64, _swap: bool) -> bool {
        false
    }
    /// `QueueSyncVar(0)` after `PoseIndex` changed.
    fn queue_pose(&mut self, m: u64);
}

/// port: Mannequin.Server_ChangePose — the next pose (wrapping) for a player who can build.
pub fn change_pose(env: &mut dyn MannequinEnv, m: &mut Mannequin, player: u64) {
    traced(env, "Mannequin.Server_ChangePose", m.id, &[], |env| {
        if player == 0 || !can_build(env, player) || env.plugin_refuses(m.id, player, false) {
            return;
        }
        let mut n = m.pose + 1;
        if n >= m.poses {
            n = 0;
        }
        if n != m.pose {
            m.pose = n;
            env.queue_pose(m.id);
        }
        env.effect(m.id, player, false);
    })
}

/// port: Mannequin.Server_RequestSwap — swap clothes with the player, then `IsEquipping` for 1.5 s.
pub fn request_swap(env: &mut dyn MannequinEnv, m: &mut Mannequin, player: u64) {
    traced(env, "Mannequin.Server_RequestSwap", m.id, &[], |env| {
        if m.flags & IS_EQUIPPING != 0 || player == 0 || !env.can_loot(m.id, player) || env.plugin_refuses(m.id, player, true) {
            return;
        }
        if env.lock_refuses(m.id, player) {
            env.toast_locked(player);
        } else if swap_player_inventory_with_container(env, m, player) {
            env.effect(m.id, player, true);
            env.set_flag(m, IS_EQUIPPING, true);
            env.invoke(m.id, "ClearEquipping", 1.5);
        }
    })
}

/// port: Mannequin.ClearEquipping
pub fn clear_equipping(env: &mut dyn MannequinEnv, m: &mut Mannequin) {
    traced(env, "Mannequin.ClearEquipping", m.id, &[], |env| env.set_flag(m, IS_EQUIPPING, false))
}

/// port: Mannequin.FilterItems
fn filter_items(env: &mut dyn MannequinEnv, itemid: i32) -> bool {
    !env.block_from_mannequin(itemid)
}

/// port: Mannequin.SwapPlayerInventoryWithContainer (with FilterItems) — wear slot k and the
/// mannequin's slot k trade places (into the mannequin through its `ItemFilter`, no player); what
/// can't go back is dropped.
pub fn swap_player_inventory_with_container(env: &mut dyn MannequinEnv, man: &Mannequin, player: u64) -> bool {
    let m = man.id;
    let mut clothing = [None; BUFFER as usize];
    let mut locker = [None; BUFFER as usize];
    for i in 0..BUFFER {
        if let Some((uid, itemid)) = env.wear(player, i)
            && filter_items(env, itemid)
        {
            env.remove_from_container(uid);
            clothing[i as usize] = Some((uid, itemid));
        }
    }
    for j in 0..BUFFER {
        if let Some((uid, itemid)) = env.slot(m, j)
            && filter_items(env, itemid)
        {
            env.remove_from_container(uid);
            locker[j as usize] = Some((uid, itemid));
        }
    }
    let mut result = false;
    for k in 0..BUFFER {
        if let Some((uid, itemid)) = locker[k as usize] {
            result = true;
            if !env.is_attire(itemid) || !env.move_to(uid, m, player, To::Wear, k) {
                env.drop(m, uid);
            }
        }
        if let Some((uid, itemid)) = clothing[k as usize] {
            result = true;
            let back = item_filter(env, man, 0, itemid, k) && env.move_to(uid, m, player, To::Mannequin, k);
            if !back && !env.move_to(uid, m, player, To::Wear, k) && !env.move_to(uid, m, player, To::Main, -1) {
                env.drop(m, uid);
            }
        }
    }
    result
}

/// port: Mannequin.ItemFilter (ItemModWearable.CanExistWith).
/// port: Mannequin.IsBackpackSlot
/// port: Mannequin.CanAcceptItem
pub fn item_filter(env: &mut dyn MannequinEnv, m: &Mannequin, player: u64, itemid: i32, target: i32) -> bool {
    let args = [("player", Value::from(player)), ("targetSlot", Value::from(target))];
    traced(env, "Mannequin.ItemFilter", m.id, &args, |env| {
        if !env.category_ok(m.id, itemid) {
            return false;
        }
        if env.is_backpack(itemid) != ((target - BACKPACK_SLOT) % 14 == 0) || env.block_from_mannequin(itemid) {
            return false;
        }
        let Some((over, under)) = env.wearable(itemid) else { return false };
        for i in 0..m.capacity {
            if let Some((_, other)) = env.slot(m.id, i)
                && let Some((o, u)) = env.wearable(other)
                && (over & o != 0 || under & u != 0)
                && target != i
            {
                return false;
            }
        }
        true
    })
}

/// `ProtoBuf.Mannequin.ClothingItem`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ClothingSave {
    pub item_id: i32,
    pub skin: u64,
    pub uid: u64,
    /// `instanceData?.dataInt ?? 0`
    pub reserved_int_0: i32,
}

/// port: Mannequin.Save — every inventory item in list order.
pub fn save_mannequin(items: impl IntoIterator<Item = ClothingSave>) -> Vec<ClothingSave> {
    crate::env::mark("Mannequin.Save");
    items.into_iter().collect()
}
