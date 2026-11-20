//! The crane's tower geometry: `ServerTowerGrab` (where a carried container hangs) and the arm
//! (`ArmRoot` pitch, the hydraulic supports) that follows `CraneGrab`.

use bevy_ecs::prelude::*;
use rsf_physics::{Quat, Vec3 as PVec3, v3};

use super::Crane;
use super::data::CraneData;
use crate::math::unity::transform::{Local, local, store, world_position};
use crate::math::unity::{self, normalized_v};
use crate::stability::socket::distance;

/// `ServerTowerGrab`'s chain under the crane at `pos`/`rot`, with its local position `grab`.
pub(super) fn tower_chain(world: &World, pos: PVec3, rot: Quat, grab: PVec3) -> Vec<Local> {
    let d = world.resource::<CraneData>();
    let mut chain = vec![local(pos, rot)];
    chain.extend(d.tower_grab.iter().copied());
    if let Some(last) = chain.last_mut().filter(|_| !d.tower_grab.is_empty()) {
        last.position = grab;
    }
    chain
}

/// `ServerTowerGrab.position`
pub(super) fn tower_position(world: &World, e: Entity, c: &Crane) -> PVec3 {
    let pos = crate::entity::bounds::position(world, e).unwrap_or_default();
    world_position(&tower_chain(world, pos, crate::entity::bounds::transform_rotation(world, e), c.grab_local))
}

/// `CraneGrab.position = ServerTowerGrab.position + grabOffset`
pub(super) fn place_crane_grab(world: &mut World, e: Entity) {
    let Some(c) = world.get::<Crane>(e) else { return };
    let at = tower_position(world, e, c) + world.resource::<CraneData>().grab_offset;
    if let Some(mut c) = world.get_mut::<Crane>(e) {
        c.crane_grab = Some(at);
    }
}

/// The crane root, then `chain` (a scene chain under it), `ArmRoot`'s local rotation swapped in.
fn under_root(world: &World, e: Entity, c: &Crane, chain: &[Local]) -> Vec<Local> {
    let pos = crate::entity::bounds::position(world, e).unwrap_or_default();
    let mut out = vec![local(pos, crate::entity::bounds::transform_rotation(world, e))];
    out.extend(chain.iter().copied());
    let arm = world.resource::<CraneData>().arm[0].len();
    if let Some(euler) = c.arm_euler
        && arm > 0
        && chain.len() > arm
    {
        out[arm].rotation = store(unity::euler(euler));
    }
    out
}

/// port: HarborCraneContainerPickup.UpdateArm
#[crate::probe::hit]
pub fn update_arm(world: &mut World, e: Entity) {
    let Some(mut c) = world.get::<Crane>(e).cloned() else { return };
    let d = world.resource::<CraneData>();
    let max = d.max_move_distance;
    let (root, grab_scene) = (d.arm[0].clone(), d.arm[1].clone());
    if !root.is_empty() && !grab_scene.is_empty() {
        let position = crate::entity::bounds::position(world, e).unwrap_or_default();
        let grab = c.crane_grab.unwrap_or_else(|| world_position(&under_root(world, e, &c, &grab_scene)));
        let num = distance(position, v3(grab.x, position.y, grab.z));
        if num < max + 2.0 {
            let num2 = (f64::from(num / (max + 3.0))).acos() as f32;
            c.arm_euler = Some(v3(0.0 - num2 * 57.29578, 90.0, 0.0));
        }
    }
    let right = unity::rotate(crate::entity::bounds::transform_rotation(world, e), v3(1.0, 0.0, 0.0));
    c.support_rotation = update_arm_supports(world, e, &c, right).or(c.support_rotation);
    world.entity_mut(e).insert(c);
}

fn update_arm_supports_vector(world: &mut World, v: &crate::vector::Vector) -> Result<Option<crate::vector::Json>, String> {
    use crate::vector::FromProbe;
    let mut cx = crate::vector::Cx::new(world, v);
    let e = Entity::from_probe(&mut cx, "this")?;
    let fwd = PVec3::from_probe(&mut cx, "fwd")?;
    let mut c = world.get::<Crane>(e).cloned().ok_or("no Crane")?;
    c.support_rotation = update_arm_supports(world, e, &c, fwd).or(c.support_rotation);
    world.entity_mut(e).insert(c);
    Ok(crate::vector::ret_json(world, None))
}

/// port: HarborCrane.UpdateArmSupports — both supports' world rotation.
#[crate::probe::hit(vector = update_arm_supports_vector)]
fn update_arm_supports(world: &World, e: Entity, c: &Crane, fwd: PVec3) -> Option<Quat> {
    let d = world.resource::<CraneData>();
    let (lower, upper) = (&d.arm[2], &d.arm[3]);
    if lower.is_empty() || upper.is_empty() {
        return None;
    }
    let up = world_position(&under_root(world, e, c, upper)) - world_position(&under_root(world, e, c, lower));
    Some(unity::look_rotation(fwd, normalized_v(up)))
}
