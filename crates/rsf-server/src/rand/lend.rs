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

/// As [`shift`], but a value both worlds hold is swapped in place (no archetype moves); a moved
/// one leaves `R::default()` behind in `from`, so the next round swaps.
fn swap<R: Resource<Mutability = bevy_ecs::component::Mutable> + Default>(from: &mut World, to: &mut World) {
    match (from.get_resource_mut::<R>(), to.get_resource_mut::<R>()) {
        (Some(mut a), Some(mut b)) => std::mem::swap(&mut *a, &mut *b),
        (Some(mut a), None) => {
            let r = std::mem::take(&mut *a);
            to.insert_resource(r);
        }
        (None, Some(_)) => {
            to.remove_resource::<R>();
        }
        (None, None) => {}
    }
}

thread_local! {
    /// A given-back scratch world, emptied: `World::new` is costly at IO's few lends per frame.
    static SPARE: std::cell::RefCell<Option<World>> = const { std::cell::RefCell::new(None) };
    /// [`lend_detached`]'s scratch world, its resources kept between one world's lends.
    static DETACHED: std::cell::RefCell<Option<(bevy_ecs::world::WorldId, World)>> = const { std::cell::RefCell::new(None) };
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

/// [`lend`] for code that never reads `world` until [`give_back_detached`]: the world keeps
/// placeholder draw resources meanwhile (swapped, not moved: a brain lends per tick).
pub fn lend_detached(world: &mut World) -> Lent {
    let id = world.id();
    let mut w = DETACHED.with_borrow_mut(Option::take).filter(|(of, _)| *of == id).map(|(_, w)| w).unwrap_or_default();
    // the first lend moves them out, as `lend` does (the world's archetypes come about as before)
    if w.contains_resource::<Draws>() {
        swap::<Draws>(world, &mut w);
        swap::<SimStreams>(world, &mut w);
        // as with `lend`, a world draw meanwhile must fail loudly, not draw from the stand-in
        if let Some(mut s) = world.get_resource_mut::<SimStreams>() {
            s.set_lent(true);
        }
    } else {
        shift::<Draws>(world, &mut w);
        shift::<SimStreams>(world, &mut w);
    }
    shift::<Shared>(world, &mut w);
    match world.get_resource::<RandLog>() {
        Some(l) => w.insert_resource(l.clone()),
        None => drop(w.remove_resource::<RandLog>()),
    }
    w.insert_resource(*world.resource::<SimTime>());
    Lent(w)
}

pub fn give_back_detached(world: &mut World, mut l: Lent) {
    swap::<Draws>(&mut l.0, world);
    swap::<SimStreams>(&mut l.0, world);
    shift::<Shared>(&mut l.0, world);
    DETACHED.with_borrow_mut(|s| *s = Some((world.id(), l.0)));
}
