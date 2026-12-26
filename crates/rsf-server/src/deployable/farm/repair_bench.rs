//! `RepairBench`: repairing the item in slot 0 and taking its skin off.

use bevy_ecs::prelude::*;
use rsf_physics::{Vec3, v3};

use super::bench::loot_dirty;
use crate::base::flags::BROKEN;
use crate::deployable::ctx::{self, ReadOr, Rpc};
use crate::entity::invoke::Invoke;
use crate::entity::invoke_lockstep::invoke;
use crate::entity::rpc_server::RpcError;
use crate::entity::{NetId, NetIndex};
use crate::guns::magazine::Magazine;
use crate::item::Item;
use crate::loot::LootInventory;
use crate::math::cast::MonoClamp;
use crate::truth::blueprints::Blueprints;
use crate::truth::item_container::ContainerKind;
use crate::truth::{ItemDefinition, ItemDefinitions};
use crate::weapons::chainsaw::Chainsaw;

const REPAIRED: &str = "assets/bundled/prefabs/fx/repairbench/itemrepair.prefab";

fn slot0(world: &World, e: Entity) -> Option<Item> {
    let inv = &world.get::<LootInventory>(e)?.0;
    inv.slot(0).map(|i| inv.items[i].clone())
}

fn field<'a>(world: &'a World, e: Entity, name: &str) -> Option<&'a serde_json::Value> {
    ctx::prefab(world, e)?.io.as_ref()?.get(name)
}

fn held(world: &World, item: &Item) -> Option<Entity> {
    world.resource::<NetIndex>().0.get(&NetId(item.held_entity)).copied().filter(|_| item.held_entity != 0)
}

/// port: RepairBench.RepairItem — an `ItemModRepair` brings its own `conditionLost`.
#[crate::probe::hit]
pub fn repair_item(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let Some(item) = slot0(world, rpc.target) else { return Ok(()) };
    let lost = world
        .resource::<ItemDefinitions>()
        .get(item.itemid)
        .and_then(|d| d.mod_fields("ItemModRepair")?.get("conditionLost")?.as_f64())
        .or_else(|| field(world, rpc.target, "maxConditionLostOnRepair")?.as_f64());
    let Some(lost) = lost else {
        tracing::error!("{}: no maxConditionLostOnRepair in entities.json", rpc.key);
        return Ok(());
    };
    repair_an_item(world, rpc, &item, lost as f32);
    Ok(())
}

/// port: RepairBench.RepairAnItem — `mustKnowBlueprint`. TODO(exact): a game mode's `canRepairIfCraftingBanned`.
#[crate::probe::hit]
fn repair_an_item(world: &mut World, rpc: &Rpc, item: &Item, lost: f32) {
    let id = world.resource::<ItemDefinitions>().get(item.itemid).and_then(|d| d.redirect_of).unwrap_or(item.itemid);
    let known = crate::blueprints::player::has_unlocked(world, rpc.player, id)
        || world.resource::<Blueprints>().learn(id).is_some_and(|l| !l.researchable);
    if !known {
        return rpc.reject("blueprint not known");
    }
    if !crate::combat::repair::pay_item_repair(world, rpc.player, item) {
        return rpc.reject("nothing to repair, or too little to pay with");
    }
    do_repair(world, rpc.target, item, lost);
    let own = world.resource::<ItemDefinitions>().get(item.itemid).and_then(|d| d.mod_fields("ItemModRepair")?.get("successEffect")?.as_str());
    let effect = own.filter(|p| !p.is_empty()).unwrap_or(REPAIRED).to_owned();
    crate::combat::effects::run_on(world, &effect, rpc.target, 0, Vec3::ZERO, Vec3::ZERO, 0, 0);
}

/// `(condition, maxCondition)` after a repair.
pub(crate) fn repaired((condition, max): (f32, f32), def: &ItemDefinition, lost: f32) -> (f32, f32) {
    let lost = if def.maintain_max_condition { 0.0 } else { lost };
    let missing = 1.0 - condition / max;
    let max = (max * (1.0 - lost.mono_clamp(0.0, def.condition_max) * missing)).mono_clamp(0.0, def.condition_max);
    (max, max)
}

/// port: Item.DoRepair — on the item in `e`'s inventory.
#[crate::probe::hit]
fn do_repair(world: &mut World, e: Entity, item: &Item, lost: f32) {
    let Some(def) = world.resource::<ItemDefinitions>().get(item.itemid) else { return };
    let Some(condition) = item.condition.map(|c| repaired(c, def, lost)) else { return };
    edit(world, e, item.uid, |i| i.condition = Some(condition));
    if let Some(h) = held(world, item) {
        ctx::set(world, h, BROKEN, false);
    }
}

