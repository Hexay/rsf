//! A simulated MagnetCrane's Rigidbody (`Car::body`, item_physics/physx/cars): the tensor its tick blends, the arm's
//! colliders its Animator moves, and the `SleepingCollider` that is active while it sleeps.

use bevy_ecs::prelude::*;
use rsf_physics::library::{ColliderLibrary, Trs};
use rsf_physics::rigid::attach::owner_words;
use rsf_physics::rigid::body::Body;
use rsf_physics::rigid::closest::Pose;
use rsf_physics::rigid::shape_pose::owner;
use rsf_physics::{Quat, Vec3, quat, v3};
use rsf_unity::unity::transform::{Local, inverse_transform_point, local, local_for_world, world_position, world_rotation};
use rsf_vehicle::Vehicle;
use rsf_vehicle::math::V3;

use super::car_body_live::{data, shape_pose, shape_words};
use super::conditionals::body_data::BodyCollider;
use super::engine::Engine;
use crate::entity::Networkable;
use crate::item_physics::physx::{car_door, cars};
use crate::physics::Physics;

const SLEEPING_COLLIDER: &str = "Server/SleepingCollider";
/// Everything below the GameObject that holds the crane's Animator.
const ANIMATOR: &str = "Crane/";

/// port: MagnetCrane.VehicleFixedUpdate's `ResetInertiaTensor` and `inertiaTensor = Lerp(inertiaTensor, custom, 0.5)`.
#[crate::probe::hit]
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

/// Collider `c`'s chain below the root `step` Animator steps after spawn, the Animator's node turned to `node`.
/// Triggers aren't in the library: their ancestors come from the parts that share them.
fn bones(lib: &ColliderLibrary, id: u32, step: u32, node: Quat, c: &BodyCollider) -> Vec<Trs> {
    let (parts, poses) = (lib.prefab(id).unwrap_or_default(), lib.crane_poses(id));
    let mut out = c.levels.clone();
    for i in 0..out.len() {
        let shared = parts.iter().position(|p| p.chain.get(..=i) == Some(&c.levels[..=i]));
        if let Some(at) = shared.and_then(|k| poses?.pose(k as u32, step)) {
            out[i] = at[i];
        }
    }
    out[0].rotation = node;
    out
}

/// The cranes in the scene whose Animator has stepped: entity, prefab, the step it is at.
fn animated(world: &mut World, lib: &ColliderLibrary) -> Vec<(Entity, u32, u32)> {
    let cranes = cars::wanted(world).into_iter().filter_map(|e| {
        let id = world.get::<Networkable>(e)?.prefab_id;
        let step = world.get::<super::Vehicle>(e)?.animator_steps;
        (step > 0 && lib.crane_poses(id).is_some() && cars::state(world, e).is_some()).then_some((e, id, step))
    });
    cranes.collect()
}

/// port: Bike.AwakeBikePhysicsTick's `duplicateSidecarCapsule.SetPositionAndRotation`: the bike's own copy of the
/// sidecar's world colliders goes where the hinged ones are. `body`: the running step's (`with_engine` stores it after).
pub fn sync_sidecar_capsule(world: &mut World, e: Entity, body: &mut Body) {
    const REAL: &str = "/SidecarCols";
    const COPY: &str = "/DupeSidecarColliders";
    let (Some((_, prefab, _)), Some(hinge)) = (data(world, e), car_door::levels(world, e)) else { return };
    let Some(real) = prefab.colliders.iter().find(|c| c.path.ends_with(REAL)) else { return };
    let of = |l: &Trs| Local { position: l.position, rotation: l.rotation, scale: l.scale };
    let root: Vec<Local> = super::car_sync::chain(world, e).iter().map(of).collect();
    let real: Vec<Local> = root.iter().copied().chain(hinge.iter().copied()).chain(real.levels[hinge.len()..].iter().map(of)).collect();
    let (p, q) = (world_position(&real), world_rotation(&real));
    let moved = place_shapes(world, e, body, |c| {
        let (copy, above) = c.levels.split_last().filter(|_| c.path.ends_with(COPY))?;
        let parents: Vec<Local> = root.iter().copied().chain(above.iter().map(of)).collect();
        let own: Vec<Local> = parents.iter().copied().chain([of(copy)]).collect();
        let at = Trs { position: inverse_transform_point(&parents, p), rotation: local_for_world(&own, q), scale: copy.scale };
        Some(above.iter().copied().chain([at]).collect())
    });
    if !moved.is_empty() {
        cars::move_shapes_of(world, e, body.shapes.clone(), &moved);
    }
}

