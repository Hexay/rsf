//! Plugin hooks fired inside the IO graph (rsf-io's [`HostHooks`]), lent to it while plugins
//! subscribe. The graph's scopes hold the world as one [`WorldPtr`] shared by the hooks and
//! [`super::queues::ServerEnv`]; neither borrows it while the other's borrow is live (an env answer
//! never enters the graph, a hook never calls the env).

use std::ptr::NonNull;

use bevy_ecs::prelude::*;
use rsf_io::env::HostHooks;
use rsf_io::graph::Io;
use rsf_plugins::{Hook, subscribed};

use crate::entity::{NetId, NetIndex};

/// The scope's world: copies share one raw borrow of the `&mut World` it came from, which the
/// scope leaves untouched until [`take`].
#[derive(Clone, Copy)]
pub struct WorldPtr(NonNull<World>);

// SAFETY: made and used on the sim thread within one graph scope.
unsafe impl Send for WorldPtr {}
// SAFETY: as Send; no shared access is ever taken through it.
unsafe impl Sync for WorldPtr {}

impl WorldPtr {
    pub fn new(world: &mut World) -> Self {
        Self(NonNull::from(world))
    }

    pub fn get(&mut self) -> &mut World {
        // SAFETY: borrows through copies never overlap (module doc).
        unsafe { self.0.as_mut() }
    }
}

impl std::fmt::Debug for WorldPtr {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("WorldPtr")
    }
}

#[derive(Debug)]
struct Plugins(WorldPtr);

impl Plugins {
    fn entity(&mut self, id: u64) -> Option<(&mut World, Entity)> {
        let world = self.0.get();
        let e = *world.resource::<NetIndex>().0.get(&NetId(id))?;
        Some((world, e))
    }
}

impl HostHooks for Plugins {
    fn on_input_update(&mut self, id: u64, amount: i32, slot: i32) -> bool {
        self.entity(id).is_some_and(|(w, e)| crate::plugins::device_hooks::input_update(w, e, amount, slot))
    }

    fn on_turret_toggle(&mut self, id: u64) -> bool {
        self.entity(id).is_some_and(|(w, e)| crate::plugins::device_hooks::turret_toggle(w, e))
    }
}

/// The hooks on `io` for the scope when any has a subscriber.
pub fn lend(world: WorldPtr, io: &mut Io) {
    if subscribed(Hook::OnInputUpdate) || subscribed(Hook::OnTurretToggle) {
        io.hooks = Some(Box::new(Plugins(world)));
    }
}

/// Ends [`lend`]'s loan, before the scope's `&mut World` is used again.
pub fn take(io: &mut Io) {
    io.hooks = None;
}
