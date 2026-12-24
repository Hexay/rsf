//! What livestock eats and drinks out of: a `HitchTrough`'s food, a `LiquidContainer`'s water (a
//! barrel, or the storage a trough holds as its child).

use bevy_ecs::prelude::*;
use rsf_ai::livestock::Params;
use rsf_unity::mathf;

use crate::combat::hurt::Combat;
use crate::deployable::ctx;
use crate::entity::bounds::world_frame;
use crate::entity::{NetId, NetIndex};
use crate::loot::LootInventory;
use crate::populate::tick::PopulationTick;
use crate::truth::ItemDefinitions;
use crate::truth::consume::ConsumableEffect;
use crate::vehicle::engine::torpedo::{use_storage_item, use_storage_item_amount};

/// Entity `id` when it is a `class` and neither destroyed nor dead.
fn standing(world: &World, id: u64, class: &str) -> Option<Entity> {
    let e = *world.get_resource::<NetIndex>()?.0.get(&NetId(id))?;
    (ctx::is(world, e, class) && world.get::<Combat>(e).is_none_or(|c| !c.dead)).then_some(e)
}

/// `Query.Server.GetInSphere<class>(centre, radius)`: net ids.
// TODO(exact): vanilla's order is the entity grid's; ours is by id (seen only at equal distances)
pub fn in_sphere(world: &World, class: &str, centre: rsf_physics::Vec3, radius: f32) -> Vec<u64> {
    let Some(ix) = world.get_resource::<NetIndex>() else { return Vec::new() };
    let near = |e: Entity| {
        let d = world_frame(world, e).0 - centre;
        d.x * d.x + d.y * d.y + d.z * d.z <= radius * radius
    };
    let mut ids: Vec<u64> = ix.0.iter().filter(|&(_, &e)| ctx::is(world, e, class) && near(e)).map(|(id, _)| id.0).collect();
    ids.sort_unstable();
    ids
}

/// port: Rust.Ai.Gen2.LivestockAnimal.TroughFullnessOf — `ItemModConsumable.GetIfType(Calories)`,
/// the first such effect, at `TroughFullnessPerCalorie`.
#[crate::probe::hit]
fn trough_fullness_of(effects: &[ConsumableEffect], per_calorie: f32) -> f32 {
    effects.iter().find(|x| x.kind == "Calories").map_or(0.0, |x| x.amount) * per_calorie
}

/// port: Rust.Ai.Gen2.LivestockAnimal.CanEatFrom — the first item in it an animal eats: its uid
/// and the fullness one is worth.
#[crate::probe::port(this = this, vector = skip("brain/livestock/vector.rs"))]
pub fn can_eat_from(world: &World, this: Entity, trough: u64, p: &Params) -> Option<(u64, f32)> {
    let e = standing(world, trough, "HitchTrough")?;
    let defs = world.resource::<ItemDefinitions>();
    world.get::<LootInventory>(e)?.0.items.iter().find_map(|i| {
        let food = defs.get(i.itemid).filter(|d| d.chicken_coop_food)?.consumable.as_deref()?;
        let worth = trough_fullness_of(food, p.trough_fullness_per_calorie);
        (worth > 0.0).then_some((i.uid, worth))
    })
}

/// port: Rust.Ai.Gen2.LivestockAnimal.ConsumeFromTrough — one item eaten into `stored`.
// TODO(exact): LivestockCensus' per-area tally (`TallyAt`, a console report's) isn't kept
#[crate::probe::port(this = this, vector = skip("brain/livestock/vector.rs"))]
pub fn consume_from_trough(world: &mut World, this: Entity, trough: u64, p: &Params, stored: &mut f32) -> bool {
    let Some((uid, worth)) = can_eat_from(world, this, trough, p) else { return false };
    let Some(e) = standing(world, trough, "HitchTrough") else { return false };
    *stored += worth;
    use_storage_item(world, e, uid);
    if let Some(mut t) = world.get_resource_mut::<PopulationTick>() {
        t.1.needs_queue.trough_items_eaten += 1;
    }
    true
}

/// port: Rust.Ai.Gen2.LivestockAnimal.TakeTroughFullness — `wanted` out of `stored`
/// (`troughFullnessStored`), items eaten until it covers that or none is left.
#[crate::probe::port(this = this, vector = skip("brain/livestock/vector.rs"))]
pub fn take_trough_fullness(world: &mut World, this: Entity, trough: u64, p: &Params, stored: &mut f32, wanted: f32) -> f32 {
    while *stored < wanted && consume_from_trough(world, this, trough, p, stored) {}
    let taken = wanted.min(*stored);
    *stored -= taken;
    taken
}

/// `TickNeeds`' grazing fill at a trough: `fullness` towards `TroughFullnessCeiling`, `most` at a time.
pub fn graze_trough(world: &mut World, this: Entity, trough: u64, p: &Params, stored: &mut f32, fullness: &mut f32, most: f32) {
    let ceiling = mathf::clamp01(p.trough_fullness_ceiling);
    if *fullness < ceiling {
        *fullness += take_trough_fullness(world, this, trough, p, stored, most.min(ceiling - *fullness));
    }
}

/// port: Rust.Ai.Gen2.LivestockAnimal.CanDrinkFrom — the container's first item is water, a drink
/// (`WaterForADrink`) of it at least.
#[crate::probe::port(this = this, vector = skip("brain/livestock/vector.rs"))]
pub fn can_drink_from(world: &World, this: Entity, container: u64, drink: i32) -> bool {
    let water = world.resource::<ItemDefinitions>().by_name("water").map(|d| d.itemid);
    standing(world, container, "LiquidContainer")
        .and_then(|e| world.get::<LootInventory>(e)?.0.items.first())
        .is_some_and(|i| Some(i.itemid) == water && i.amount >= drink)
}

/// port: Rust.Ai.Gen2.LivestockAnimal.ConsumeFromBarrel
#[crate::probe::port(this = this, vector = skip("brain/livestock/vector.rs"))]
pub fn consume_from_barrel(world: &mut World, this: Entity, container: u64, drink: i32) {
    if can_drink_from(world, this, container, drink)
        && let Some(e) = standing(world, container, "LiquidContainer")
        && let Some(uid) = world.get::<LootInventory>(e).and_then(|c| c.0.items.first()).map(|i| i.uid)
    {
        use_storage_item_amount(world, e, uid, drink);
    }
}
