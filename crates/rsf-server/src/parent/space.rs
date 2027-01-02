//! A parent's space as its children see it: points through its Transform, and the tick path through its matrices.
//! Gotcha: far from the origin the two differ in the last bits, and a client is told both; don't swap one for the other.

use bevy_ecs::prelude::*;
use rsf_nav::build::tile::{Mat4, mul_mat, mul_point};
use rsf_physics::Vec3;
use rsf_physics::library::Trs;

use crate::math::unity::transform::{self, Local};
use crate::npc::navbuild::{matrix, space};
use crate::vehicle::ballista::pose::entity_chain;

/// `parent.transform.TransformPoint(local)`: a child's `position` from its `localPosition`.
pub fn to_world(world: &World, parent: Entity, local: Vec3) -> Vec3 {
    transform::transform_point(&entity_chain(world, parent), local)
}

/// `parent.transform.InverseTransformPoint(pos)`: the `localPosition` a child placed at `pos` stores.
pub fn to_local(world: &World, parent: Entity, pos: Vec3) -> Vec3 {
    transform::inverse_transform_point(&entity_chain(world, parent), pos)
}

/// The tick path's points (`TickInterpolatorCache.TransformEntries`) out of `old`'s space and into `new`'s.
pub(super) fn rebase(world: &World, points: &mut [Vec3], old: Option<Entity>, new: Option<Entity>) {
    let out = old.map(|e| local_to_world_matrix(&entity_chain(world, e)));
    let into = new.map(|e| world_to_local_matrix(&entity_chain(world, e)));
    for m in out.iter().chain(&into) {
        for p in points.iter_mut() {
            let at = mul_point(m, [p.x, p.y, p.z]);
            *p = rsf_physics::v3(at.x, at.y, at.z);
        }
    }
}

fn local_to_world_matrix(chain: &[Local]) -> Mat4 {
    let trs: Vec<Trs> = chain.iter().map(|l| Trs { position: l.position, rotation: l.rotation, scale: l.scale }).collect();
    matrix::stored_chain(&trs[0], &trs[1..])
}

/// TODO(exact): below a root the levels' product is inferred, no capture has one.
fn world_to_local_matrix(chain: &[Local]) -> Mat4 {
    let level = |l: &Local| space::world_to_local(l.position, [l.rotation.x, l.rotation.y, l.rotation.z, l.rotation.w]);
    chain[1..].iter().fold(level(&chain[0]), |m, l| mul_mat(&level(l), &m))
}