/// Unity's transform sync of the colliders that `at` gives a new chain: each shape is
/// re-placed (its geometry keeps the scale it was made with), one that comes out in the same place is left alone, and
/// the explicit tensor means no mass round. Every pose of 12 captured steps matches (tools/tap VehicleStepTap).
/// TODO(exact): the native test for "same place" isn't read; it lets a rotation pass that is off by ulps, not a sign flip.
fn sync_shapes(world: &mut World, e: Entity, at: impl Fn(&BodyCollider) -> Option<Vec<Trs>>) {
    let Some(mut body) = super::car_body_live::car_body(world, e) else { return };
    let moved = place_shapes(world, e, &mut body, at);
    if moved.is_empty() {
        return;
    }
    if let Some(mut en) = world.get_mut::<Engine>(e) {
        en.0.car.body = body;
    }
    cars::move_shapes(world, e, &moved);
}

/// `sync_shapes` on `body` alone: the shapes it moved.
fn place_shapes(world: &World, e: Entity, body: &mut Body, at: impl Fn(&BodyCollider) -> Option<Vec<Trs>>) -> Vec<(usize, Pose)> {
    let mut moved = Vec::new();
    let Some((_, prefab, _)) = data(world, e) else { return moved };
    let root = super::car_sync::chain(world, e);
    for i in 0..body.shapes.len() {
        let Some(o) = owner(&body.owners[i]) else { continue };
        let Some(c) = prefab.colliders.iter().find(|c| c.shape.kind() == o.kind && c.shape.center() == o.center && c.levels == o.levels) else { continue };
        let Some(below) = at(c) else { continue };
        let chain: Vec<Trs> = root.iter().chain(&below).copied().collect();
        let (p, q) = shape_pose(c, &chain, &root);
        let held = |k: usize| f32::from_bits(body.shapes[i][k]);
        if v3(held(6), held(7), held(8)) == p && rsf_unity::unity::eq(quat(held(2), held(3), held(4), held(5)), q) {
            continue;
        }
        body.set_shape_local_pose(i, p, q);
        moved.push((i, Pose { q, p }));
    }
    moved
}

/// The Animator's root motion, before the scene steps: it assigns its node the world rotation it reads there, which
/// comes back with other rounding, so every collider below follows; a rotation that comes back the same moves none.
pub fn write_animator_nodes(world: &mut World) {
    let Some(phys) = world.get_resource::<Physics>().cloned() else { return };
    for (e, id, step) in animated(world, &phys.library) {
        let Some(was) = animator_node(world, e) else { continue };
        let mut chain: Vec<Local> = super::car_sync::chain(world, e).into_iter().map(|l| Local { position: l.position, rotation: l.rotation, scale: l.scale }).collect();
        chain.push(local(Vec3::ZERO, was));
        let node = local_for_world(&chain, world_rotation(&chain));
        if node == was {
            continue;
        }
        if let Some(mut v) = world.get_mut::<super::Vehicle>(e) {
            v.animator_node = Some(node);
        }
        sync_shapes(world, e, |c| c.path.starts_with(ANIMATOR).then(|| bones(&phys.library, id, step - 1, node, c)));
    }
}

/// The bones the Animator's step moved, written after the scene stepped: their colliders follow on the body's new pose.
pub fn pose_bones(world: &mut World) {
    let Some(phys) = world.get_resource::<Physics>().cloned() else { return };
    let lib = &phys.library;
    for (e, id, step) in animated(world, lib) {
        if !lib.crane_poses(id).is_some_and(|p| p.moves_at(step)) {
            continue;
        }
        let Some(node) = animator_node(world, e) else { continue };
        sync_shapes(world, e, |c| c.path.starts_with(ANIMATOR).then(|| bones(lib, id, step, node, c)).filter(|b| *b != bones(lib, id, step - 1, node, c)));
    }
}

/// The local rotation of the Animator's node: the prefab's until the Animator has written another.
fn animator_node(world: &World, e: Entity) -> Option<Quat> {
    if let Some(q) = world.get::<super::Vehicle>(e)?.animator_node {
        return Some(q);
    }
    let (_, prefab, _) = data(world, e)?;
    prefab.colliders.iter().find(|c| c.path.starts_with(ANIMATOR)).map(|c| c.levels[0].rotation)
}

/// port: MagnetCrane.VehicleFixedUpdate's `sleepingCollider.SetActive(rigidBody.IsSleeping())`; the next step rebuilds
/// the actor with its boxes or without (`cars::sync`). TODO(exact): Unity attaches them to the living actor.
#[crate::probe::hit]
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
