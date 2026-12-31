//! A plugin's `BaseEntity.SetParent` on a non-player entity (players: `parent::set_parent`). The child
//! carries `Parented` (snapshot = parent + local pose, `Transform` = world pose) and dies with its
//! parent (`SpawnedBy`, BaseEntity.OnParentRemoved's `Kill`).

use bevy_ecs::prelude::*;
use rsf_physics::math::lossy::{lossy_scale, reparent_scale};
use rsf_physics::{Quat, Vec3 as PVec3};

use super::SpawnedBy;
use crate::base::slots::Child;
use crate::entity::bounds::{EntityScale, StoredRotation, local_scale, transform_rotation};
use crate::entity::groups::switch_group;
use crate::entity::network::{send_network_group_change, send_network_update_immediate};
use crate::entity::saved::{LimitNetworking, Restored};
use crate::entity::{Networkable, NetworkDirty, Transform};
use crate::math::unity::{euler_angles, mul};
use crate::math::unity::transform::{Local, inverse_transform_point, local, local_for_world, store, world_position, world_rotation};
use crate::truth::bones::Pose;
use crate::weapons::world_object::Parented;

/// The bone a `Parented` child of `set_parent` sits on, in its parent's root space (its world
/// pose follows the parent through it: `entity::bounds::world_frame`).
#[derive(Component, Debug, Clone, Copy)]
pub struct BonePose(pub Pose);

/// `parentEntity.Set(null)` on the loaded record: `parent_of` falls back to it once `Child` / `Parented` is gone.
pub fn clear_saved_parent(world: &mut World, e: Entity) {
    if let Some(mut r) = world.get_mut::<Restored>(e) {
        r.0.parent = None;
    }
}

/// port: BaseEntity.SetParent(BaseEntity,UInt32,Boolean,Boolean) — the bone's pose from truth
/// bones.json. TODO: `OnParentChanging` here is Hopper's only (base rigidbody velocity and the other
/// overrides: their own call sites or unported).
#[crate::probe::hit]
pub fn set_parent(world: &mut World, e: Entity, parent: Option<Entity>, bone: u32, world_stays: bool, send_immediate: bool) {
    if parent.is_some_and(|p| p == e || has_ancestor(world, p, e)) {
        return;
    }
    let parent_id = parent.and_then(|p| world.get::<crate::entity::Networkable>(p)).map_or(0, |n| n.id.0);
    crate::entity::rust_log::log_entry(world, e, crate::entity::rust_log::EntryType::Hierarchy, 2, &|| format!("SetParent {parent_id} {bone}"));
    let Some((pos, rot)) = pose(world, e) else { return };
    let was = super::parent_of(world, e);
    super::links::relink(world, e, was, None);
    let old = world.get::<Parented>(e).copied();
    let old_parent = old.map(|o| o.parent).filter(|&o| Some(o) != parent);
    if world.get::<LimitNetworking>(e).is_some()
        && let Some(conn) = old_parent.and_then(|o| crate::deployable::ctx::conn(world, o))
    {
        crate::occlusion::send::destroy_on_client(world, e, conn);
    }
    crate::io::industrial::hopper::on_parent_changing(world, e, parent);
    crate::item_physics::parented::on_parent_changing(world, e, was, parent);
    crate::base::oven_life::on_parent_changing(world, e, old.map(|o| o.parent), parent);
    crate::base::bag::on_parent_changing(world, e);
    crate::npc::brain::on_parent_changing(world, e, old.map(|o| o.parent), parent);
    // Without worldPositionStays the local pose is kept: the old local one, or the world pose of a root.
    let (lp, lr) = match old {
        Some(o) if !world_stays => (o.local_pos, o.local_rot),
        _ => (pos, rot),
    };
    // Unity's SetParent to the transform it already has does nothing
    let rescaled = world_stays && old.map(|o| (o.parent, o.bone)) != parent.map(|p| (p, bone));
    let old_levels = if rescaled { scale_levels(world, e) } else { Vec::new() };
    world.entity_mut(e).remove::<(Parented, SpawnedBy, Child, BonePose)>();
    crate::determinism::spawnlog::parented(world, e, parent);
    let group = match parent.and_then(|p| Some((p, pose(world, p)?))) {
        None => {
            clear_saved_parent(world, e);
            if !world_stays {
                set_pose(world, e, lp, lr);
            } else if old.is_some() {
                store_scale(world, e, lossy_scale(old_levels, rot));
            }
            crate::entity::regroup::grid_group(world, e)
        }
        Some((p, (ppos, prot))) => {
            let (bone, at) = bone_pose(world, p, bone);
            let frame = [local(ppos, prot), local(at.pos, at.rot)];
            let (local_pos, local_rot) = if world_stays { local_pose(&frame, pos, rot) } else { (lp, lr) };
            let chain = [frame[0], frame[1], local(local_pos, local_rot)];
            if rescaled {
                let mut above = scale_levels(world, p);
                above.extend((bone != 0).then_some((at.rot, PVec3::ONE)));
                store_scale(world, e, reparent_scale(old_levels, rot, above, local_rot));
            }
            set_pose(world, e, world_position(&chain), world_rotation(&chain));
            world.entity_mut(e).insert((Parented { parent: p, bone, local_pos, local_rot }, SpawnedBy(p)));
            if bone != 0 {
                world.entity_mut(e).insert(BonePose(at));
            }
            match world.get::<Networkable>(p).and_then(|n| n.group) {
                _ if world.get::<crate::entity::groups::GlobalBroadcast>(e).is_some() => crate::entity::regroup::global_group(world, e),
                Some(g) if crate::entity::regroup::inherits_network_group(world, e) => g,
                _ => crate::entity::regroup::grid_group(world, e),
            }
        }
    };
    if switch_group(world, e, group) {
        send_network_group_change(world, e);
    }
    send_update(world, e, send_immediate);
    send_children_network_update(world, e, group, send_immediate);
    if let Some(car) = parent.and_then(|p| crate::vehicle::car_body_live::car_above(world, p)) {
        crate::vehicle::car_body_live::attach(world, car, e);
    }
}

