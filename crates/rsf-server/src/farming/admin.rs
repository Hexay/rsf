//! `growableentity.growall` / `growableentity.killall`: growables and planter children within
//! 6 m (by bounds) of the calling admin.

use bevy_ecs::prelude::*;
use rsf_farm::model::Farm;

use super::{Farming, with_farm};

const RANGE: f32 = 6.0;

/// Net ids of the farm's growables and planters within range of `player`.
fn in_range(world: &World, player: Entity) -> (Vec<u64>, Vec<u64>) {
    let Some(at) = world.get::<crate::entity::Transform>(player).map(|t| rsf_physics::Vec3::from(t.position)) else { return Default::default() };
    let Some(f) = world.get_resource::<Farming>() else { return Default::default() };
    let near = |id: &u64| super::entity_of(world, *id).is_some_and(|e| crate::entity::bounds::distance(world, e, at) <= RANGE);
    (f.0.growables.keys().copied().filter(near).collect(), f.0.planters.keys().copied().filter(near).collect())
}

fn next_state(fm: &Farm, id: u64) -> i32 {
    fm.stage(id).next_state
}

/// `ChangeState(next, resetAge: false)` on each growable near the player, then `planter_state` on
/// each child of a planter near it.
fn change_all(world: &mut World, player: Entity, planter_state: fn(&Farm, u64) -> i32) {
    let (growables, planters) = in_range(world, player);
    with_farm(world, |fm, env| {
        for id in growables {
            if fm.growables.get(&id).is_some_and(|g| !g.freed) {
                let s = next_state(fm, id);
                rsf_farm::growth::change_state(fm, env, id, s, false, false);
            }
        }
        for p in planters {
            for id in fm.planters.get(&p).map(|p| p.children.clone()).unwrap_or_default() {
                if fm.growables.get(&id).is_some_and(|g| !g.freed) {
                    let s = planter_state(fm, id);
                    rsf_farm::growth::change_state(fm, env, id, s, false, false);
                }
            }
        }
    });
}

/// port: GrowableEntity.GrowAll
#[crate::probe::hit]
pub fn grow_all(world: &mut World, player: Entity) {
    change_all(world, player, next_state);
}

/// port: GrowableEntity.KillAll — growables near the player advance a stage (as GrowAll);
/// planter children near it start dying.
#[crate::probe::hit]
pub fn kill_all(world: &mut World, player: Entity) {
    change_all(world, player, |_, _| rsf_farm::props::DYING);
}
