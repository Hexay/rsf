//! What the farm asks of the world ([`Effect`]): network updates, deaths, items, effects.

use bevy_ecs::prelude::*;
use rsf_farm::model::Effect;
use rsf_physics::v3;

use super::{Farming, entity_of};
use crate::gather::give::{GiveReason, give_overflowing};
use crate::truth::ItemDefinitions;

pub fn apply(world: &mut World, fx: Vec<Effect>) {
    for f in fx {
        match f {
            Effect::Dirty(id) => dirty(world, id),
            Effect::Die(id) => {
                if let Some(e) = entity_of(world, id) {
                    crate::entity::kill::kill_mode(world, e, rsf_net::DestroyMode::GIB);
                }
            }
            Effect::Give { from, player, item, amount, genes, condition } => give(world, from, player, &item, amount, genes, condition),
            Effect::Eat { player, item, amount, .. } => eat(world, player, &item, amount),
            Effect::Fx { path, pos } => {
                crate::combat::effects::run_at(world, &path, v3(pos[0], pos[1], pos[2]), v3(0.0, 1.0, 0.0), 0);
            }
            Effect::UseFertilizer { planter, slot } => super::fertilizer::use_one(world, planter, slot),
        }
    }
}

/// `SendNetworkUpdate`, with the farm's health mirrored to the entity's.
fn dirty(world: &mut World, id: u64) {
    let Some(e) = entity_of(world, id) else { return };
    let health = world.resource::<Farming>().0.growables.get(&id).map(|g| g.health);
    if let Some(h) = health {
        crate::combat::hurt::set_health(world, e, h);
    }
    world.entity_mut(e).insert(crate::entity::NetworkDirty);
}

fn create(world: &mut World, shortname: &str, amount: i32) -> Option<crate::item::Item> {
    let id = world.resource::<ItemDefinitions>().by_name(shortname)?.itemid;
    crate::item_create::create(world, id, amount)
}

/// port: GrowableEntity.GiveFruit(BasePlayer,int,bool,bool) — also RemoveDying's item: to the player, else
/// `Item.Drop(pos + up × 0.5, up)`.
/// port: GrowableEntity.TakeClones
#[crate::probe::hit]
fn give(world: &mut World, from: u64, player: Option<u64>, short: &str, amount: i32, genes: Option<i32>, condition: Option<f32>) {
    let Some(mut item) = create(world, short, amount) else { return };
    if let (Some(c), Some((_, max))) = (condition, item.condition) {
        item.condition = Some((c * max, max));
    }
    if let Some(g) = genes {
        item.instance_data = Some(Box::new(rsf_proto::generated::protobuf::ItemInstanceData { data_int: g, ..Default::default() }));
    }
    let plant = entity_of(world, from);
    match player.map(Entity::from_bits) {
        Some(p) => {
            let props = plant
                .and_then(|e| world.get::<crate::entity::Networkable>(e).map(|n| n.prefab_id))
                .and_then(|pf| world.resource::<Farming>().0.plants.get(pf).map(|p| (p.remove_dying_item.clone(), p.pickup_item.clone())));
            let (dying, fruit) = props.unwrap_or_default();
            if let Some(e) = plant.filter(|_| fruit.as_deref() == Some(short)) {
                let mut h = rsf_plugins::HookItem { item_id: item.itemid, amount: item.amount, skin: item.skin };
                crate::plugins::world_hooks::growable_gathered(world, e, p, &mut h);
                (item.amount, item.skin) = (h.amount, h.skin);
            }
            let reason = if dying.as_deref() == Some(short) { GiveReason::PickedUp } else { GiveReason::ResourceHarvested };
            give_overflowing(world, p, item, reason);
        }
        None => {
            let Some(t) = plant.and_then(|e| world.get::<crate::entity::Transform>(e)).map(|t| t.position) else { return };
            let at = crate::math::Vec3::new(t.x, t.y + 0.5, t.z);
            crate::entity::world_item::drop_moving(world, item, at, v3(0.0, 1.0, 0.0));
        }
    }
}

/// port: GrowableEntity.GiveFruit(BasePlayer,int,bool,bool) — its `ItemModConsume.DoAction` (RPC_EatFruit).
#[crate::probe::hit]
fn eat(world: &mut World, player: u64, short: &str, amount: i32) {
    let Some(item) = create(world, short, amount) else { return };
    let def = world.resource::<ItemDefinitions>().get(item.itemid).and_then(|d| d.consume.clone());
    if let Some(def) = def {
        crate::item_mod::consume_loose(world, Entity::from_bits(player), &item, &def);
    }
}