/// (localRotation, localScale) of each transform from the root down to `e`.
pub fn scale_levels(world: &World, e: Entity) -> Vec<(Quat, PVec3)> {
    let (mut out, mut at) = (Vec::new(), e);
    while let Some(par) = world.get::<Parented>(at).filter(|_| out.len() < 64) {
        out.push((par.local_rot, local_scale(world, at)));
        out.extend(world.get::<BonePose>(at).map(|b| (b.0.rot, PVec3::ONE)));
        at = par.parent;
    }
    out.push((transform_rotation(world, at), local_scale(world, at)));
    out.reverse();
    out
}

fn store_scale(world: &mut World, e: Entity, scale: PVec3) {
    if scale != local_scale(world, e) {
        world.entity_mut(e).insert(EntityScale(scale));
    }
}

fn send_update(world: &mut World, e: Entity, immediate: bool) {
    if immediate {
        send_network_update_immediate(world, e);
    } else {
        world.entity_mut(e).insert(NetworkDirty);
    }
}

/// port: BaseEntity.SendChildrenNetworkUpdate — each child's UpdateNetworkGroup (a parented one
/// follows `e`'s `group`), then its update.
/// port: BaseEntity.SendChildrenNetworkUpdateImmediate
#[crate::probe::hit]
fn send_children_network_update(world: &mut World, e: Entity, group: u32, immediate: bool) {
    for child in super::children_of(world, e) {
        // limited (Limbo) entities keep their group, as regroup::update_world_entity_group
        if world.get::<LimitNetworking>(child).is_none() && switch_group(world, child, group) {
            send_network_group_change(world, child);
        }
        send_update(world, child, immediate);
    }
}

/// The bone `SetParent` attaches to and its pose in the parent's root space (truth bones.json;
/// a door's animated bone: `door_colliders::bone_pose`): 0 or a model-less parent is the root itself.
pub fn bone_pose(world: &mut World, parent: Entity, bone: u32) -> (u32, Pose) {
    let root = Pose { pos: PVec3::ZERO, rot: rsf_physics::Quat::IDENTITY };
    let Some(prefab) = world.get::<Networkable>(parent).map(|n| n.prefab_id).filter(|_| bone != 0) else { return (bone, root) };
    let animated = world.get_resource::<crate::physics::Physics>().and_then(|p| crate::base::door_colliders::bone_pose(world, parent, &p.library, bone));
    let animated = animated.or_else(|| crate::base::lift::bone_pose(world, parent, bone));
    let (found, rest) = crate::truth::bones::get(world).0.get(&prefab).map_or((bone, root), |m| m.find(bone));
    match animated {
        Some((pos, rot)) if found == bone => (found, Pose { pos, rot }),
        _ => (found, rest),
    }
}

/// The animator moved `parent`'s bones (a door's flag change): its bone children's `BonePose`
/// follows ([`bone_pose`]); their local poses stay, as in Unity.
pub fn refresh_bone_poses(world: &mut World, parent: Entity) {
    let on: Vec<(Entity, u32)> = crate::entity::net_cached::with_query::<(Entity, &Parented), With<BonePose>, _>(world, |q, w| {
        q.iter(w).filter(|(_, p)| p.parent == parent && p.bone != 0).map(|(e, p)| (e, p.bone)).collect()
    });
    for (e, bone) in on {
        let at = bone_pose(world, parent, bone).1;
        if let Some(mut b) = world.get_mut::<BonePose>(e) {
            b.0 = at;
        }
    }
}

/// BaseEntity.HasChild from the other side: `a` is above `e`.
fn has_ancestor(world: &World, e: Entity, a: Entity) -> bool {
    let mut at = super::parent_of(world, e);
    for _ in 0..64 {
        match at {
            Some(p) if p == a => return true,
            Some(p) => at = super::parent_of(world, p),
            None => return false,
        }
    }
    false
}

/// `worldPositionStays`: the local pose under `frame` that keeps the world pose.
fn local_pose(frame: &[Local; 2], pos: PVec3, rot: Quat) -> (PVec3, Quat) {
    let lp = inverse_transform_point(frame, pos);
    (lp, local_for_world(&[frame[0], frame[1], local(lp, rot)], rot))
}

