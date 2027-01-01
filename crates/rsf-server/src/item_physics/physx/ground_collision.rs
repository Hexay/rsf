//! `GroundVehicle.ProcessCollision` for the cars, bikes, snowmobiles, cranes and siege weapons the scene simulates;
//! the damage is dealt by their next tick (`vehicle::ground_damage`).

use std::collections::HashMap;

use bevy_ecs::prelude::*;
use rsf_physics::rigid::shape_pose;
use rsf_physx::reports::{Actor, Report};
use rsf_unity::arr;

use super::Scene;
use super::car_shapes::solid;
use super::heli_collision::collision_fx;
use crate::deployable::ctx;
use crate::entity::{NetId, NetIndex};
use crate::vehicle::engine::Engine;
use crate::vehicle::ground_damage;

/// port: GroundVehicle.OnCollisionEnter — for each touch a vehicle's own body reports, at fixed time `now`. A replay's
/// damage is its pins' (clock `car_damage`).
/// port: Bike.OnCollision — its sidecar's body, whose hinge holds the only `EntityCollisionMessage` of these prefabs.
#[crate::probe::hit]
pub(super) fn on_reports(world: &mut World, reports: &[Report], now: f32) {
    if reports.is_empty() || crate::populate::pinned::active(world) {
        return;
    }
    let Some(s) = world.get_non_send::<Scene>() else { return };
    let child = |c: &super::cars::CarPx| c.door.as_ref().map(|d| (d.id, (c.e, true)));
    let bodies: HashMap<u32, (Entity, bool)> = s.cars.iter().flat_map(|c| [Some((c.id, (c.e, false))), child(c)]).flatten().collect();
    for r in reports {
        for (me, them) in [(r.a, r.b), (r.b, r.a)] {
            let (Actor::Dynamic(id), false) = (me.0, them.0 == Actor::Gone) else { continue };
            let Some(&(e, hinged)) = bodies.get(&id).filter(|b| ctx::is(world, b.0, "GroundVehicle")) else { continue };
            let other = match them.0 {
                Actor::Dynamic(id) => bodies.get(&id).map(|b| b.0),
                _ => None,
            };
            if hinged && (other == Some(e) || !ctx::is(world, e, "Bike")) {
                continue;
            }
            let hit = if hinged { Some(e) } else { collider_entity(world, e, me.1) };
            if let Some(hit) = hit {
                process_collision(world, e, hit, r, other.is_some_and(|o| ctx::is(world, o, "RidableHorse")), now);
            }
        }
    }
}

/// `contact.thisCollider.ToBaseEntity()`: the entity whose collider is solid shape `i` of `e`'s actor.
fn collider_entity(world: &World, e: Entity, i: u32) -> Option<Entity> {
    let body = &world.get::<Engine>(e)?.0.car.body;
    let (_, words) = body.shapes.iter().zip(body.owners.iter()).filter(|(s, _)| solid(s)).nth(i as usize)?;
    let id = NetId(shape_pose::owner(words)?.entity);
    world.resource::<NetIndex>().0.get(&id).copied()
}

/// port: GroundVehicle.ProcessCollision
/// port: BatteringRam.ProcessCollision — not its head's collider.
#[crate::probe::hit]
fn process_collision(world: &mut World, e: Entity, hit: Entity, r: &Report, horse: bool, now: f32) {
    if ctx::is(world, hit, "BatteringRamHead") {
        return;
    }
    let [x, y, z] = r.impulse;
    let mut force = arr::magnitude([x, y * 0.5, z]) / crate::item_physics::FIXED_DT;
    if horse {
        force *= 0.5;
    }
    let share = ground_damage::queue(world, e, hit, force);
    tracing::debug!("touch {now} ent {} hit {} force {force} share {share}: {r:?}", ctx::net_id(world, e), ctx::net_id(world, hit));
    if share > 0.0 {
        collision_fx(world, e, arr::vec3(r.point), now);
    }
}
