//! Food dropped before a standing horse: the prefab's `Server/FoodTrigger` and `RidableHorse.EatDroppedFood`.

use bevy_ecs::prelude::*;
use rsf_physics::Volume;

use super::Vehicle;
use super::engine::Engine;
use super::horse_hitch::next_meal;
use super::horse_meal::replenish_from_food;
use crate::base::flags::{self, RESERVED13, RESERVED18, RESERVED19};
use crate::deployable::ctx;
use crate::entity::invoke::{self, Invoke};
use crate::entity::world_item::{WorldItem, idle_destroy, on_item_dirty};
use crate::entity::{NetId, NetIndex, Networkable, bounds, trigger_frame};
use crate::math::mathf;
use crate::physics::Physics;
use crate::truth::ItemDefinitions;

const TRIGGER: &str = "PlayerDetectionTrigger";

/// A horse's timers for the dropped item with this net id.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FoodTimer {
    /// `OnFoodDetected`, put off until `nextEatTime`
    Detect(u64),
    /// `EatDroppedFood`
    Eat(u64),
}

/// `foodTrigger`'s contents after the frame: food that came in is found by a horse that stands.
/// TODO(exact): vanilla's enter runs inside the fixed step, and before it for a horse set down onto food.
pub fn update_triggers(world: &mut World) {
    let horses = horses(world);
    if horses.is_empty() {
        return;
    }
    let food = food(world);
    for (id, horse) in horses {
        let had = world.get::<Vehicle>(horse).map(|v| v.hitch.meals.food.clone()).unwrap_or_default();
        if had.is_empty() && food.is_empty() {
            continue;
        }
        let Some((volume, _)) = trigger_frame::prefab_trigger(world, horse, TRIGGER) else { continue };
        let now: Vec<u64> = food.iter().filter(|f| touches(world, f.1, &volume)).map(|f| f.0).collect();
        if now == had {
            continue;
        }
        let new: Vec<u64> = now.iter().copied().filter(|f| !had.contains(f)).collect();
        if let Some(mut v) = world.get_mut::<Vehicle>(horse) {
            v.bypass_change_detection().hitch.meals.food = now;
        }
        for item in new.into_iter().filter(|_| should_trigger(world, horse)).collect::<Vec<_>>() {
            tracing::debug!(horse = id, item, "food found");
            on_food_detected(world, horse, item);
        }
    }
}

fn horses(world: &mut World) -> Vec<(u64, Entity)> {
    let all: Vec<(u64, Entity)> = world.query_filtered::<(&Networkable, Entity), (With<Engine>, With<Vehicle>)>().iter(world).map(|(n, e)| (n.id.0, e)).collect();
    let mut horses: Vec<_> = all.into_iter().filter(|h| ctx::is(world, h.1, "RidableHorse")).collect();
    horses.sort_unstable();
    horses
}

/// Every dropped item of the category Food, by net id.
fn food(world: &mut World) -> Vec<(u64, Entity)> {
    let all: Vec<(u64, Entity, i32)> = world.query::<(&Networkable, Entity, &WorldItem)>().iter(world).map(|(n, e, i)| (n.id.0, e, i.0.itemid)).collect();
    let defs = world.resource::<ItemDefinitions>();
    let mut food: Vec<_> = all.into_iter().filter(|f| defs.get(f.2).is_some_and(|d| d.category == "Food")).map(|f| (f.0, f.1)).collect();
    food.sort_unstable();
    food
}

fn touches(world: &World, item: Entity, volume: &Volume) -> bool {
    let (Some(model), Some(phys)) = (crate::item_physics::world_model::model_of(world, item), world.get_resource::<Physics>()) else { return false };
    let (pos, rot) = bounds::world_frame(world, item);
    phys.world_models.placed_parts(model, pos, rot, rsf_physics::Vec3::ONE).iter().any(|p| p.geom.overlaps(volume))
}

/// port: RidableHorse.ShouldTrigger
#[crate::probe::hit]
fn should_trigger(world: &World, horse: Entity) -> bool {
    let Some(h) = world.get::<Engine>(horse).map(|e| &e.0.horse) else { return false };
    let slow = mathf::clamp01(super::hurt_tick::speed(world, horse) / h.top_speed()) < 0.05;
    let any = |f: i32| flags::has(world, horse, f);
    slow && !any(RESERVED18) && h.grounded && !any(RESERVED13) && !any(RESERVED19)
}

/// port: RidableHorse.OnFoodDetected
#[crate::probe::hit]
fn on_food_detected(world: &mut World, horse: Entity, item: u64) {
    let delay = crate::rand::unpinned_range(world, "RidableHorse.OnFoodDetected", 1.0, 2.0);
    invoke::schedule(world, horse, Invoke::HorseFood(FoodTimer::Eat(item)), delay);}

pub fn run_timer(world: &mut World, horse: Entity, timer: FoodTimer) {    match timer {
        FoodTimer::Detect(item) => on_food_detected(world, horse, item),
        FoodTimer::Eat(item) => eat_dropped_food(world, horse, item),
    }
}

/// port: RidableHorse.EatDroppedFood
#[crate::probe::hit]
fn eat_dropped_food(world: &mut World, horse: Entity, item: u64) {
    let Some(dropped) = world.resource::<NetIndex>().0.get(&NetId(item)).copied() else { return };
    let Some((contents, next)) = world.get::<Vehicle>(horse).map(|v| (v.hitch.meals.food.clone(), v.hitch.next_eat)) else { return };
    if contents.is_empty() || super::horse_hitch::sated(world, horse) {
        return;
    }
    let now = crate::determinism::start::time(world);    if now < next {
        return invoke::schedule(world, horse, Invoke::HorseFood(FoodTimer::Detect(item)), next - now);
    }
    if !contents.contains(&item) {
        return;
    }
    let Some(itemid) = world.get::<WorldItem>(dropped).map(|i| i.0.itemid) else { return };
    let Some((food, modifiers)) = world.resource::<ItemDefinitions>().get(itemid).and_then(|d| Some((d.consumable.clone()?, d.consumable_modifiers.clone()))) else { return };
    let left = world.get_mut::<WorldItem>(dropped).map_or(0, |mut i| {
        i.0.amount -= 1;
        i.0.amount
    });
    if left <= 0 {
        idle_destroy(world, dropped);
    } else {
        on_item_dirty(world, dropped);
        // Gotcha: the old `nextEatTime`, already past: it runs next frame and only then waits for the new one.
        invoke::schedule(world, horse, Invoke::HorseFood(FoodTimer::Eat(item)), next - now);
    }
    next_meal(world, horse, now, "RidableHorse.EatDroppedFood");
    replenish_from_food(world, horse, now, &food, &modifiers);
}