/// A `Parented` child's `transform.position` / `rotation` assigned in world space: Unity keeps the
/// local pose, so the world pose read back goes through the parent's frame. Returns that pose;
/// `None` when `e` is not `Parented`.
pub fn set_world_pose(world: &mut World, e: Entity, pos: PVec3, rot: Quat) -> Option<(PVec3, Quat)> {
    let (par, frame) = parent_frame(world, e)?;
    let (local_pos, local_rot) = local_pose(&frame, pos, rot);
    let chain = [frame[0], frame[1], local(local_pos, local_rot)];
    let out = (world_position(&chain), world_rotation(&chain));
    set_pose(world, e, out.0, out.1);
    world.entity_mut(e).insert(Parented { local_pos, local_rot, ..par });
    Some(out)
}

/// A `Parented` child's `transform.position` assigned in world space: the local rotation stays.
/// Returns the world position read back; `None` when `e` is not `Parented`.
pub fn set_world_position(world: &mut World, e: Entity, pos: PVec3) -> Option<PVec3> {
    let (par, frame) = parent_frame(world, e)?;
    let local_pos = inverse_transform_point(&frame, pos);
    let chain = [frame[0], frame[1], local(local_pos, par.local_rot)];
    let out = world_position(&chain);
    set_pose(world, e, out, world_rotation(&chain));
    world.entity_mut(e).insert(Parented { local_pos, ..par });
    Some(out)
}

/// A `Parented` child's `transform.position` / `rotation` read now, through its parent's current
/// pose (`Transform` holds the world pose as of the last write).
pub fn world_pose(world: &World, e: Entity) -> Option<(PVec3, Quat)> {
    let (par, frame) = parent_frame(world, e)?;
    let chain = [frame[0], frame[1], local(par.local_pos, par.local_rot)];
    Some((world_position(&chain), world_rotation(&chain)))
}

/// A `Parented` child's `transform.localPosition` / `localRotation`.
pub fn local_pose_of(world: &World, e: Entity) -> Option<(PVec3, Quat)> {
    world.get::<Parented>(e).map(|p| (p.local_pos, p.local_rot))
}

/// BaseEntity.Load's parenting of a restored child: its loaded `Transform` is its pose local to
/// `parent`'s `bone` (`at` from [`bone_pose`]); `Transform` then takes the world pose.
pub fn attach_restored(world: &mut World, e: Entity, parent: Entity, bone: u32, at: Pose) {
    let Some(t) = world.get::<Transform>(e).copied() else { return };
    let r = t.rotation;
    let local_rot = crate::math::unity::transform::store(crate::math::unity::builtins::euler3(r.x, r.y, r.z));
    world.entity_mut(e).insert(Parented { parent, bone, local_pos: t.position.into(), local_rot });
    if bone != 0 {
        world.entity_mut(e).insert(BonePose(at));
    }
    if let Some((pos, q)) = world_pose(world, e) {
        world.entity_mut(e).insert(Transform { position: pos.into(), rotation: crate::weapons::world_object::euler_of(q).into() });
    }
}

fn parent_frame(world: &World, e: Entity) -> Option<(Parented, [Local; 2])> {
    let par = *world.get::<Parented>(e)?;
    let (ppos, prot) = pose(world, par.parent)?;
    let at = world.get::<BonePose>(e).map_or(Pose { pos: PVec3::ZERO, rot: Quat::IDENTITY }, |b| b.0);
    Some((par, [local(ppos, prot), local(at.pos, at.rot)]))
}

/// `transform.position` / `rotation`: the rotation Unity holds (`StoredRotation`), not the Euler
/// round trip of the networked angles.
fn pose(world: &World, e: Entity) -> Option<(PVec3, Quat)> {
    let tf = world.get::<Transform>(e)?;
    Some((tf.position.into(), transform_rotation(world, e)))
}

/// `transform.localRotation *= turn` and the colliders after it. TODO(exact): its own children do not follow.
pub(crate) fn turn_local(world: &mut World, e: Entity, turn: Quat) {
    if let Some((mut par, frame)) = parent_frame(world, e) {
        par.local_rot = store(mul(par.local_rot, turn));
        let chain = [frame[0], frame[1], local(par.local_pos, par.local_rot)];
        if let Some(mut p) = world.get_mut::<Parented>(e) {
            *p = par;
        }
        set_pose(world, e, world_position(&chain), world_rotation(&chain));
    } else if let Some((pos, rot)) = pose(world, e) {
        set_pose(world, e, pos, store(mul(rot, turn)));
    }
    crate::entity::colliders::move_colliders(world, e);
}

pub(crate) fn set_pose(world: &mut World, e: Entity, pos: PVec3, rot: Quat) {
    let euler: crate::math::Vec3 = euler_angles(rot).into();
    if let Some(mut tf) = world.get_mut::<Transform>(e) {
        tf.position = pos.into();
        tf.rotation = euler;
    }
    if world.get::<StoredRotation>(e).is_some() {
        world.entity_mut(e).insert(StoredRotation { q: rot, euler });
    }
}
