//! A simulated MagnetCrane's Rigidbody (`Car::body`, item_physics/physx/cars): the tensor its tick blends, the arm's
//! colliders its Animator moves, and the `SleepingCollider` that is active while it sleeps.

use bevy_ecs::prelude::*;
use rsf_physics::library::{ColliderLibrary, Trs};
use rsf_physics::rigid::attach::owner_words;
use rsf_physics::rigid::shape_pose::owner;
use rsf_vehicle::Vehicle;
use rsf_vehicle::math::V3;

use super::car_body_live::{data, shape_words};
use super::conditionals::body_data::BodyCollider;
use super::engine::Engine;
use crate::item_physics::physx::cars;

const SLEEPING_COLLIDER: &str = "Server/SleepingCollider";

/// port: MagnetCrane.VehicleFixedUpdate's `ResetInertiaTensor` and `inertiaTensor = Lerp(inertiaTensor, custom, 0.5)`.
pub fn blend_inertia_tensor(world: &mut World, e: Entity, v: &mut Vehicle, custom: V3) {
    if cars::state(world, e).is_none() {
        return;
    }
    let body = &mut v.car.body;
    match body.unity_reset_inertia_tensor() {
        Ok(true) => cars::store_mass(world, e, body, true),
        Ok(false) => {}
        Err(why) => return tracing::debug!("crane tensor: {why}"),
    }
    let i = body.inertia();
    tracing::debug!(target: "physx_trace", "crane tensor {} {:08x} {:08x} {:08x}", v.id, i.x.to_bits(), i.y.to_bits(), i.z.to_bits());
    let t = rsf_unity::arr::lerp([i.x, i.y, i.z], custom, 0.5);
    body.unity_set_inertia_tensor(rsf_physics::v3(t[0], t[1], t[2]));
    cars::store_mass(world, e, body, false);
}

/// Collider `c`'s chain `step` Animator steps after spawn, if the Animator has moved it off the prefab's.
fn posed<'l>(lib: &'l ColliderLibrary, id: u32, step: u32, c: &BodyCollider) -> Option<&'l [Trs]> {
    let same = |chain: &[Trs]| chain.len() == c.levels.len() && chain.iter().zip(&c.levels).all(|(a, b)| a.position == b.position && a.scale == b.scale);
    let part = lib.prefab(id)?.iter().position(|p| same(&p.chain))?;
    lib.crane_poses(id)?.pose(part as u32, step)
}

/// The arm's shapes where the Animator's step left their colliders (Unity's transform sync before the scene steps).
/// TODO(exact): the sync is taken to place every collider kind as its creation does; proven for boxes only.
pub fn pose_arm(world: &mut World, e: Entity, lib: &ColliderLibrary, id: u32, step: u32) {
    if cars::state(world, e).is_none() {
        return;
    }
    let (Some((_, prefab, _)), Some(mut body)) = (data(world, e), super::car_body_live::car_body(world, e)) else { return };
    let root = super::car_sync::chain(world, e);
    let mut moved = Vec::new();
    for i in 0..body.shapes.len() {
        let Some(o) = owner(&body.owners[i]) else { continue };
        let Some(c) = prefab.colliders.iter().find(|c| c.shape.kind() == o.kind && c.shape.center() == o.center && c.levels == o.levels) else { continue };
        let Some(at) = posed(lib, id, step, c) else { continue };
        let chain: Vec<Trs> = root.iter().chain(at).copied().collect();
        match shape_words(c, &chain, &root) {
            Ok(w) if w != body.shapes[i] => {
                body.shapes[i] = w;
                moved.push(i);
            }
            Ok(_) => {}
            Err(why) => tracing::debug!("crane arm: {why}"),
        }
    }
    if let Some(mut en) = world.get_mut::<Engine>(e) {
        en.0.car.body = body;
    }
    cars::move_shapes(world, e, &moved);
}

/// port: MagnetCrane.VehicleFixedUpdate's `sleepingCollider.SetActive(rigidBody.IsSleeping())`; the next step rebuilds
/// the actor with its boxes or without (`cars::sync`). TODO(exact): Unity attaches them to the living actor.
pub fn sync_sleeping_collider(world: &mut World, e: Entity, v: &mut Vehicle) {
    let (Some(st), Some((id, prefab, _))) = (cars::state(world, e), data(world, e)) else { return };
    let own: Vec<&BodyCollider> = prefab.colliders.iter().filter(|c| c.path == SLEEPING_COLLIDER).collect();
    let body = &mut v.car.body;
    let held = |w: &[u32]| owner(w).is_some_and(|o| own.iter().any(|c| c.shape.center() == o.center && c.levels == o.levels));
    let on = st.sleeping == 1;
    if own.is_empty() || body.owners.iter().any(|w| held(w)) == on {
        return;
    }
    if !on {
        let keep: Vec<bool> = body.owners.iter().map(|w| !held(w)).collect();
        let (mut a, mut b) = (keep.iter(), keep.iter());
        body.shapes.retain(|_| a.next() == Some(&true));
        body.owners.retain(|_| b.next() == Some(&true));
        return;
    }
    let root = super::car_sync::chain(world, e);
    for c in own {
        let chain: Vec<Trs> = root.iter().chain(&c.levels).copied().collect();
        match shape_words(c, &chain, &root) {
            Ok(w) => {
                body.shapes.push(w);
                body.owners.push(owner_words(id, c.shape.kind(), c.shape.center(), &c.levels, &[]));
            }
            Err(why) => tracing::debug!("crane sleeping collider: {why}"),
        }
    }
}
