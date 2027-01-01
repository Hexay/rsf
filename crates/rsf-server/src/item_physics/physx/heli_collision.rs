//! `BaseHelicopter.ProcessCollision` for a helicopter the scene simulates: crash effect, bounce, delayed damage.
//! TODO(exact): a CH47's (`BaseHelicopter` too) body is not in the scene.

use std::collections::HashMap;

use bevy_ecs::prelude::*;
use rsf_physics::{Vec3, v3};
use rsf_physx::reports::{Actor, Report};
use rsf_unity::mathf::inverse_lerp;

use super::entity_actors::owner;
use super::{Scene, push};
use crate::deployable::ctx;
use crate::entity::bounds::world_frame;
use crate::entity::invoke::Invoke;
use crate::vehicle::engine::Engine;
use crate::vehicle::push_action::Call;

pub const DELAYED_IMPACT_DAMAGE: &str = "BaseHelicopter.DelayedImpactDamage";
/// The layers `ProcessCollision` takes a hit from.
const HIT_LAYERS: u32 = 0x48A1_8101;

fn vec(a: [f32; 3]) -> Vec3 {
    v3(a[0], a[1], a[2])
}

fn up(world: &World, e: Entity) -> Vec3 {
    world_frame(world, e).1.rotate(v3(0.0, 1.0, 0.0))
}

/// port: BaseHelicopter.OnCollisionEnter — `ProcessCollision` for each touch a helicopter's body reports, at fixed time `now`.
#[crate::probe::hit]
pub(super) fn on_reports(world: &mut World, reports: &[Report], now: f32) {
    if reports.is_empty() {
        return;
    }
    let Some(s) = world.get_non_send::<Scene>() else { return };
    let vehicles: HashMap<u32, Entity> = s.cars.iter().map(|c| (c.id, c.e)).chain(s.rides.iter().map(|r| (r.id, r.e))).collect();
    for r in reports {
        let normal = vec(r.normal);
        for (me, them, layer, normal) in [(r.a, r.b, r.layers[1], normal), (r.b, r.a, r.layers[0], normal * -1.0)] {
            let Actor::Dynamic(id) = me.0 else { continue };
            let Some(&e) = vehicles.get(&id).filter(|&&e| ctx::is(world, e, "BaseHelicopter")) else { continue };
            let other = match them.0 {
                Actor::Dynamic(id) if vehicles.contains_key(&id) => vehicles.get(&id).copied(),
                a => world.get_non_send::<Scene>().and_then(|s| owner(&s.cells, a, them.1)).map(|o| o.0),
            };
            let spared = |o: Entity| ["Parachute", "RidableHorse", "MagnetCrane"].iter().any(|c| ctx::is(world, o, c));
            if them.0 != Actor::Gone && (1u32.checked_shl(layer).unwrap_or(0) & HIT_LAYERS == 0 || other.is_some_and(spared)) {
                continue;
            }
            process_collision(world, e, r, normal, now);
        }
    }
}

/// port: BaseHelicopter.ProcessCollision — past its layer and entity checks. A replay's damage and effect are its pins'
/// (`heli_damage`, `vehicle_collisions`).
#[crate::probe::hit]
fn process_collision(world: &mut World, e: Entity, r: &Report, normal: Vec3, now: f32) {
    let pinned = crate::populate::pinned::active(world);
    let upright = up(world, e).y;
    let Some(mut engine) = world.get_mut::<Engine>(e) else { return };
    let impact = &mut engine.0.heli.impact;
    let num = inverse_lerp(7.0, 30.0, rsf_unity::arr::magnitude(r.relative_velocity));
    if now < impact.next_damage || num.is_nan() || num <= 0.0 {
        return;
    }
    if impact.take(num, upright, now) && !pinned {
        collision_fx(world, e, vec(r.point), now);
    }
    if let Some(b) = push::body(world, e) {
        push::apply(world, &b, &[Call::ForceAt(normal * (1.0 + 3.0 * num) * b.mass, vec(r.point))]);
    }
    if !pinned {
        crate::entity::invoke_lockstep::invoke(world, e, Invoke::DelayedImpactDamage, 0.015);
    }
}

/// port: BaseVehicle.TryShowCollisionFX(Vector3)
/// port: BaseSubmarine.GetCollisionFX — below 2 m its own; every other vehicle's is `crash_effect`.
#[crate::probe::hit]
pub(super) fn collision_fx(world: &mut World, e: Entity, contact: Vec3, now: f32) {
    let under = super::sub_drive::holds(world, e) && super::sub_drive::depth(world, e).is_some_and(|d| d > 2.0);
    let effect = |v: &crate::truth::vehicle::VehicleFields| if under { v.underwater_crash_effect.clone() } else { v.crash_effect.clone() };
    let Some(path) = ctx::prefab(world, e).and_then(|i| effect(i.fields.vehicle.as_ref()?)) else { return };
    let Some(mut engine) = world.get_mut::<Engine>(e) else { return };
    let next = &mut engine.0.heli.impact.next_collision_fx;
    if now < *next {
        return;
    }
    *next = now + 0.25;
    let at = world_frame(world, e).0;
    let normal = up(world, e);
    crate::combat::effects::run_at(world, &path, contact + (at - contact) * 0.25, normal, 0);
}

/// `Invoke(DelayedImpactDamage)`: the hits summed since the last.
pub fn delayed(world: &mut World, e: Entity) {
    let Some(pending) = world.get_mut::<Engine>(e).map(|mut en| std::mem::take(&mut en.0.heli.impact.pending)) else { return };
    crate::vehicle::heli_damage::delayed_impact_damage(world, e, pending, None);
}
