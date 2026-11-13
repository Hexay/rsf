//! `rsf.call` / `rsf.set` on quarries for `+rsf.scenario` (data/scenarios/quarry.txt).

use bevy_ecs::prelude::*;

use super::Quarry;

/// `None`: not a quarry method (or `e` is no quarry).
pub fn call(world: &mut World, e: Entity, method: &str, args: &[String]) -> Option<String> {
    world.get::<Quarry>(e)?;
    match method {
        "EngineSwitch" => super::engine_switch(world, e, args.first().is_some_and(|a| a.eq_ignore_ascii_case("true"))),
        "UpdateStaticDeposit" => super::update_static_deposit(world, e),
        _ => return None,
    }
    Some(String::new())
}

/// `staticType` / `pendingWork`; `None`: not a quarry field.
pub fn set(world: &mut World, e: Entity, field: &str, value: &str) -> Option<bool> {
    let mut q = world.get_mut::<Quarry>(e)?;
    Some(match field {
        "staticType" => value.parse().map(|t| q.static_type = t).is_ok(),
        "pendingWork" => value.parse().map(|w| q.pending_work = w).is_ok(),
        _ => return None,
    })
}
