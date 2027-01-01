//! `RigidbodyInterpolation.Interpolate` (`m_Interpolate=1`; FireBall prefabs): before `Update`,
//! Unity writes the transform as the last two step poses lerped by
//! `(Time.time - Time.fixedTime) / fixedDeltaTime`; colliders stay at the step pose. Checked on
//! the Bradley crew capture: flamethrower fireball 4865's Think / NetworkPositionTick poses equal
//! the lerp of free-fall steps (half on a step frame, the newest on the frame after).
//! TODO(exact): rotation stays the step's (Unity slerps it; a wreck crate's `EntityPosition` sends it).

use bevy_ecs::prelude::*;

use super::{PhysxBody, Scene};
use crate::entity::Transform;
use crate::item_physics::net_position::PositionTick;
use crate::item_physics::{FIXED_DT, PhysicsClock};
use crate::math::Vec3;

#[derive(Component, Debug, Clone, Copy)]
pub struct Interp {
    prev: Vec3,
    cur: Vec3,
}

impl Interp {
    pub fn at(p: [f32; 3]) -> Self {
        let p = Vec3::new(p[0], p[1], p[2]);
        Self { prev: p, cur: p }
    }
}

/// After each fixed step: every interpolating body's pose history moves on (a sleeping one's
/// two poses become equal).
pub fn after_step(world: &mut World) {
    let mut q = world.query::<(Entity, &PhysxBody, &Interp)>();
    let live: Vec<(Entity, u32)> = q
        .iter(world)
        .filter_map(|(e, b, _)| match *b {
            PhysxBody::Live { id, .. } => Some((e, id)),
            _ => None,
        })
        .collect();
    let Some(s) = world.get_non_send::<Scene>() else { return };
    let poses: Vec<(Entity, [f32; 3])> = live.into_iter().map(|(e, id)| (e, s.world.state(id).p)).collect();
    for (e, p) in poses {
        if let Some(mut i) = world.get_mut::<Interp>(e) {
            i.prev = i.cur;
            i.cur = Vec3::new(p[0], p[1], p[2]);
        }
    }
}

/// `Vector3.Lerp` (f32, `t` clamped).
fn lerp(a: Vec3, b: Vec3, t: f32) -> Vec3 {
    let t = t.clamp(0.0, 1.0);
    Vec3::new(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t, a.z + (b.z - a.z) * t)
}

/// Rigidbody interpolation (`PhysicsManager`'s pre-Update pose write; native, no managed method to tag)
#[crate::probe::hit("Rigidbody")]
pub fn apply(world: &mut World) {
    let t = (crate::determinism::start::time(world) - world.resource::<PhysicsClock>().0) / FIXED_DT;
    let frame = world.resource::<crate::sim::SimTime>().frame;
    crate::entity::net_cached::with_query::<(Entity, &Interp, &mut Transform, Option<&mut PositionTick>), (), _>(world, |q, w| {
        for (e, i, mut tf, tick) in q.iter_mut(w) {
            let p = lerp(i.prev, i.cur, t);
            tracing::trace!(target: "physx_trace", "interp f{frame} {e:?} t {t} p {:?}", [p.x, p.y, p.z].map(f32::to_bits));
            if tf.position != p {
                tf.position = p;
                if let Some(mut tick) = tick {
                    tick.changed = true;
                }
            }
        }
    });
}
