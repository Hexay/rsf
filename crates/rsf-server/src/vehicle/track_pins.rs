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

/// A replayed vehicle's `Reserved7` as vanilla's snapshots showed it, `(time, on)`, and the
/// rigidbody's pinned sleep (the last one applied).
#[derive(Component, Debug, Clone, Default)]
pub struct StationaryPins(pub(super) VecDeque<(f64, bool)>, bool);

/// Takes a claimed vehicle's pins. The first is its state when first seen (a viewer streaming
/// it in, its spawn snapshot), not a flip: set without a send.
pub fn claim_stationary(world: &mut World, e: Entity, mut pins: VecDeque<(f64, bool)>) {
    let Some((_, on)) = pins.pop_front() else { return };
    flags::set_local(world, e, RESERVED7, on);
    if !pins.is_empty() {
        world.entity_mut(e).insert(StationaryPins(pins, on));
    }
}

/// port: BaseVehicle.VehicleFixedUpdate's `Reserved7 = DetermineIfStationary()`
/// (`rigidBody.IsSleeping() && !AnyMounted()`) for pinned bodies: ours has no rigidbody, so the
/// sleep is vanilla's flips replayed; a mount clears it in ours' own frame, with the mount's
/// update (vanilla's flip there rides the same snapshot).
#[crate::probe::hit]
pub fn apply_stationary(world: &mut World) {
    let Some(t) = crate::populate::pinned::clock(world) else { return };
    let lag = f64::from(crate::populate::pinned::SEND_LAG);
    let pinned: Vec<(Entity, Option<bool>, bool)> = with_query::<(Entity, &mut StationaryPins), (), _>(world, |q, world| {
        q.iter_mut(world)
            .map(|(e, mut p)| {
                // a pin is the send's capture stamp: vanilla flipped in that send's frame (SEND_LAG)
                let n = p.0.iter().take_while(|s| s.0 - lag <= t).count();
                let flip = p.0.drain(..n).next_back().map(|s| s.1);
                (e, flip, p.1)
            })
            .collect()
    });
    for (e, flip, mut sleeping) in pinned {
        let mounted = any_mounted(world, e);
        let mut blip = false;
        // A clear while ours has a rider is AnyMounted's, not the body waking.
        if let Some(on) = flip.filter(|&on| on || !mounted) {
            blip = on == sleeping;
            sleeping = on;
            if let Some(mut p) = world.get_mut::<StationaryPins>(e) {
                p.1 = on;
            }
        }
        flags::set(world, e, RESERVED7, sleeping && !mounted);
        // a repeated pin: the body flipped and back between two sends, each a SendNetworkUpdate
        if blip {
            world.entity_mut(e).insert(crate::entity::NetworkDirty);
        }
    }
}

/// `BaseVehicle.AnyMounted`: its `InUse` (`mount::update_mount_flags`). ModularCar's
/// `DetermineIfStationary` is the pose unchanged since the last step, riders or not.
fn any_mounted(world: &World, vehicle: Entity) -> bool {
    flags::has(world, vehicle, flags::IN_USE) && !super::prefab(world, vehicle).is_some_and(|i| i.is("ModularCar"))
}
