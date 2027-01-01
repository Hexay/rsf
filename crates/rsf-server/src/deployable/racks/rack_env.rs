//! [`WorldEnv`] as `rsf_deploy::racks::RackEnv`: the rack's inventory, the player's containers,
//! held-entity magazines (`guns`), client RPCs. A rack's slots live in its `Restored` record's
//! `weaponRack` (the Save form): [`with_rack`] loads them, runs the port and stores them back.

use bevy_ecs::prelude::*;
use rsf_deploy::racks::{Ammo, MountConfig, Rack, RackDef, RackEnv, RackItem, SavedSlot, Where};
use rsf_proto::generated::protobuf::{WeaponRack as ProtoRack, WeaponRackItem};

use super::env::{Loc, WorldEnv};
use crate::deployable::ctx::{self, Args};
use crate::entity::inventory::PlayerInventory;
use crate::entity::saved::Restored;
use crate::entity::{NetId, NetIndex};
use crate::guns::magazine::{Magazine, ammo_def, item_ammo_count, set_ammo_count, weapon_fields};
use crate::item::moves::{BELT, MAIN, WEAR};
use crate::loot::LootInventory;
use crate::truth::ItemDefinitions;

pub fn rack_def(world: &World, e: Entity) -> Option<RackDef> {
    let [kind, capacity, grid_x, grid_y, custom] = ctx::prefab(world, e)?.fields.base.weapon_rack?;
    Some(RackDef { kind, capacity, grid_x, grid_y, custom })
}

fn slot_of(p: &WeaponRackItem) -> SavedSlot {
    SavedSlot {
        item_id: p.item_id,
        skin: p.skinid,
        inventory_slot: p.inventory_slot,
        grid_slot_index: p.grid_slot_index,
        rotation: p.rotation,
        ammo_count: p.ammo_count,
        ammo_max: p.ammo_max,
        ammo_id: p.ammo_id,
        condition: p.condition,
        ammo_types: p.ammo_types,
        reload_time: p.reload_time,
    }
}

fn proto_of(s: &SavedSlot) -> WeaponRackItem {
    WeaponRackItem {
        item_id: s.item_id,
        skinid: s.skin,
        grid_slot_index: s.grid_slot_index,
        inventory_slot: s.inventory_slot,
        ammo_count: s.ammo_count,
        ammo_max: s.ammo_max,
        ammo_id: s.ammo_id,
        condition: s.condition,
        rotation: s.rotation,
        ammo_types: s.ammo_types,
        reload_time: s.reload_time,
    }
}

/// The rack inventory's (itemid, skin) at `position`.
fn item_at(world: &World, e: Entity, position: i32) -> Option<(i32, u64)> {
    let c = &world.get::<LootInventory>(e)?.0;
    c.slot(position).map(|i| (c.items[i].itemid, c.items[i].skin))
}

/// The record's `weaponRack` (the used slots, as [`with_rack`] stores them) with WeaponRack.Save's
/// item id and skin from the inventory now.
pub fn saved_rack(world: &World, e: Entity) -> Option<ProtoRack> {
    rack_def(world, e)?;
    let stored = world.get::<Restored>(e)?.0.weapon_rack.as_deref().map_or(&[][..], |w| &w.items[..]);
    let items = stored
        .iter()
        .map(|p| {
            let (item_id, skinid) = item_at(world, e, p.inventory_slot).unwrap_or((0, 0));
            WeaponRackItem { item_id, skinid, ..p.clone() }
        })
        .collect();
    Some(ProtoRack { items })
}

