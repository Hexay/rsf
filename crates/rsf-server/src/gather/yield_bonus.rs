//! The gatherer's yield modifiers (teas) on what a dispenser gives.

use bevy_ecs::prelude::*;

use crate::entity::Networkable;
use crate::entity::player::Player;
use crate::modifiers::Type;
use crate::truth::components::GatherType;
use crate::truth::{ItemDefinitions, Prefabs};

/// port: ResourceDispenser.IsProducedItemOfGatherType — wood for trees, the four ores for ore
/// nodes (`cachedResourceItemTypes`), anything of more than one for flesh.
#[crate::probe::hit]
fn is_produced(world: &World, t: GatherType, itemid: i32, start: f32) -> bool {
    let named = |names: &[&str]| {
        let defs = world.resource::<ItemDefinitions>();
        names.iter().any(|n| defs.by_name(n).is_some_and(|d| d.itemid == itemid))
    };
    match t {
        GatherType::Tree => named(&["wood"]),
        GatherType::Ore => named(&["stones", "sulfur.ore", "metal.ore", "hq.metal.ore"]),
        GatherType::Flesh => start > 1.0,
    }
}

/// port: ResourceDispenser.CalculateGatherBonus — `(1 + modifier) × amount − amount` adds up in
/// the player's carried variable for the type; its whole part is the bonus. None for a
/// `MonumentBlocker` dispenser or a non-player gatherer.
#[crate::probe::hit]
pub fn gather_bonus(world: &mut World, e: Entity, player: Option<Entity>, t: GatherType, itemid: i32, start: f32, amount: i32) -> i32 {
    let Some(p) = player.filter(|&p| world.get::<Player>(p).is_some()) else { return 0 };
    let blocker = world
        .get::<Networkable>(e)
        .and_then(|n| world.resource::<Prefabs>().get(n.prefab_id))
        .is_some_and(|i| i.is("MonumentBlocker"));
    if blocker || !is_produced(world, t, itemid, start) {
        return 0;
    }
    let kind = match t {
        GatherType::Tree => Type::WOOD_YIELD,
        GatherType::Ore => Type::ORE_YIELD,
        GatherType::Flesh => Type::HARVESTING,
    };
    let mut m = crate::modifiers::get_mut(world, p);
    let (bonus, carried) = bonus_of(m.get_value(kind, 0.0), m.get_variable_value(kind, 0.0), amount);
    m.set_variable_value(kind, carried);
    bonus
}

/// `CalculateGatherBonus`'s arithmetic: (bonus, carried after) for a modifier total `value`.
pub fn bonus_of(value: f32, carried: f32, amount: i32) -> (i32, f32) {
    let amount = amount as f32;
    let num = 1.0 + value;
    let extra = if num > 1.0 { ((f64::from(amount) * f64::from(num) - f64::from(amount)) as f32).max(0.0) } else { 0.0 };
    let mut carried = carried + extra;
    let mut bonus = 0;
    if carried >= 1.0 {
        bonus = crate::math::cast::f32_i32(carried);
        carried -= bonus as f32;
    }
    (bonus, carried)
}
