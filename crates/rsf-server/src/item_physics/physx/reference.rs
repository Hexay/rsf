//! A replay's recorded track of a dropped item (`item_tracks`) as the reference for its PhysX
//! body. At each of our body's sleeps one `physx-rest` line compares its rest pose and time with
//! vanilla's last recorded pose (and the first time vanilla sent it), and counts the leading
//! vanilla samples whose position our body also reached bit for bit (`path`: where the
//! trajectories split).

use std::collections::HashSet;

use bevy_ecs::prelude::*;

use crate::entity::Networkable;
use crate::item_physics::track::{TrackPin, take_fresh};
use crate::math::unity::euler_angles;

#[derive(Component, Debug, Clone)]
pub struct Reference {
    pin: TrackPin,
    /// Every position our body has had, as bits.
    path: HashSet<[u32; 3]>,
}

pub fn claim(world: &mut World, e: Entity) {
    if let Some(pin) = take_fresh(world, e) {
        world.entity_mut(e).insert(Reference { pin, path: HashSet::new() });
    }
}

fn bits(v: [f32; 3]) -> [u32; 3] {
    v.map(f32::to_bits)
}

pub fn record(world: &mut World, e: Entity, p: [f32; 3]) {
    if let Some(mut r) = world.get_mut::<Reference>(e) {
        r.path.insert(bits(p));
    }
}

pub fn report(world: &mut World, e: Entity, now: f32, st: &rsf_physx::State) {
    let uid = world.get::<Networkable>(e).map_or(0, |n| n.id.0);
    let clock = crate::populate::pinned::clock(world);
    let rot = euler_angles(rsf_physics::quat(st.q[0], st.q[1], st.q[2], st.q[3]));
    let (ours_p, ours_r) = (st.p, [rot.x, rot.y, rot.z]);
    let Some(Reference { pin, path }) = world.get::<Reference>(e) else {
        tracing::info!("physx-rest uid {uid} fixed {now:.4} pos {ours_p:?} no reference");
        return;
    };
    let Some(last) = pin.steps.back() else { return };
    let rest_t = pin.steps.iter().find(|s| bits(s.pos) == bits(last.pos) && bits(s.rot) == bits(last.rot)).map_or(last.t, |s| s.t);
    let dpos = (0..3).map(|i| (ours_p[i] - last.pos[i]).powi(2)).sum::<f32>().sqrt();
    let exact = bits(ours_p) == bits(last.pos) && bits(ours_r) == bits(last.rot);
    let shared = pin.steps.iter().take_while(|s| path.contains(&bits(s.pos))).count();
    let split = pin.steps.get(shared).map(|s| (s.t, s.pos));
    tracing::info!(
        "physx-rest uid {uid} vanilla {} exact {exact} dpos {dpos:.3e} path {shared}/{} split {split:?} ours_t {:.3} vanilla_t {rest_t:.3} pos {ours_p:?} vanilla {:?} rot {ours_r:?} vanilla {:?}",
        pin.uid,
        pin.steps.len(),
        clock.unwrap_or(f64::NAN),
        last.pos,
        last.rot,
    );
}
