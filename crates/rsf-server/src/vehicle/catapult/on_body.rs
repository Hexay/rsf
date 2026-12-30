//! What a catapult's arm and shot do to its Rigidbody in the PhysX scene.

use std::sync::OnceLock;

use bevy_ecs::prelude::*;
use rsf_physics::library::Trs;
use rsf_physics::rigid::closest::Pose;
use rsf_physics::rigid::shape_pose::owner;
use rsf_physics::{Quat, Vec3, quat, v3};

use crate::item_physics::physx::{cars, push};
use crate::math::unity as u;
use crate::vehicle::car_body_live as live;
use crate::vehicle::conditionals::body_data::BodyCollider;
use crate::vehicle::engine::Engine;
use crate::vehicle::push_action::{Call, Mode};

const ARM: &str = "Shared/Model/siege_weapon_catapult_rig/motion/pelvis/arm";

/// `ARM`'s local rotation per value of the Animator's "Reload" (data/catapult_arm.tsv).
fn arm_rotation(reload: f32) -> Option<Quat> {
    static ARMS: OnceLock<Vec<[f32; 3]>> = OnceLock::new();
    let arms = ARMS.get_or_init(|| {
        let word = |s: &str| u32::from_str_radix(s, 16).ok().map(f32::from_bits);
        let row = |l: &str| <[f32; 3]>::try_from(l.split(' ').filter_map(word).collect::<Vec<_>>()).ok();
        include_str!("../../../data/catapult_arm.tsv").lines().filter(|l| !l.starts_with('#')).filter_map(row).collect()
    });
    arms.iter().find(|a| a[0] == reload).map(|a| quat(a[1], 0.0, 0.0, a[2]))
}

/// `animator.SetFloat("Reload", …)`: the Animator turns the arm, the colliders under it follow and the automatic tensor
/// is derived anew; the collider moves wake the Rigidbody (docs/server/VEHICLES-SIEGE.md § Siege engines).
/// TODO(exact): vanilla's pose comes with the next frame's Animator update; a shot's clip, about 1.4 s, isn't played; a
/// value outside data/catapult_arm.tsv keeps the pose before it.
pub fn arm_moved(world: &mut World, e: Entity) {
    let (Some((_, prefab, _)), Some(mut body)) = (live::data(world, e), live::car_body(world, e)) else { return };
    let Some(arm) = arm_rotation(super::reload_progress(world, e)) else { return };
    let root = crate::vehicle::car_sync::chain(world, e);
    let at = ARM.split('/').count() - 1;
    let mut moved = Vec::new();
    for i in 0..body.shapes.len() {
        let Some(o) = body.owners.get(i).and_then(|w| owner(w)) else { continue };
        let mine = |c: &&BodyCollider| live::under(&c.path, ARM) && c.shape.kind() == o.kind && c.shape.center() == o.center && c.levels == o.levels;
        let Some(c) = prefab.colliders.iter().find(mine) else { continue };
        let mut chain: Vec<Trs> = root.iter().chain(&c.levels).copied().collect();
        chain[root.len() + at].rotation = arm;
        let (p, q) = live::shape_pose(c, &chain, &root);
        let held = |k: usize| f32::from_bits(body.shapes[i][k]);
        if v3(held(6), held(7), held(8)) == p && rsf_unity::unity::eq(quat(held(2), held(3), held(4), held(5)), q) {
            continue;
        }
        body.set_shape_local_pose(i, p, q);
        if let Err(why) = body.update_mass_distribution_com(body.unity_com) {
            return tracing::debug!("catapult arm: {why}");
        }
        moved.push((i, Pose { q, p }));
    }
    if moved.is_empty() {
        return;
    }
    if let Some(mut en) = world.get_mut::<Engine>(e) {
        en.0.car.body = body.clone();
    }
    cars::move_shapes(world, e, &moved);
    cars::store_mass(world, e, &body, true);
    cars::with_car(world, e, |px, c| {
        if !c.kinematic {
            px.wake(c.id);
        }
    });
}

/// port: Catapult.FireRecoil
#[crate::probe::hit]
pub(super) fn fire_recoil(world: &mut World, e: Entity) {
    let Some(body) = push::body(world, e) else { return };
    let handbrake = cars::with_car(world, e, |_, c| c.controls.iter().all(|&(_, brake, _)| brake == 10000.0)).unwrap_or(false);
    let Some(com) = world.get::<Engine>(e).map(|en| en.0.car.body.cmass.p) else { return };
    let (at, q) = crate::entity::bounds::world_frame(world, e);
    push::wake(world, e, &body);
    let forward = u::rotate(q, u::FORWARD);
    let normalized = u::normalized_v(u::project_on_plane(forward, u::rotate(q, Vec3::UP)));
    push::apply(world, &body, &[
        Call::Force(normalized * body.mass * if handbrake { 5.0 } else { 1.0 }, Mode::Impulse),
        Call::ForceAt(Vec3::UP * body.mass * 1.5, at + u::rotate(q, com) + forward * 1.0),
    ]);
}