/// `f` on `e`'s rack (its `weaponRack` loaded as WeaponRack.Load does), the slots saved back.
pub fn with_rack<R>(world: &mut World, e: Entity, f: impl FnOnce(&mut WorldEnv, &mut Rack) -> R) -> Option<R> {
    let def = rack_def(world, e)?;
    let saved: Vec<SavedSlot> = world.get::<Restored>(e)?.0.weapon_rack.as_ref().map(|w| w.items.iter().map(slot_of).collect()).unwrap_or_default();
    let mut r = Rack::new(ctx::net_id(world, e), def);
    let mut env = WorldEnv::new(world);
    r.load(&mut env, &saved);
    let out = f(&mut env, &mut r);
    env.finish(e);
    let items = r.save(|p| item_at(world, e, p)).iter().map(proto_of).collect();
    if let Some(mut rec) = world.get_mut::<Restored>(e) {
        rec.0.weapon_rack = Some(Box::new(ProtoRack { items }));
    }
    Some(out)
}

impl WorldEnv<'_> {
    fn weapon(&mut self, uid: u64) -> Option<Entity> {
        let held = self.item_of(uid)?.held_entity;
        self.world.resource::<NetIndex>().0.get(&NetId(held)).copied()
    }

    /// `Item.ammoCount` of a rack item after its magazine changed (`MarkDirty`).
    fn sync_item_ammo(&mut self, uid: u64) {
        let Some(Loc::In(rack)) = self.locate(uid) else { return };
        let Some(held) = self.item_of(uid).map(|i| i.held_entity) else { return };
        let n = item_ammo_count(self.world, held);
        if let Some(mut c) = self.world.get_mut::<LootInventory>(rack)
            && let Some(i) = c.0.find(uid)
        {
            c.0.items[i].ammo_count = n;
            c.0.dirty = true;
        }
    }
}