/// `f` on an item of the bench, then its `MarkDirty`.
fn edit(world: &mut World, e: Entity, uid: u64, f: impl FnOnce(&mut Item)) {
    if let Some(mut inv) = world.get_mut::<LootInventory>(e)
        && let Some(i) = inv.0.find(uid)
    {
        f(&mut inv.0.items[i]);
        inv.0.dirty = true;
    }
    loot_dirty(world, e);
}

/// `ChangeSkin`'s redirect branch: a new `base` item in the slot of `old`, with its condition,
/// amount, ownership, ammo and armour slots. TODO(exact): the charm (`Item.attachment`).
fn swap(world: &mut World, e: Entity, old: Item, base: i32) {
    let ammo = held(world, &old).map(|h| {
        let kind = world.get::<Magazine>(h).map(|m| m.ammo_type);
        (kind, crate::guns::magazine::item_ammo_count(world, old.held_entity) - 1)
    });
    let armour = world.resource::<ItemDefinitions>().get(old.itemid).and_then(|d| d.container.as_deref()).is_some_and(|c| matches!(c.kind, ContainerKind::ArmorSlot { .. }));
    let Some(mut new) = crate::item_create::create(world, base, 1) else { return };
    new.ownership = old.ownership.clone();
    if let Some(mut inv) = world.get_mut::<LootInventory>(e) {
        inv.0.remove(old.uid);
    }
    crate::building::pay::remove_item(world, &old);
    new.condition = new.condition.and(old.condition);
    new.amount = old.amount;
    let h = held(world, &new);
    if let (Some((Some(kind), count)), Some(h)) = (ammo, h)
        && let Some(mut m) = world.get_mut::<Magazine>(h)
    {
        (m.contents, m.ammo_type) = (count, kind);
        new.ammo_count = count + 1;
        // TODO(exact): ForceModsChanged's DelayedModSetup is an Invoke of 0 s, not a call
        crate::guns::mods_changed::delayed_mod_setup(world, h);
        invoke(world, h, Invoke::DelayedModsChanged, 0.2);
    }
    if let (Some((None, count)), Some(h)) = (ammo, h)
        && let Some(mut saw) = world.get_mut::<Chainsaw>(h)
    {
        saw.ammo = count;
        new.ammo_count = count + 1;
    }
    let slots = old.contents.as_ref().map(|c| c.capacity).filter(|&n| armour && n > 0);
    crate::item_create::add_contents(world, &mut new, slots);
    super::mixing_slots::store(world, e, new, 0);
}

/// port: RepairBench.ChangeSkin — no Steam inventory, so `CheckSkinOwnership` refuses every skin
/// and what is left is taking one off. TODO(exact): skins unlocked without Steam
/// (`IPlayerItemDefinition.HasUnlocked`).
#[crate::probe::hit]
pub fn change_skin(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let mut r = rpc.read();
    let inventory_id = r.i32().or_kick(rpc)?;
    let uid = if r.remaining() > 0 { r.u64().or_kick(rpc)? } else { 0 };
    let now = crate::sim::realtime(world);
    let audible = uid == 0 || now > crate::blueprints::next_skin_audio(world, rpc.target);
    let Some(item) = slot0(world, rpc.target).filter(|i| uid == 0 || i.uid == uid) else { return Ok(()) };
    if inventory_id != 0 {
        rpc.reject("skin not owned");
        return Ok(());
    }
    let defs = world.resource::<ItemDefinitions>();
    let base = defs.get(item.itemid).and_then(|d| d.redirect_of);
    if base.is_none() && item.skin == 0 {
        return Ok(());
    }
    if defs.get(base.unwrap_or(item.itemid)).is_some_and(|d| d.redirect_of.is_none() && d.hidden) {
        rpc.reject("hidden item");
        return Ok(());
    }
    // TODO(exact): a redirect item's contents moved into the new item, their entities with them
    if base.is_some() && item.contents.as_ref().is_some_and(|c| !c.items.is_empty()) {
        rpc.reject("redirect items with contents not ported");
        return Ok(());
    }
    if audible {
        crate::blueprints::set_next_skin_audio(world, rpc.target, now + 0.75);
    }
    if let Some(base) = base {
        swap(world, rpc.target, item, base);
    } else {
        edit(world, rpc.target, item.uid, |i| i.skin = 0);
        if let Some(h) = held(world, &item) {
            crate::entity::hierarchy_port::on_skin_changed(world, h, item.skin, 0);
            ctx::update(world, h);
        }
    }
    let effect = field(world, rpc.target, "skinchangeEffect").and_then(|v| v.as_str()).filter(|p| !p.is_empty()).map(str::to_owned);
    if let Some(path) = effect.filter(|_| audible) {
        crate::combat::effects::run_on(world, &path, rpc.target, 0, v3(0.0, 1.5, 0.0), Vec3::ZERO, 0, 0);
    }
    Ok(())
}
