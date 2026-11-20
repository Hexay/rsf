//! The draw resources lent to code that runs detached from the world (the AI brains' hosts): a
//! scratch `World` holding them, where every `rand::` draw works as usual (sites, pins, lockstep,
//! the draw log). Hand it back with [`give_back`] before the world draws again.

use bevy_ecs::prelude::*;

use super::log::RandLog;
use super::shared::Shared;
use super::{Draws, SimStreams};
use crate::sim::SimTime;

pub struct Lent(pub World);

fn shift<R: Resource>(from: &mut World, to: &mut World) {
    if let Some(r) = from.remove_resource::<R>() {
        to.insert_resource(r);
    }
}

thread_local! {
    /// A given-back scratch world, emptied: `World::new` is costly at IO's few lends per frame.
    static SPARE: std::cell::RefCell<Option<World>> = const { std::cell::RefCell::new(None) };
}

pub fn lend(world: &mut World) -> Lent {
    let mut w = SPARE.with_borrow_mut(Option::take).unwrap_or_default();
    shift::<Draws>(world, &mut w);
    shift::<SimStreams>(world, &mut w);
    shift::<Shared>(world, &mut w);
    if let Some(l) = world.get_resource::<RandLog>() {
        w.insert_resource(l.clone());
    }
    w.insert_resource(*world.resource::<SimTime>());
    Lent(w)
}

pub fn give_back(world: &mut World, mut l: Lent) {
    shift::<Draws>(&mut l.0, world);
    shift::<SimStreams>(&mut l.0, world);
    shift::<Shared>(&mut l.0, world);
    l.0.remove_resource::<RandLog>();
    l.0.remove_resource::<SimTime>();
    SPARE.with_borrow_mut(|s| *s = Some(l.0));
}
