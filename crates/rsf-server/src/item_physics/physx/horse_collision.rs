//! `RidableHorse.ProcessCollision` for a horse the scene simulates, and its damage in the world (`rsf_vehicle::horse_harm`).

use std::collections::HashMap;

use bevy_ecs::prelude::*;
use rsf_physx::reports::{Actor, Report};
use rsf_unity::arr;
use rsf_vehicle::Vehicle;
use rsf_vehicle::horse_harm::{DROWNED, Harm, queue_collision};

use super::Scene;
use super::heli_collision::collision_fx;
use crate::base::flags;
use crate::combat::hurt_call::hurt_amount;
use crate::combat::state::is_dead;
use crate::entity::bounds::world_frame;
use crate::vehicle::engine::Engine;

/// port: RidableHorse.OnCollisionEnter — `ProcessCollision` for each touch a horse's body reports, at fixed time `now`.
/// A replay's damage and effect are its pins'.
#[crate::probe::hit]
pub(super) fn on_reports(world: &mut World, reports: &[Report], now: f32) {
    if reports.is_empty() || crate::populate::pinned::active(world) {
        return;
    }
    let Some(s) = world.get_non_send::<Scene>() else { return };
    let cars: HashMap<u32, Entity> = s.cars.iter().map(|c| (c.id, c.e)).collect();
    for r in reports {
        for (me, sign) in [(r.a, 1.0), (r.b, -1.0)] {
            let Actor::Dynamic(id) = me.0 else { continue };
            let Some(&e) = cars.get(&id) else { continue };
            let forward = arr::arr(world_frame(world, e).1.rotate(rsf_physics::v3(0.0, 0.0, 1.0)));
            let Some(mass) = crate::vehicle::horse_px::mass(world, e) else { continue };
            let Some(mut engine) = world.get_mut::<Engine>(e).filter(|en| en.0.kind == rsf_vehicle::Kind::Horse) else { continue };
            if queue_collision(&mut engine.0, r.relative_velocity, arr::scale(r.normal, sign), forward, mass) {
                collision_fx(world, e, arr::vec3(r.point), now);
            }
        }
    }
}

/// `harm` on `e`, whose model the step holds as `v`; false once it is dead or gone.
/// TODO(exact): `RagdollHorse` past its `DismountAllPlayers`: the `BaseAnimalRagdoll` and `Reserved12`; the riders'
/// ragdolls get no velocity, their bodies aren't simulated.
pub fn harm(world: &mut World, e: Entity, v: &mut Vehicle, harm: Harm, now: f32) -> bool {
    if crate::populate::pinned::active(world) {
        return true;
    }
    match harm {
        Harm::Hurt(amount, kind) => hurt_amount(world, e, amount, kind, (kind != DROWNED).then_some(e), false),
        Harm::Riders(amount) => {
            for rider in [crate::vehicle::base_vehicle::get_driver, crate::vehicle::catapult::fire::passenger] {
                if let Some(p) = rider(world, e).filter(|&p| !is_dead(world, p)) {
                    hurt_amount(world, p, amount, crate::combat::damage::COLLISION, Some(e), false);
                }
            }
        }
        Harm::ThrowRiders(_) => crate::vehicle::ragdoll::ragdoll_all_riders(world, e),
        Harm::Ragdoll => crate::vehicle::dismount::dismount_all_players(world, e),
        Harm::Effect => collision_fx(world, e, world_frame(world, e).0, now),
    }
    let Some(engine) = world.get::<Engine>(e) else { return false };
    (v.horse.last_ridden, v.heli.impact.next_collision_fx) = (engine.0.horse.last_ridden, engine.0.heli.impact.next_collision_fx);
    v.flags = flags::get(world, e);
    !is_dead(world, e)
}