impl RackEnv for WorldEnv<'_> {
    fn mount_config(&mut self, itemid: i32) -> Option<MountConfig> {
        self.truth().mount.get(&itemid).cloned()
    }

    fn item_exists(&mut self, itemid: i32) -> bool {
        self.world.resource::<ItemDefinitions>().get(itemid).is_some()
    }

    /// `Server.Era` None: every item is allowed.
    fn item_allowed(&mut self, _itemid: i32) -> bool {
        true
    }

    fn rack_item(&mut self, rack: u64, position: i32) -> Option<RackItem> {
        let c = &self.world.get::<LootInventory>(self.entity(rack)?)?.0;
        let item = c.slot(position).map(|i| c.items[i].clone())?;
        Some(WorldEnv::rack_item(self, &item))
    }

    fn item(&mut self, uid: u64) -> Option<RackItem> {
        let item = self.item_of(uid)?;
        Some(WorldEnv::rack_item(self, &item))
    }

    fn ammo(&mut self, uid: u64) -> Option<Ammo> {
        let w = self.weapon(uid)?;
        let (m, f) = (*self.world.get::<Magazine>(w)?, weapon_fields(self.world, w)?);
        // GetReloadDuration without an owner: GetAvailableAmmo is the magazine's contents
        let reload_duration = if f.fractional_reload {
            let n = (m.capacity - m.contents).min(m.contents);
            f.reload_start_duration + f.reload_end_duration + f.reload_fraction_duration * n as f32
        } else {
            f.reload_time
        };
        Some(Ammo { ammo_item: m.ammo_type, contents: m.contents, capacity: m.capacity, ammo_types: m.ammo_types, reload_duration })
    }

    fn move_to_rack(&mut self, rack: u64, uid: u64) -> bool {
        let Some(r) = self.entity(rack) else { return false };
        let Some((item, loc)) = self.take(uid) else { return false };
        let pos = item.position;
        match self.put(item, r, -1) {
            Ok(()) => true,
            Err(item) => {
                self.restore(item, loc, pos);
                false
            }
        }
    }

    fn move_to_player(&mut self, uid: u64, player: u64, to: Where, slot: i32) -> bool {
        let Some(p) = self.entity(player) else { return false };
        let Some((item, loc)) = self.take(uid) else { return false };
        let pos = item.position;
        let c = match to {
            Where::Wear => WEAR,
            Where::Belt => BELT,
            Where::Main => MAIN,
        };
        match self.give(item, p, c, slot) {
            Ok(()) => true,
            Err(item) => {
                self.restore(item, loc, pos);
                false
            }
        }
    }

    fn remove_from_container(&mut self, uid: u64) {
        if let Some((item, loc)) = self.take(uid) {
            self.loose.push((item, loc));
        }
    }

    fn drop(&mut self, rack: u64, uid: u64) {
        let Some(r) = self.entity(rack) else { return };
        if let Some((item, _)) = self.take(uid) {
            self.drop_from(r, item);
        }
    }

    fn held_item(&mut self, player: u64) -> Option<u64> {
        self.world.get::<PlayerInventory>(self.entity(player)?)?.active().map(|i| i.uid)
    }

    /// `PlayerInventory.GetAnyBackpack`: the wear container's backpack slot.
    fn backpack(&mut self, player: u64) -> Option<RackItem> {
        let inv = self.world.get::<PlayerInventory>(self.entity(player)?)?;
        let c = &inv.containers.0[WEAR];
        let item = c.slot(7).map(|i| c.items[i].clone())?;
        Some(WorldEnv::rack_item(self, &item))
    }

    /// BaseProjectile.UnloadAmmo: the contents back to the player in stacks.
    fn unload_ammo(&mut self, uid: u64, player: u64) {
        let (Some(p), Some(w)) = (self.entity(player), self.weapon(uid)) else { return };
        let Some(m) = self.world.get::<Magazine>(w).copied() else { return };
        if !weapon_fields(self.world, w).is_some_and(|f| f.can_unload_ammo) || m.contents <= 0 {
            return;
        }
        set_ammo_count(self.world, w, 0);
        self.sync_item_ammo(uid);
        ctx::update_now(self.world, w);
        let stack = self.world.resource::<ItemDefinitions>().get(m.ammo_type).map_or(1, |d| d.stackable.max(1));
        let mut left = m.contents;
        while left > 0 {
            let n = left.min(stack);
            crate::guns::ammo::give_to_player(self.world, p, m.ammo_type, n);
            left -= n;
        }
    }

    /// LoadWeaponAmmo's middle: a snowball stands for the snowball gun's own ammo.
    fn reload_with(&mut self, uid: u64, player: u64, ammo_id: i32) -> Option<i32> {
        use crate::guns::snowball_gun::{AMMO_ITEM, INVENTORY_ITEM};
        let p = self.entity(player)?;
        let w = self.weapon(uid)?;
        let defs = self.world.resource::<ItemDefinitions>();
        let snowball = defs.by_name(INVENTORY_ITEM).is_some_and(|d| d.itemid == ammo_id);
        let ammo_id = if snowball { defs.by_name(AMMO_ITEM)?.itemid } else { ammo_id };
        let m = *self.world.get::<Magazine>(w)?;
        if !ammo_def(self.world, ammo_id)?.is_ammo(m.ammo_types) {
            return None;
        }
        if ammo_id != m.ammo_type && m.contents > 0 {
            crate::guns::ammo::give_to_player(self.world, p, m.ammo_type, m.contents);
            set_ammo_count(self.world, w, 0);
        }
        if let Some(mut mag) = self.world.get_mut::<Magazine>(w) {
            mag.ammo_type = ammo_id;
        }
        crate::guns::load::try_reload_magazine(self.world, p, w, -1);
        self.sync_item_ammo(uid);
        Some(ammo_id)
    }

    fn client_rpc(&mut self, rack: u64, player: u64, name: &'static str, args: &[i64]) {
        let (Some(r), Some(p)) = (self.entity(rack), self.entity(player)) else { return };
        let mut a = Args::new();
        for (i, &v) in args.iter().enumerate() {
            // SetActiveBeltSlot(position, ItemId uid)
            a = if name == "SetActiveBeltSlot" && i == 1 { a.u64(v as u64) } else { a.i32(v as i32) };
        }
        ctx::rpc_player(self.world, r, p, name, a);
    }

    fn do_removes(&mut self) {
        crate::item::removes::do_removes(self.world);
    }

    fn send_network_update_immediate(&mut self, rack: u64) {
        if let Some(r) = self.entity(rack) {
            ctx::update_now(self.world, r);
        }
    }
}
