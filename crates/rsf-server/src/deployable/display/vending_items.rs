//! [`WorldEnv`]'s item side: stacks as the port sees them, `MoveToContainer`, the machine's
//! container (each change → `OnInventoryDirty`) and the buyer's inventory.

use bevy_ecs::prelude::*;
use rsf_deploy::vending::{Condition, Stack, on_inventory_dirty};

use super::vending_env::WorldEnv;
use crate::deployable::ctx;
use crate::entity::NetIds;
use crate::entity::inventory::PlayerInventory;
use crate::farming::entity_of;
use crate::gather::give::{GiveReason, give_item};
use crate::guns::magazine::Magazine;
use crate::item::gate::Gate;
use crate::item::moves::{BELT, MAIN, WEAR};
use crate::item::{Item, ItemContainer};
use crate::loot::LootInventory;
use crate::truth::ItemDefinitions;

/// The part CanPurchaseItem split off, for the `give_sold` that follows it.
#[derive(Resource)]
pub(super) struct SoldPart(pub Item);

pub fn stack_of(world: &World, i: &Item) -> Stack {
    let def_max = world.resource::<ItemDefinitions>().get(i.itemid).and_then(|d| d.max_condition);
    let gun = entity_of(world, i.held_entity).and_then(|e| world.get::<Magazine>(e));
    Stack {
        uid: i.uid,
        itemid: i.itemid,
        amount: i.amount,
        position: i.position,
        skin: i.skin,
        condition: i.condition.map(|(c, m)| Condition { condition: c, max: m, def_max: def_max.unwrap_or(m) }),
        stackable: i.stackable,
        // every item's volume is 0 in items.json, never above `maxCurrencyVolume`
        volume: 0,
        attachments: i.contents.as_deref().filter(|c| c.capacity > 0 && c.flags & SHOW_SLOTS_ON_ICON != 0).map(|c| (c.items.iter().map(|a| a.itemid).collect(), c.capacity)),
        magazine: gun.map(|m| (m.contents, m.ammo_type)),
        ..Default::default()
    }
}

/// `ItemContainer.Flag.ShowSlotsOnIcon`
const SHOW_SLOTS_ON_ICON: i32 = 0x20;

/// `Item.MoveToContainer(container, -1)`: the highest-position stack with room, the rest again;
/// else the first free slot.
pub fn move_into(c: &mut ItemContainer, defs: &ItemDefinitions, item: Item) -> Result<(), Item> {
    move_into_gated(c, defs, item, &mut Gate::open())
}

/// [`move_into`] with OnMaxStackable's answers ([`WorldEnv::stock_gate`]).
pub fn move_into_gated(c: &mut ItemContainer, defs: &ItemDefinitions, mut item: Item, gate: &mut Gate) -> Result<(), Item> {
    if c.blacklist.contains(&item.itemid) {
        return Err(item);
    }
    loop {
        let cr: &ItemContainer = c;
        let fits = |s: &&Item, gate: &mut Gate| s.itemid == item.itemid && {
            let max = gate.max_stack(cr, s);
            s.can_stack(defs, max, &item) && s.amount < max
        };
        let target = cr.items.iter().filter(|s| fits(s, gate)).map(|s| s.position).max();
        let Some(p) = target else {
            item.position = -1;
            return c.insert(item);
        };
        let Some(i) = c.items.iter().position(|s| s.position == p) else { return Err(item) };
        let max = gate.max_stack(c, &c.items[i]);
        let s = &mut c.items[i];
        let n = (max - s.amount).min(item.amount);
        s.amount += n;
        item.amount -= n;
        c.dirty = true;
        if item.amount <= 0 {
            return Ok(());
        }
    }
}

/// The OnMaxStackable answers for [`move_into_gated`] of `item` into `e`'s loot inventory.
pub fn stock_gate(world: &mut World, e: Entity, item: &Item) -> Gate {
    crate::plugins::stack_hooks::settle_max(world, e, |w, gate| {
        if let Some(inv) = w.get::<LootInventory>(e) {
            let _ = move_into_gated(&mut inv.0.clone(), w.resource::<ItemDefinitions>(), item.clone(), gate);
        }
    })
}

/// port: PlayerInventory.MoveItemsIntoContainer — into machine `vm`'s inventory.
#[crate::probe::hit]
pub fn move_items_into_container(world: &mut World, player: Entity, itemid: i32, mut amount: i32, vm: Entity) {
    let (buyer, m) = (crate::deployable::ctx::net_id(world, player), crate::deployable::ctx::net_id(world, vm));
    for c in [MAIN, BELT, WEAR] {
        let found: Vec<(u64, i32)> = world
            .get::<PlayerInventory>(player)
            .map(|i| i.containers.0[c].items.iter().filter(|i| i.itemid == itemid).map(|i| (i.uid, i.amount)).collect())
            .unwrap_or_default();
        for (uid, held) in found {
            if amount <= 0 {
                return;
            }
            let n = held.min(amount);
            let mut env = WorldEnv(world);
            let Some(item) = env.take_from_player(buyer, uid, n, n == held) else { continue };
            let mut gate = env.stock_gate(m, &item);
            match env.with_stock(m, |c, defs| move_into_gated(c, defs, item, &mut gate)) {
                Some(Err(back)) => take_back(world, player, c, uid, back),
                _ => {
                    amount -= n;
                    if c == WEAR && n == held {
                        crate::entity::player_inv_events::on_clothing_changed(world, player);
                    }
                }
            }
        }
    }
}

