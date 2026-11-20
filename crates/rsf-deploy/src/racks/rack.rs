//! WeaponRack's item side: mounting a weapon (or a backpack) into a grid cell, giving one or all
//! back, swapping with the held weapon, unloading and loading ammo, the inventory filter and the
//! removal callback. The engine moves items and owns held entities and magazines.

use serde_json::Value;

use super::{MountConfig, Rack, Where};
use crate::env::{Env, traced};

/// An item as the rack reads it.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct RackItem {
    pub uid: u64,
    pub itemid: i32,
    pub position: i32,
    /// `conditionNormalized` (1 without condition).
    pub condition_normalized: f32,
    /// `IsBackpack()` (the definition's Backpack flag).
    pub backpack: bool,
    /// The definition has an `ItemModBackpack`.
    pub backpack_mod: bool,
    /// `contents.itemList.Count` (0 without contents).
    pub contents: i32,
}

/// The item's held `BaseProjectile.primaryMagazine` and `GetReloadDuration()`.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Ammo {
    /// `ammoType.itemid` (0: none).
    pub ammo_item: i32,
    pub contents: i32,
    pub capacity: i32,
    /// `definition.ammoTypes`.
    pub ammo_types: i32,
    pub reload_duration: f32,
}

pub trait RackEnv: Env {
    /// `WorldModelRackMountConfig.GetForItemDef` (`itemid` 0: null definition → none).
    fn mount_config(&mut self, itemid: i32) -> Option<MountConfig>;
    /// `ItemManager.FindItemDefinition(itemid) != null`.
    fn item_exists(&mut self, itemid: i32) -> bool;
    /// `ItemDefinition.IsAllowed(EraRestriction.Default)`.
    fn item_allowed(&mut self, itemid: i32) -> bool;
    /// `inventory.GetSlot(position)` of rack `rack`.
    fn rack_item(&mut self, rack: u64, position: i32) -> Option<RackItem>;
    /// The item `uid` wherever it is now.
    fn item(&mut self, uid: u64) -> Option<RackItem>;
    /// The held entity's magazine of item `uid` (none: no held `BaseProjectile`).
    fn ammo(&mut self, uid: u64) -> Option<Ammo>;
    /// `item.MoveToContainer(rack.inventory, -1, allowStack: false)`.
    fn move_to_rack(&mut self, rack: u64, uid: u64) -> bool;
    /// `item.MoveToContainer(player.inventory.<to>, slot)`.
    fn move_to_player(&mut self, uid: u64, player: u64, to: Where, slot: i32) -> bool;
    /// `item.RemoveFromContainer()`.
    fn remove_from_container(&mut self, uid: u64);
    /// `item.Drop(inventory.dropPosition, inventory.dropVelocity)` of the rack's item.
    fn drop(&mut self, rack: u64, uid: u64);
    /// `player.GetHeldEntity()?.GetItem()`.
    fn held_item(&mut self, player: u64) -> Option<u64>;
    /// `player.inventory.GetAnyBackpack()`.
    fn backpack(&mut self, player: u64) -> Option<RackItem>;
    /// `BaseProjectile.UnloadAmmo(item, player)`.
    fn unload_ammo(&mut self, uid: u64, player: u64);
    /// LoadWeaponAmmo's middle: the definition (snowball redirect), `IsAmmo`, the old ammo back to
    /// the player, `ammoType` and `TryReloadMagazine`. The loaded ammo id, `None`: refused.
    fn reload_with(&mut self, uid: u64, player: u64, ammo_id: i32) -> Option<i32>;
    /// `ClientRPC(RpcTarget.Player(name, player), args…)` (ints; `SetActiveBeltSlot`'s second is
    /// the item uid).
    fn client_rpc(&mut self, rack: u64, player: u64, name: &'static str, args: &[i64]);
    fn do_removes(&mut self);
    fn send_network_update_immediate(&mut self, rack: u64);
}

fn int(v: i32) -> Value {
    Value::from(v)
}

/// port: WeaponRackSlot.SetAmmoDetails
fn set_ammo_details(env: &mut dyn RackEnv, r: &mut Rack, slot: usize, uid: u64) {
    let a = env.ammo(uid);
    let s = &mut r.slots[slot];
    s.ammo_def = 0;
    s.ammo_types = 0;
    s.ammo_item_id = 0;
    s.ammo_count = 0;
    s.ammo_max = 0;
    s.reload_time = 0.0;
    if let Some(a) = a {
        s.ammo_def = a.ammo_item;
        s.ammo_item_id = a.ammo_item;
        s.ammo_count = a.contents;
        s.ammo_max = a.capacity;
        s.ammo_types = a.ammo_types;
        s.reload_time = a.reload_duration;
    }
}

/// port: WeaponRackSlot.CanBeReloadedAtWeaponRack
fn can_be_reloaded(env: &mut dyn RackEnv, r: &Rack, slot: usize) -> bool {
    let def = r.slots[slot].item_def;
    def != 0 && env.mount_config(def).is_some_and(|c| c.can_reload)
}

/// port: WeaponRack.OnItemAddedOrRemoved — a removal clears used slots whose definition is gone
/// or no longer allowed.
pub fn on_item_added_or_removed(env: &mut dyn RackEnv, r: &mut Rack, added: bool) {
    let mut cleared = false;
    if !added {
        for i in 0..r.slots.len() {
            let s = r.slots[i];
            if s.used && (s.item_def == 0 || !env.item_allowed(s.item_def)) {
                r.clear_slot(env, i);
                cleared = true;
            }
        }
    }
    if cleared {
        env.send_network_update_immediate(r.id);
    }
}

/// port: WeaponRack.InventoryItemFilter (`ItemIsRackMountable`).
pub fn inventory_item_filter(env: &mut dyn RackEnv, itemid: i32) -> bool {
    env.mount_config(itemid).is_some()
}

/// port: WeaponRack.MountWeapon(Item,BasePlayer,int,int,bool).
/// port: WeaponRack.SetSlotItem
/// port: WeaponRackSlot.SetItem
pub fn mount_weapon(env: &mut dyn RackEnv, r: &mut Rack, uid: u64, player: u64, cell: i32, rotation: i32, send_update: bool) -> bool {
    let item = env.item(uid);
    let args = [("player", Value::from(player)), ("gridCellIndex", int(cell)), ("rotation", int(rotation)), ("sendUpdate", Value::from(send_update))];
    traced(env, "WeaponRack.MountWeapon", r.id, &args, |env| {
        let Some(item) = item else { return false };
        let Some(c) = env.mount_config(item.itemid) else { return false };
        if !r.can_accept_weapon_type(&c) || !r.cells_free(&c, cell, rotation, None) {
            return false;
        }
        if env.move_to_rack(r.id, uid)
            && let Some(now) = env.item(uid)
            && now.position >= 0
            && (now.position as usize) < r.slots.len()
        {
            let slot = now.position as usize;
            let def = env.rack_item(r.id, now.position).map_or(0, |i| i.itemid);
            let s = &mut r.slots[slot];
            s.inventory_index = now.position;
            s.grid_slot_index = cell;
            s.condition = now.condition_normalized;
            s.rotation = rotation;
            set_ammo_details(env, r, slot, uid);
            r.slots[slot].item_def = def;
            r.setup_slot(env, slot);
            env.client_rpc(r.id, player, "PlayMountSound", &[i64::from(item.itemid)]);
        }
        if send_update {
            env.do_removes();
            env.send_network_update_immediate(r.id);
        }
        true
    })
}

/// port: WeaponRack.MountWeapon(BasePlayer,int,int) — the held item (ReqMountWeapon).
pub fn mount_held(env: &mut dyn RackEnv, r: &mut Rack, player: u64, cell: i32, rotation: i32) {
    if let Some(uid) = env.held_item(player) {
        mount_weapon(env, r, uid, player, cell, rotation, true);
    }
}

/// port: WeaponRack.MountBackSlot — the backpack when it holds nothing.
pub fn mount_back_slot(env: &mut dyn RackEnv, r: &mut Rack, player: u64, cell: i32, rotation: i32) {
    if let Some(b) = env.backpack(player)
        && (!b.backpack_mod || b.contents <= 0)
    {
        mount_weapon(env, r, b.uid, player, cell, rotation, true);
    }
}

/// port: WeaponRack.GivePlayerWeapon — a backpack to the wear slot when none is worn, else the
/// belt (`belt` slot), main, or dropped.
pub fn give_player_weapon(env: &mut dyn RackEnv, r: &mut Rack, player: u64, mount: i32, belt: i32, try_hold: bool, send_update: bool) {
    let args = [("player", Value::from(player)), ("mountSlotIndex", int(mount)), ("playerBeltIndex", int(belt)),
        ("tryHold", Value::from(try_hold)), ("sendUpdate", Value::from(send_update))];
    traced(env, "WeaponRack.GivePlayerWeapon", r.id, &args, |env| {
        if player == 0 {
            return;
        }
        let Some(slot) = r.weapon_at(mount) else { return };
        let Some(item) = env.rack_item(r.id, r.slots[slot].inventory_index) else { return };
        r.clear_slot(env, slot);
        let mut moved = false;
        let mut hold = true;
        if item.backpack {
            hold = false;
            if item.backpack_mod && env.backpack(player).is_none() {
                moved = env.move_to_player(item.uid, player, Where::Wear, -1);
            }
        }
        if !moved {
            moved = env.move_to_player(item.uid, player, Where::Belt, belt);
        }
        if moved {
            on_item_added_or_removed(env, r, false);
            let now = env.item(item.uid).unwrap_or(item);
            if hold && ((try_hold && env.held_item(player).is_none()) || belt != -1) {
                env.client_rpc(r.id, player, "SetActiveBeltSlot", &[i64::from(now.position), item.uid as i64]);
            }
            env.client_rpc(r.id, player, "PlayGrabSound", &[i64::from(item.itemid)]);
        } else {
            if !env.move_to_player(item.uid, player, Where::Main, -1) {
                env.drop(r.id, item.uid);
            }
            on_item_added_or_removed(env, r, false);
        }
        if send_update {
            env.do_removes();
            env.send_network_update_immediate(r.id);
        }
    })
}

/// port: WeaponRack.GivePlayerAllWeapons — the chosen one first, then every used slot from the last.
pub fn give_player_all_weapons(env: &mut dyn RackEnv, r: &mut Rack, player: u64, mount: i32) {
    traced(env, "WeaponRack.GivePlayerAllWeapons", r.id, &[("player", Value::from(player)), ("mountSlotIndex", int(mount))], |env| {
        if player == 0 {
            return;
        }
        if let Some(s) = r.weapon_at(mount) {
            let cell = r.slots[s].grid_slot_index;
            give_player_weapon(env, r, player, cell, -1, true, true);
        }
        for i in (0..r.slots.len()).rev() {
            if r.slots[i].used {
                let cell = r.slots[i].grid_slot_index;
                give_player_weapon(env, r, player, cell, -1, false, true);
            }
        }
        env.do_removes();
        env.send_network_update_immediate(r.id);
    })
}

/// port: WeaponRack.UnloadWeapon
pub fn unload_weapon(env: &mut dyn RackEnv, r: &mut Rack, player: u64, mount: i32) {
    traced(env, "WeaponRack.UnloadWeapon", r.id, &[("player", Value::from(player)), ("mountSlotIndex", int(mount))], |env| {
        if player == 0 {
            return;
        }
        let Some(slot) = r.weapon_at(mount) else { return };
        if !can_be_reloaded(env, r, slot) {
            return;
        }
        let Some(item) = env.rack_item(r.id, r.slots[slot].inventory_index) else { return };
        let Some(a) = env.ammo(item.uid) else { return };
        env.unload_ammo(item.uid, player);
        set_ammo_details(env, r, slot, item.uid);
        env.send_network_update_immediate(r.id);
        env.client_rpc(r.id, player, "PlayAmmoSound", &[i64::from(a.ammo_item), 1]);
    })
}

/// port: WeaponRack.LoadWeaponAmmo (after the RPC reads `gridIndex`, `ammoItemId`).
pub fn load_weapon_ammo(env: &mut dyn RackEnv, r: &mut Rack, player: u64, grid: i32, ammo_id: i32) {
    let Some(slot) = r.weapon_at(grid) else { return };
    if !can_be_reloaded(env, r, slot) {
        return;
    }
    let Some(item) = env.rack_item(r.id, r.slots[slot].inventory_index) else { return };
    if env.ammo(item.uid).is_none() {
        return;
    }
    let Some(loaded) = env.reload_with(item.uid, player, ammo_id) else { return };
    set_ammo_details(env, r, slot, item.uid);
    env.send_network_update_immediate(r.id);
    env.client_rpc(r.id, player, "PlayAmmoSound", &[i64::from(loaded), 0]);
}

/// port: WeaponRack.SwapPlayerWeapon — the held weapon onto the nearest free placement around the
/// mounted one (which goes to the held one's belt slot).
pub fn swap_player_weapon(env: &mut dyn RackEnv, r: &mut Rack, player: u64, mut cell: i32, belt: i32, rotation: i32) {
    let Some(uid) = env.held_item(player) else { return };
    let Some(item) = env.item(uid) else { return };
    let Some(c) = env.mount_config(item.itemid) else { return };
    let Some(mounted) = r.weapon_at(cell) else { return };
    let mount = cell;
    if r.def.custom != 0 {
        cell = 0;
    }
    let best = r.best_placement(r.xy(cell), &c, rotation, Some(mounted));
    if best != -1 {
        env.remove_from_container(uid);
        give_player_weapon(env, r, player, mount, belt, false, false);
        mount_weapon(env, r, uid, player, best, rotation, false);
        env.do_removes();
        env.send_network_update_immediate(r.id);
    }
}
