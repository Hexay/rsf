//! A saved body as vanilla held it at the window's start save (BodyTap `save_body`, replays only):
//! the save keeps Euler angles, which are not the in-memory quaternion, and no velocities. Vanilla
//! itself rounds through Euler on load (`BaseEntity.Load`: `Quaternion.Euler(rot)`), so live play
//! keeps the save's angles; a replay of a live save takes the recorded pose and motion.

use bevy_ecs::prelude::*;
use rsf_physics::{Quat, quat};

use crate::entity::Transform;
use crate::entity::bounds::StoredRotation;
use crate::gather::pins::SpawnPins;

/// A record counts for the start save up to this long after the save's clock (same frame).
const SAME_FRAME: f32 = 0.05;

pub struct Recorded {
    pub v: [f32; 3],
    pub w: [f32; 3],
    pub asleep: bool,
}

fn f(b: u32) -> f32 {
    f32::from_bits(b)
}

/// Puts vanilla's recorded pose at the start save on `e` (net id `uid`) and returns its motion.
pub fn restore(world: &mut World, e: Entity, uid: u64) -> Option<Recorded> {
    let loaded = world.get_resource::<crate::persist::clocks::LoadedAt>()?.time;
    crate::entity::id_pins::vanilla_rows(world, uid).then_some(())?;
    let pins = world.get_resource::<SpawnPins>()?;
    let ticks = pins.clocks.save_body.get(&uid.to_string())?;
    let t = ticks.iter().rev().find(|t| t.tt.is_some_and(|tt| f(tt) <= loaded + SAME_FRAME))?.clone();
    let (q, p) = (t.q?, t.pos?);
    let q: Quat = quat(f(q[0]), f(q[1]), f(q[2]), f(q[3]));
    let pos = crate::math::Vec3::new(f(p[0]), f(p[1]), f(p[2]));
    let mut tf = world.get_mut::<Transform>(e)?;
    let (moved, euler) = (tf.position != pos, tf.rotation);
    tf.position = pos;
    let loaded = crate::math::unity::builtins::euler3(euler.x, euler.y, euler.z);
    tracing::debug!(
        "physx-saved uid {uid} moved {moved} q_exact {} angle {:.3e} asleep {:?}",
        loaded == q,
        crate::math::unity::angle(loaded, q),
        t.on
    );
    world.entity_mut(e).insert(StoredRotation { q, euler });
    let v3 = |b: Option<[u32; 3]>| b.map_or([0.0; 3], |b| [f(b[0]), f(b[1]), f(b[2])]);
    Some(Recorded { v: v3(t.v), w: v3(t.w), asleep: t.on.unwrap_or(true) })
}
