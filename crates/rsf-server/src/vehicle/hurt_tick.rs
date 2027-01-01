//! One `TriggerHurtNotChild.OnTick` on one occupant, and `GroundVehicle.GetSpeed` its source
//! multiplier reads. See [`super::hurt`].

use bevy_ecs::prelude::*;

use super::track::Track;
use crate::combat::effects::impact_effect;
use crate::combat::hit::HitInfo;
use crate::entity::bounds::rotation_of;
use crate::entity::{Networkable, Transform};
use crate::truth::StringPool;
use crate::truth::vehicle_parts::HurtTrigger;

/// port: TriggerHurtNotChild.IsInterested + the OnTick body for one occupant.
#[crate::probe::hit]
pub(super) fn tick(world: &mut World, host: Entity, t: &HurtTrigger, player: Entity, entered: f32, now: f32) {
    let mounted_here = world
        .get::<super::Mounted>(player)
        .is_some_and(|m| super::vehicle_of(world, m.seat) == Some(host) || m.root == host);
    let mounted_any = world.get::<super::Mounted>(player).is_some();
    if (t.has_source && (mounted_here || crate::children::has_entity_in_parents(world, player, host))) || (t.ignore_all_vehicle_mounted && mounted_any) {
        return;
    }
    if t.damage_delay > 0.0 && entered + t.damage_delay > now {
        return;
    }
    // A player stands upright: its up is world up.
    let y = rsf_physics::v3(0.0, 1.0, 0.0);
    let up = rotation_of(world, host).mul_native(t.rotation).rotate(y);
    let player_type = world.get::<crate::entity::player::Player>(player).is_some();
    let own_up = if player_type { y } else { rotation_of(world, player).rotate(y) };
    if t.require_up_axis && up.dot(own_up) < 0.0 {
        return;
    }
    let mut amount = t.damage_per_second / t.tick_rate;
    // `IHurtTriggerUser` (the multiplier, the driver as initiator): ground vehicles, trains and horses
    // (hunt-12 s30: a standing horse's front trigger hurt for 0).
    let user = t.has_source && super::prefab(world, host).is_some_and(|p| ["GroundVehicle", "TrainCar", "RidableHorse"].iter().any(|c| p.is(c)));
    if t.use_source_multiplier && user {
        amount *= user_speed(world, host).abs();
    }
    if super::hurt_volume::is_npc(world, player) {
        amount *= t.npc_multiplier;
    }
    let Some(pos) = world.get::<Transform>(player).map(|tf| rsf_physics::Vec3::from(tf.position)) else { return };
    let at = pos + y;
    // `item is BasePlayer || item is BaseNpc`: a Gen2 animal (`BaseNPC2`) hits no material.
    let flesh_hit = player_type || crate::npc::is(world, player) || super::prefab(world, player).is_some_and(|p| p.is("BaseNpc"));
    let flesh = if flesh_hit { world.resource::<StringPool>().get("Flesh") } else { 0 };
    let initiator = if user { super::base_vehicle::player_damage_initiator(world, host) } else { None };
    tracing::debug!(
        "hurt trigger {} of {:?} on player {:?}: {amount}",
        t.path,
        world.get::<Networkable>(host).map(|n| n.id.0),
        world.get::<Networkable>(player).map(|n| n.id.0)
    );
    let mut info = HitInfo::new_damage(Some(initiator.unwrap_or(host)), player, t.damage_type, amount, at, rsf_physics::Vec3::ZERO);
    info.hit_position_local = rsf_physics::v3(0.0, 1.0, 0.0);
    info.hit_normal_world = rsf_physics::v3(0.0, 1.0, 0.0);
    info.hit_material = flesh;
    crate::melee::on_attacked(world, player, &mut info);
    if user && crate::deployable::ctx::is(world, host, "GroundVehicle") {
        super::ground_damage::on_hurt_trigger_occupant(world, host, player, now);
    }
    if t.hit_impacts && world.get_entity(player).is_ok() {
        impact_effect(world, &info, None);
    }
}

/// What a vehicle's own triggers go by: `TrainCar.GetTrackSpeed` of a car we move, else [`speed`].
pub(super) fn user_speed(world: &World, e: Entity) -> f32 {
    if super::engine::train_move::simulated(world, e) {
        return super::engine::train_sets::track_speed(world, e);
    }
    speed(world, e)
}

/// port: GroundVehicle.GetSpeed — the pinned body's velocity along its forward.
#[crate::probe::hit]
pub fn speed(world: &World, e: Entity) -> f32 {
    if let Some(v) = super::track_pins::pinned_speed(world, e) {
        return v;
    }
    if let Some(v) = cached_velocity(world, e) {
        return if super::base_vehicle::is_moving(world, e) { dot_forward(world, e, v) } else { 0.0 };
    }
    #[cfg(feature = "physx")]
    if let Some(v) = super::car_px::velocity(world, e) {
        if !super::base_vehicle::is_moving(world, e) {
            return 0.0;
        }
        return dot_forward(world, e, v);
    }
    // TODO(exact): BaseSubmarine keeps `Velocity` from its last VehicleFixedUpdate; ours is the body's now
    #[cfg(feature = "physx")]
    if crate::item_physics::physx::sub_drive::holds(world, e) {
        let v = super::base_vehicle::local_velocity_server(world, e);
        return if super::base_vehicle::is_moving(world, e) { dot_forward(world, e, v) } else { 0.0 };
    }
    let Some(v) = world.get::<Track>(e).and_then(Track::velocity) else { return 0.0 };
    dot_forward(world, e, v)
}

/// `GroundVehicle.Velocity` where the model keeps it as vanilla does, from its last tick: a crane's, a moving train's
/// (`forward * GetTrackSpeed()`).
pub(super) fn cached_velocity(world: &World, e: Entity) -> Option<rsf_physics::Vec3> {
    let v = &world.get::<super::engine::Engine>(e)?.0;
    if v.kind == rsf_vehicle::Kind::Train && super::engine::train_move::simulated(world, e) {
        return Some(super::engine::train_tick::velocity(world, e));
    }
    (v.kind == rsf_vehicle::Kind::Crane).then(|| rsf_physics::v3(v.crane.velocity[0], v.crane.velocity[1], v.crane.velocity[2]))
}

/// `Vector3.Dot(v, transform.forward)`
fn dot_forward(world: &World, e: Entity, v: rsf_physics::Vec3) -> f32 {
    let fwd = rsf_unity::unity::rotate(rotation_of(world, e), rsf_physics::v3(0.0, 0.0, 1.0));
    rsf_unity::unity::dot_v(v, fwd)
}