/// An item the machine refused: onto the stack it was split from, else whole into its old slot.
fn take_back(world: &mut World, player: Entity, container: usize, from: u64, back: Item) {
    let Some(mut inv) = world.get_mut::<PlayerInventory>(player) else { return };
    let c = &mut inv.containers.0[container];
    c.dirty = true;
    match c.find(from) {
        Some(i) => c.items[i].amount += back.amount,
        None => drop(c.insert(back)),
    }
}

impl WorldEnv<'_> {
    pub(super) fn entity(&self, id: u64) -> Option<Entity> {
        entity_of(self.0, id)
    }

    /// `ItemManager.Create`: the uid, then the held entity and contents (`item_create`).
    pub(super) fn new_item(&mut self, itemid: i32, amount: i32) -> Option<Item> {
        crate::item_create::create(self.0, itemid, amount)
    }

    /// `Item.Remove` of an item that left (or never reached) the machine: `ItemModEntity.OnRemove`
    /// kills its held entity.
    pub(super) fn kill_held(&mut self, held: u64) {
        if held != 0
            && let Some(e) = self.entity(held)
        {
            crate::entity::kill::kill(self.0, e);
        }
    }

    /// `f` on machine `m`'s container, then `OnInventoryDirty`.
    /// The OnMaxStackable answers for [`move_into_gated`] of `item` into machine `m`'s stock.
    pub(super) fn stock_gate(&mut self, m: u64, item: &Item) -> Gate {
        let Some(e) = self.entity(m) else { return Gate::open() };
        stock_gate(self.0, e, item)
    }

    pub(super) fn with_stock<R>(&mut self, m: u64, f: impl FnOnce(&mut ItemContainer, &ItemDefinitions) -> R) -> Option<R> {
        let e = self.entity(m)?;
        let r = self.0.resource_scope(|world, defs: Mut<ItemDefinitions>| {
            let mut inv = world.get_mut::<LootInventory>(e)?;
            Some(f(&mut inv.0, &defs))
        })?;
        crate::base::oven_items::touch(self.0, e);
        on_inventory_dirty(self, m);
        Some(r)
    }

    /// The loose item `n` of the buyer's stack `uid` (all of it when `whole`).
    pub(super) fn take_from_player(&mut self, buyer: u64, uid: u64, n: i32, whole: bool) -> Option<Item> {
        let p = self.entity(buyer)?;
        let src = (!whole).then(|| self.0.get::<PlayerInventory>(p).and_then(|i| i.containers.item(uid).cloned())).flatten();
        let answer = src.and_then(|src| crate::plugins::stack_hooks::item_split(self.0, p, &src, n));
        let new_uid = if whole { 0 } else { self.0.resource_mut::<NetIds>().take().0 };
        let mut part = self.0.resource_scope(|world, defs: Mut<ItemDefinitions>| {
            let mut inv = world.get_mut::<PlayerInventory>(p)?;
            if whole {
                let (c, _) = inv.containers.find(uid)?;
                inv.containers.0[c].remove(uid)
            } else {
                inv.containers.split_with(&defs, uid, n, new_uid, answer.as_ref())
            }
        })?;
        if !whole {
            crate::item_create::on_item_created(self.0, &mut part);
        }
        Some(part)
    }

    /// The machine's stack `uid` taken out whole, or `n` of it split off as a new loose item.
    pub(super) fn sold_part(&mut self, m: u64, uid: u64, n: i32, whole: bool) -> Option<Item> {
        if whole {
            return self.with_stock(m, |c, _| c.remove(uid)).flatten();
        }
        let new_uid = self.0.resource_mut::<NetIds>().take().0;
        let split = self.with_stock(m, |c, defs| {
            let i = c.find(uid)?;
            crate::item::give::split_item(defs, &mut c.items[i], n, new_uid, None)
        });
        let mut part = split.flatten()?;
        crate::item_create::on_item_created(self.0, &mut part);
        Some(part)
    }

    /// `Item.Drop(inventory.dropPosition, Vector3.zero)`: VendingMachine.GetDropPosition, its `localDropPosition`.
    pub(super) fn drop_at_machine(&mut self, m: u64, item: Item) {
        let Some(vm) = self.entity(m) else { return };
        let local = ctx::prefab(self.0, vm).and_then(|p| p.io.as_ref()?.get("localDropPosition").cloned()).unwrap_or_default();
        let [x, y, z] = ["x", "y", "z"].map(|k| local.get(k).and_then(serde_json::Value::as_f64).unwrap_or(0.0) as f32);
        let chain = crate::vehicle::ballista::pose::entity_chain(self.0, vm);
        let at = crate::math::unity::transform::transform_point(&chain, rsf_physics::v3(x, y, z));
        crate::entity::world_item::drop_moving(self.0, item, at.into(), rsf_physics::Vec3::ZERO);
    }

    /// The machine's stack `uid`, left in place.
    pub(super) fn stock_item(&mut self, m: u64, uid: u64) -> Option<Item> {
        let c = &self.0.get::<LootInventory>(self.entity(m)?)?.0;
        c.find(uid).map(|i| c.items[i].clone())
    }
}

/// port: VendingMachine.GiveSoldItem — in stacks of at most `MaxStackable`.
#[crate::probe::hit]
pub(super) fn give_sold_item(world: &mut World, mut sold: Item, buyer: Entity) {
    let max = sold.stackable.max(1);
    while sold.amount > max {
        let Some(part) = crate::item_create::split(world, &mut sold, max) else { break };
        give_item(world, buyer, part, GiveReason::PickedUp);
    }
    give_item(world, buyer, sold, GiveReason::PickedUp);
}
