//! `RidableHorse`'s seats, flag reactions, towing, containers and `HorseModifiers`' save/load
//! (docs/server/VEHICLES.md § Horses). Towables, toasts and `BaseModifiers` are the engine's
//! ([`HorseEnv`]).

use crate::Vehicle;
use crate::flags::{RESERVED3, RESERVED9, RESERVED10, RESERVED12, RESERVED13, RESERVED14};
use crate::inventory::{CONTENTS_GENERIC, ContainerSpec, InventoryEnv};
use crate::math::{V3, dot};

/// The towed entity (`ITowing`) as the horse sees it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Towable {
    pub towing_allowed: bool,
    /// `TowAnchor.transform.forward`
    pub anchor_forward: V3,
    /// `TowEntity.net.ID`
    pub tow_entity: u64,
}

pub trait HorseEnv: InventoryEnv {
    /// `InvokeRepeating(method, delay, repeat)`
    fn invoke_repeating(&mut self, ent: u64, method: &'static str, delay: f32, repeat: f32);
    /// `RidableHorse.TowDetach()`
    fn tow_detach(&mut self, ent: u64);
    /// `OnRagdollStartServer()` (`true`) / `OnRagdollEndServer()`.
    fn on_ragdoll(&mut self, ent: u64, start: bool);
    /// `UpdateMountFlags()` (the vehicle's override).
    fn update_mount_flags(&mut self, v: &mut Vehicle);
    /// A `FlagsUpdateMode.Local` scope's dispose: `OnFlagsChanged(old, flags)` when they differ, no send.
    fn close_local_flags_scope(&mut self, v: &mut Vehicle, old: i32);
    /// `towableEntity` (`None`: null).
    fn towable(&mut self, ent: u64) -> Option<Towable>;
    /// `towableEntity = BaseNetworkable.serverEntities.Find(id) as ITowing`
    fn find_towable(&mut self, ent: u64, id: u64);
    /// `TowAnchor.forward`
    fn tow_anchor_forward(&mut self, ent: u64) -> V3;
    /// `ShowToast(GameTip.Styles.Error, phrase, false)`
    fn show_error_toast(&mut self, player: u64, phrase: &'static str);
    /// `ClientRPC(NetworkGroup(name), NetworkableId)`
    fn client_rpc_net_id(&mut self, ent: u64, name: &'static str, id: u64);
    /// `towingAttachment.AttachTo(towableEntity)`
    fn towing_attach(&mut self, ent: u64);
    /// `BaseModifiers.RemoveAll()`, `Add(Modifier)`, `All`.
    fn modifiers_remove_all(&mut self, ent: u64);
    fn modifiers_add(&mut self, ent: u64, m: Modifier);
    fn modifiers_all(&mut self, ent: u64) -> Vec<Modifier>;
}

/// port: RidableHorse.GetSeatCapacity()
pub fn seat_capacity(flags: i32) -> i32 {
    if flags & RESERVED10 != 0 {
        2
    } else if flags & RESERVED9 != 0 {
        1
    } else {
        0
    }
}

/// port: RidableHorse.ServerFlagsChanged(Flags,Flags)
pub fn server_flags_changed(env: &mut dyn HorseEnv, ent: u64, old: i32, next: i32) {
    if old & RESERVED3 != 0 && next & RESERVED3 != 0 {
        let delay = env.random_range(1.0, 2.0);
        env.invoke_repeating(ent, "RidableHorse.EatFromHitch", delay, 2.0);
    }
    if next & RESERVED13 != 0 && next & RESERVED14 != 0 {
        env.tow_detach(ent);
    }
    let (was, is) = (old & RESERVED12 != 0, next & RESERVED12 != 0);
    if !was && is {
        env.on_ragdoll(ent, true);
    } else if was && !is {
        env.on_ragdoll(ent, false);
    }
}

/// port: RidableHorse.SetSeatCount(Int32) — the `Local` scope closes after the send.
pub fn set_seat_count(env: &mut dyn HorseEnv, v: &mut Vehicle, count: i32) {
    let old = v.flags;
    v.flags &= !(RESERVED9 | RESERVED10);
    match count {
        1 => v.flags |= RESERVED9,
        2 => v.flags |= RESERVED10,
        _ => {}
    }
    let num = v.flags;
    env.update_mount_flags(v);
    if num == v.flags && old != v.flags {
        env.send_network_update(v.id);
    }
    env.close_local_flags_scope(v, old);
}

/// port: RidableHorse.TowAttach(BasePlayer)
pub fn tow_attach(env: &mut dyn HorseEnv, ent: u64, towing_entity_id: &mut u64, requester: Option<u64>) {
    let Some(t) = env.towable(ent).filter(|t| t.towing_allowed) else {
        return;
    };
    if dot(env.tow_anchor_forward(ent), t.anchor_forward) <= 0.5 {
        if let Some(p) = requester {
            env.show_error_toast(p, "horse_tow_error");
        }
        return;
    }
    *towing_entity_id = t.tow_entity;
    env.client_rpc_net_id(ent, "CLIENT_SetTowId", t.tow_entity);
    env.towing_attach(ent);
    env.invoke(ent, "RidableHorse.TowAttach:towingTrigger.SetActive(false)", 0.0);
}

/// port: RidableHorse.ValidateTowableEntity()
pub fn validate_towable_entity(env: &mut dyn HorseEnv, ent: u64, towing_entity_id: &mut u64) {
    match env.towable(ent) {
        Some(t) => *towing_entity_id = t.tow_entity,
        None => env.find_towable(ent, *towing_entity_id),
    }
}

/// The horse's inventory prefab fields.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct InventoryDef {
    pub allowed_contents: i32,
    pub only_allowed_item: Option<i32>,
    pub max_stack_size: i32,
    pub equipment_slots: i32,
    pub num_storage_slots: i32,
}

/// port: RidableHorse.CreateInventory(Boolean,Int32)
pub fn create_inventory(env: &mut dyn HorseEnv, ent: u64, def: &InventoryDef, give_uid: bool, slots: i32) -> u64 {
    let spec = ContainerSpec {
        entity_owner: ent,
        allowed_contents: if def.allowed_contents == 0 { CONTENTS_GENERIC } else { def.allowed_contents },
        only_allowed_item: Some(def.only_allowed_item),
        max_stack_size: def.max_stack_size,
        slots,
        give_uid,
        on_item_added_removed: Some("RidableHorse.OnItemAddedOrRemoved"),
        on_dirty: Some("RidableHorse.OnInventoryDirty"),
    };
    env.create_container(&spec)
}

/// port: RidableHorse.LoadContainer(LoadInfo) — `saved`: `info.msg.horse`'s `(equipmentContainer,
/// storageContainer)` presence (`None`: no `horse`); the missing-container warnings are not ported.
pub fn load_container(env: &mut dyn HorseEnv, def: &InventoryDef, equipment: Option<u64>, storage: Option<u64>, from_disk: bool, saved: Option<(bool, bool)>) {
    let Some((eq_saved, st_saved)) = saved.filter(|_| from_disk) else {
        return;
    };
    if let Some(c) = equipment.filter(|_| eq_saved) {
        env.load_container(c, "horse.equipmentContainer");
        env.set_capacity(c, def.equipment_slots);
    }
    if let Some(c) = storage.filter(|_| st_saved) {
        env.load_container(c, "horse.storageContainer");
        env.set_capacity(c, def.num_storage_slots);
    }
}

/// `Modifier.ModifierSource.Interaction`
pub const SOURCE_INTERACTION: i32 = 2;

/// A `Modifier` and its `ProtoBuf.Modifier` (same fields).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Modifier {
    pub ty: i32,
    pub source: i32,
    pub value: f32,
    pub duration: f32,
    pub time_remaining: f64,
}

/// port: HorseModifiers.Save(Boolean) — a disk save drops `Interaction` modifiers.
pub fn modifiers_save(env: &mut dyn HorseEnv, ent: u64, for_disk: bool) -> Vec<Modifier> {
    env.modifiers_all(ent).into_iter().filter(|m| !for_disk || m.source != SOURCE_INTERACTION).collect()
}

/// port: HorseModifiers.Load(HorseModifiers,Boolean) — `m`: the message's `modifiers` (`None`: null).
pub fn modifiers_load(env: &mut dyn HorseEnv, ent: u64, m: Option<&[Modifier]>, from_disk: bool) {
    env.modifiers_remove_all(ent);
    for x in m.unwrap_or_default() {
        if !from_disk || x.source != SOURCE_INTERACTION {
            env.modifiers_add(ent, *x);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seat_capacity_prefers_the_double_saddle() {
        assert_eq!(seat_capacity(RESERVED9 | RESERVED10), 2);
        assert_eq!(seat_capacity(RESERVED9), 1);
        assert_eq!(seat_capacity(0), 0);
    }
}
