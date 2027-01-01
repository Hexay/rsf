//! `GroundVehicle`'s tick and its collision damage in the world: what its collisions and hurt triggers queue, dealt every
//! 0.33 s (`collision_damage::do_collision_damage`). The collisions: item_physics/physx/ground_collision.rs.

use bevy_ecs::prelude::*;
use rsf_unity::arr::arr;
use rsf_vehicle::mountable::queue_collision_damage;
use rsf_vehicle::{Kind, Vehicle};

use super::engine::Engine;
use super::engine::env::WorldEnv;
use crate::deployable::ctx;
use crate::entity::{NetId, NetIndex};

/// `QueueCollisionDamage` with the prefab's forces and multiplier.
pub fn queue(world: &mut World, e: Entity, hit: Entity, force: f32) -> f32 {
    let limits = super::prefab(world, e).and_then(|i| i.fields.vehicle.as_ref()?.collision_force);
    let id = ctx::net_id(world, hit);
    let (Some([min, max, multiplier]), Some(mut engine)) = (limits, world.get_mut::<Engine>(e)) else { return 0.0 };
    let g = &mut engine.0.ground;
    (g.min_force, g.max_force, g.multiplier) = (min, max, multiplier);
    queue_collision_damage(g, id, force)
}

/// `base.VehicleFixedUpdate()` of a GroundVehicle with its damage, before the rest of its tick; false once it is gone.
/// A crane's keeps its own fields (`engine::crane`).
pub(super) fn base_fixed_update(world: &mut World, e: Entity, kind: Kind) -> bool {
    if !(matches!(kind, Kind::ModularCar | Kind::Bike | Kind::Snowmobile | Kind::Ram) || kind.is_siege()) {
        return true;
    }
    super::engine::with_engine(world, e, base_tick);
    deal(world, e)
}

fn base_tick(env: &mut WorldEnv, v: &mut Vehicle) {
    if v.kind == Kind::ModularCar {
        rsf_vehicle::base::car_stationary_scope(env, v);
    } else {
        rsf_vehicle::base::stationary_scope(env, v, false);
    }
    let velocity = arr(super::base_vehicle::local_velocity_server(env.world, env.e));
    let (mut cached, mut next) = (v.ground.velocity, v.ground.next_damage_time);
    let due = rsf_vehicle::ground_tick::ground_vehicle_fixed_update(env, v, velocity, &mut cached, &mut next);
    (v.ground.velocity, v.ground.next_damage_time, v.ground.due) = (cached, next, due);
}

/// `damageSinceLastTick` dealt and cleared when the tick found it due; false once the vehicle is gone.
pub(super) fn deal(world: &mut World, e: Entity) -> bool {
    let Some(mut engine) = world.get_mut::<Engine>(e) else { return false };
    if !std::mem::take(&mut engine.0.ground.due) {
        return true;
    }
    for (hit, damage) in std::mem::take(&mut engine.0.ground.damage_since_last_tick) {
        // ModularCar's `hitEntity == null`; the others are hit as themselves
        let Some(hit) = world.resource::<NetIndex>().0.get(&NetId(hit)).copied() else { continue };
        super::collision_damage::do_collision_damage(world, e, hit, damage);
        if world.get_entity(e).is_err() {
            return false;
        }
    }
    true
}

/// port: GroundVehicle.OnHurtTriggerOccupant — what it ran over pushes it back, hurts it and slows it for a second.
#[cfg(feature = "physx")]
#[crate::probe::hit]
pub(super) fn on_hurt_trigger_occupant(world: &mut World, e: Entity, hurt: Entity, now: f32) {
    use super::push_action::Call;
    use crate::item_physics::physx::{car_door, push};
    if world.get_entity(hurt).is_err() || crate::populate::pinned::active(world) {
        return;
    }
    let Some(v) = world.get::<Engine>(e).map(|en| &en.0) else { return };
    let (own, own_mass) = (if v.kind == Kind::Crane { v.crane.velocity } else { v.ground.velocity }, v.car.body.mass);
    let vehicle = ctx::is(world, hurt, "BaseVehicle");
    let theirs = if vehicle { super::base_vehicle::local_velocity_server(world, hurt) } else { crate::deployable::sam::velocity::local_velocity(world, hurt) };
    // RealisticMass: a vehicle's its Rigidbody's, BaseNPC2's own, BaseEntity's 100
    let npc = super::prefab(world, hurt).and_then(|p| p.fields.npc.mass);
    let mass = push::body(world, hurt).filter(|_| vehicle).map(|b| b.mass).or(npc).unwrap_or(100.0);
    let at = crate::entity::bounds::closest_point(world, e, crate::entity::bounds::world_frame(world, hurt).0);
    let momentum = (theirs - rsf_unity::arr::vec3(own)) * mass.min(own_mass);
    for b in [push::body(world, e), car_door::sidecar(world, e)].into_iter().flatten() {
        push::apply(world, &b, &[Call::ForceAt(momentum * 1.25, at)]);
    }
    let w = f64::from;
    let force = w(rsf_unity::arr::magnitude(arr(momentum))) * w(0.1f32) / w(crate::determinism::start::delta(world));
    queue(world, e, e, force as f32);
    if let Some(mut engine) = world.get_mut::<Engine>(e) {
        rsf_vehicle::mountable::set_temp_drag(&mut engine.0.ground, now, 2.25, 1.0);
    }
}

/// Without a scene nothing of it moves.
#[cfg(not(feature = "physx"))]
pub(super) fn on_hurt_trigger_occupant(_: &mut World, _: Entity, _: Entity, _: f32) {}
