//! An oven leaving the world or changing parent, on `rsf_deploy::ovens::lifecycle`.

use bevy_ecs::prelude::*;
use rsf_deploy::ovens;

use super::oven::Oven;
use super::oven_model::{WorldEnv, model};

fn with_life(world: &mut World, e: Entity, f: impl FnOnce(&mut WorldEnv, &mut ovens::Oven)) {
    let Some(mut o) = model(world, e) else { return };
    f(&mut WorldEnv::new(world, e), &mut o);
    if let Some(mut s) = world.get_mut::<Oven>(e) {
        s.queued = o.queued;
    }
}

/// The kill's `BaseOven.DoServerDestroy`: off the cook queue and the splash grid.
pub fn on_kill(world: &mut World, e: Entity) {
    with_life(world, e, |env, o| ovens::do_server_destroy(env, o));
}

/// `SetParent`'s `BaseOven.OnParentChanging`. Ours' splash grid is the `Registered` marker, which
/// a re-register keeps.
pub fn on_parent_changing(world: &mut World, e: Entity, old: Option<Entity>, new: Option<Entity>) {
    let id = |p: Option<Entity>| p.map(|p| crate::deployable::ctx::net_id(world, p));
    let (old, new) = (id(old), id(new));
    with_life(world, e, |env, o| ovens::on_parent_changing(env, o, old, new));
}
