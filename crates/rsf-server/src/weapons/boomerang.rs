//! `Boomerang`: the held half of a thrown boomerang. Its item stays in the hand marked as thrown until
//! it is caught (`boomerang_flight`), hits something (`boomerang_hit`) or is put away.

use bevy_ecs::prelude::*;
use rsf_physics::Vec3;
use rustc_hash::{FxHashMap, FxHashSet};

use super::boomerang_flight::Flight;
use crate::deployable::ctx::{self, Args};
use crate::entity::NetIndex;
use crate::entity::held::{Held, owner_player};
use crate::entity::inventory::PlayerInventory;
use crate::item::Item;

#[derive(Debug, Default)]
pub(crate) struct Boomerangs {
    /// The held ones with `hasThrown`.
    thrown: FxHashSet<Entity>,
    pub(super) flights: FxHashMap<Entity, Flight>,
}

pub(super) fn state(world: &mut World) -> &mut Boomerangs {
    &mut world.resource_mut::<NetIndex>().into_inner().1.boomerangs
}

/// `Boomerang.HasThrown`
pub fn has_thrown(world: &World, w: Entity) -> bool {
    world.get_resource::<NetIndex>().is_some_and(|i| i.1.boomerangs.thrown.contains(&w))
}

/// `player.GetActiveItem()` and its held boomerang, when it is one.
pub(super) fn active(world: &World, player: Entity) -> Option<(Item, Option<Entity>)> {
    let item = world.get::<PlayerInventory>(player)?.active()?.clone();
    let held = world.resource::<NetIndex>().0.get(&crate::entity::NetId(item.held_entity)).copied();
    Some((item, held.filter(|&h| ctx::is(world, h, "Boomerang"))))
}

/// port: Boomerang.SetHasThrown
#[crate::probe::hit]
pub fn set_has_thrown(world: &mut World, w: Entity, thrown: bool) {
    mark_thrown(world, w, thrown);
    ctx::rpc_group(world, w, "RPC_Caught", Args::new().bool(thrown));
}

/// The `hasThrown` write alone.
pub(super) fn mark_thrown(world: &mut World, w: Entity, thrown: bool) {
    let mut held = std::mem::take(&mut state(world).thrown);
    held.retain(|&e| world.get::<Held>(e).is_some());
    if thrown {
        held.insert(w);
    } else {
        held.remove(&w);
    }
    state(world).thrown = held;
}

/// port: Boomerang.OnEntityThrow
#[crate::probe::hit]
pub fn on_entity_throw(world: &mut World, w: Entity, thrown: Entity) {
    if !ctx::is(world, w, "Boomerang") {
        return;
    }
    set_has_thrown(world, w, true);
    let condition = owner_item(world, w).map(|(_, item)| item.condition.map_or(0.0, |c| c.0));
    if let (Some(c), Some(f)) = (condition, state(world).flights.get_mut(&thrown)) {
        f.condition = c;
    }
}

/// `Boomerang.SetHeld` after its base (`held::set_held`): put away while it flies, the item is gone.
pub fn set_held(world: &mut World, w: Entity) {
    if has_thrown(world, w) {
        use_up(world, w, false);
    }
}

/// `GetOwnerItem()` and who holds it.
pub(super) fn owner_item(world: &World, w: Entity) -> Option<(Entity, Item)> {
    let player = owner_player(world, w)?;
    let uid = world.get::<Held>(w)?.item_uid;
    Some((player, world.get::<PlayerInventory>(player)?.containers.item(uid)?.clone()))
}

/// `item.UseItem()`, then `item.SetParent(null)`: always, or only once the item is spent.
pub(super) fn use_up(world: &mut World, w: Entity, always: bool) {
    let Some((player, item)) = owner_item(world, w) else { return };
    let uid = item.uid;
    let n = crate::plugins::item_hooks::item_use(world, player, uid, 1);
    let Some(mut inv) = world.get_mut::<PlayerInventory>(player) else { return };
    let Some((c, i)) = inv.containers.find(uid) else { return };
    inv.containers.0[c].dirty = true;
    let spent = crate::item::take::use_item(&mut inv.containers.0[c].items[i], n);
    if spent {
        crate::item::removes::remove_player_item(world, player, uid);
    }
    if !spent && !always {
        return;
    }
    // Not by `find`: it passes over a spent item, which would then stay until the purge.
    let removed = world.get_mut::<PlayerInventory>(player).and_then(|mut inv| inv.containers.0[c].remove(uid));
    if let Some(mut item) = removed {
        crate::entity::held_parent::on_left_player(world, &mut item);
    }
}

/// port: PlayerBelt.DropActive — its thrown boomerang branch: `true` when it was one.
#[crate::probe::hit]
pub fn drop_active(world: &mut World, player: Entity) -> bool {
    let Some(w) = active(world, player).and_then(|(_, w)| w).filter(|&w| has_thrown(world, w)) else {
        return false;
    };
    use_up(world, w, false);
    if let Some(mut inv) = world.get_mut::<PlayerInventory>(player) {
        inv.active_item = 0;
    }
    ctx::update(world, player);
    true
}

/// `CreateEntity(entityPrefab, at, LookRotation(direction))` to `Spawn()` of `BaseMelee.CLEntityThrow`.
/// `SetVelocity` is left out: only a Rigidbody takes it and the thrown prefab has none.
pub(super) fn throw(world: &mut World, player: Entity, w: Entity, path: &str, at: Vec3, direction: Vec3) -> Option<Entity> {
    use crate::entity::{base_misc_port::set_creator_entity, spawn};
    let prefab = world.resource::<crate::truth::Prefabs>().id_of(path)?;
    let known = world.resource::<crate::combat::data::CombatData>().explosives.get(&prefab).is_some_and(|d| d.boomerang.is_some());
    if !known {
        tracing::error!("boomerang: explosives.json lacks {path}; not thrown");
        return None;
    }
    let stored = crate::entity::bounds::StoredRotation::new(crate::math::unity::look_rotation(direction, Vec3::UP));
    let one = crate::math::Vec3::new(1.0, 1.0, 1.0);
    let e = spawn::create_prefab_with(world, None, prefab, at.into(), stored.euler, one, stored)?;
    set_creator_entity(world, e, Some(player));
    let skin = owner_item(world, w).map_or(0, |(_, item)| item.skin);
    crate::entity::hierarchy_port::on_skin_changed(world, e, 0, skin);
    crate::entity::state_port::set_owner_id(world, e, ctx::userid(world, player));
    super::boomerang_flight::server_init(world, e, player);
    crate::entity::network::send_network_update_immediate(world, e);
    Some(e)
}
