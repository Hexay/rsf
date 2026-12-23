//! `vehicleLiftAnim` (the legacy Animation of the LiftUp clip) and the poses of what hangs on the platform.
//! When the clip advances: docs/server/VEHICLES.md § Car lift.

use bevy_ecs::prelude::*;
use rsf_physics::{Obb, Quat, Vec3};
use rsf_unity::unity::transform::{Local, local, transform_point, world_position, world_rotation};

use super::CarLift;
use crate::entity::Networkable;
use crate::entity::net_cached::with_query;
use crate::truth::car_lift::{CarLiftDef, Joint, chain};

/// `vehicleLiftAnim[animName]`.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Anim {
    pub time: f32,
    pub speed: f32,
    pub playing: bool,
    /// The clip time the joints were last posed at; `None`: never, the prefab's pose.
    pub sampled: Option<f32>,
}

impl Anim {
    /// One frame. Past an end the clip stops there: the joints keep the end's pose, `time` rewinds.
    pub fn advance(&mut self, dt: f32, length: f32) {
        if !self.playing {
            return;
        }
        self.time += self.speed * dt;
        self.sampled = Some(self.time.clamp(0.0, length)); // clamp-ok: a clip's length is positive
        if self.time > length || self.time < 0.0 {
            self.playing = false;
            self.time = 0.0;
        }
    }
}

pub fn def(world: &World, e: Entity) -> Option<&CarLiftDef> {
    crate::deployable::ctx::prefab(world, e)?.fields.car_lift.as_deref()
}

fn posed(world: &World, e: Entity, joints: impl Fn(&CarLiftDef) -> &[Joint]) -> Option<Vec<Local>> {
    let d = def(world, e)?;
    let sampled = world.get::<CarLift>(e).and_then(|l| l.anim.sampled);
    let root = local(crate::entity::bounds::position(world, e)?, crate::entity::bounds::rotation_of(world, e));
    Some(chain(root, joints(d), sampled))
}

/// `vehicleLift.transform.position`.
pub fn lift_position(world: &World, e: Entity) -> Option<Vec3> {
    posed(world, e, |d| &d.vehicle_lift).map(|c| world_position(&c))
}

/// `vehicleLiftPos` in the world.
pub fn snap_pose(world: &World, e: Entity) -> Option<(Vec3, Quat)> {
    posed(world, e, |d| &d.vehicle_lift_pos).map(|c| (world_position(&c), world_rotation(&c)))
}

/// `occupantTrigger`'s box and `interestLayers`.
pub fn occupant_zone(world: &World, e: Entity) -> Option<(Obb, i32)> {
    let c = posed(world, e, |d| &d.occupant_zone)?;
    let d = def(world, e)?;
    let scale = c.iter().fold(Vec3::ONE, |s, l| s.mul_elem(l.scale));
    Some((Obb { center: transform_point(&c, d.zone_center), rotation: world_rotation(&c), half: d.zone_size.mul_elem(scale) * 0.5 }, d.zone_layers))
}

/// Each lift's clip, one frame on.
pub fn animate(world: &mut World) {
    let dt = world.resource::<crate::sim::SimTime>().delta;
    let playing: Vec<Entity> = with_query::<(Entity, &CarLift), With<Networkable>, _>(world, |q, w| q.iter(w).filter(|(_, l)| l.anim.playing).map(|(e, _)| e).collect());
    for e in playing {
        let Some(length) = def(world, e).map(|d| d.length) else { continue };
        if let Some(mut l) = world.get_mut::<CarLift>(e) {
            l.anim.advance(dt, length);
        }
    }
}
