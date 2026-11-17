//! A pinned vehicle's recorded sends that stand for its rigid body (`track`): `UpdateClients` runs
//! and `Reserved7` flips.

use std::collections::VecDeque;

use bevy_ecs::prelude::*;

use crate::base::flags::{self, RESERVED7};
use crate::entity::net_cached::with_query;

/// A replayed vehicle's `UpdateClients` runs: vanilla's, in place of the jittered invoke.
#[derive(Component, Debug, Clone, Default)]
pub struct UpdatePins(pub(super) VecDeque<f64>);

/// The pinned vehicles' `UpdateClients` runs due now, consumed; vehicles without pins are not
/// listed (they keep their invoke).
pub fn due_updates(world: &mut World) -> Vec<(Entity, usize)> {
    let Some(t) = crate::populate::pinned::clock(world) else { return Vec::new() };
    with_query::<(Entity, &mut UpdatePins), (), _>(world, |q, world| {
        q.iter_mut(world)
            .map(|(e, mut u)| {
                let n = u.0.iter().take_while(|&&at| at <= t).count();
                u.0.drain(..n);
                (e, n)
            })
            .collect()
    })
}

/// A replayed vehicle's `Reserved7` as vanilla's snapshots showed it: `(time, on)`.
#[derive(Component, Debug, Clone, Default)]
pub struct StationaryPins(pub(super) VecDeque<(f64, bool)>);

/// Takes a claimed vehicle's pins. The first is its state when first seen (a viewer streaming
/// it in, its spawn snapshot), not a flip: set without a send.
pub fn claim_stationary(world: &mut World, e: Entity, mut pins: VecDeque<(f64, bool)>) {
    let Some((_, on)) = pins.pop_front() else { return };
    flags::set_local(world, e, RESERVED7, on);
    if !pins.is_empty() {
        world.entity_mut(e).insert(StationaryPins(pins));
    }
}

/// port: BaseVehicle.VehicleFixedUpdate's `Reserved7 = DetermineIfStationary()` for pinned
/// bodies: ours has no rigidbody to sleep, so the flips vanilla sent are replayed (the flag set
/// is the `SendNetworkUpdate` of its flags scope).
#[crate::probe::hit]
pub fn apply_stationary(world: &mut World) {
    let Some(t) = crate::populate::pinned::clock(world) else { return };
    let due: Vec<(Entity, bool)> = with_query::<(Entity, &mut StationaryPins), (), _>(world, |q, world| {
        q.iter_mut(world)
            .filter_map(|(e, mut p)| {
                let n = p.0.iter().take_while(|s| s.0 <= t).count();
                p.0.drain(..n).last().map(|s| (e, s.1))
            })
            .collect()
    });
    for (e, on) in due {
        flags::set(world, e, RESERVED7, on);
    }
}
