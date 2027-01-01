//! World poses of a gun's named nodes: its prefab chain (`Def::nodes`) under the entity's own
//! transform, with the node poses the gun has changed (`Pose`), composed as UnityPlayer does
//! (`math::unity::transform`).

use bevy_ecs::prelude::*;
use rsf_physics::{Quat, Vec3, v3};

use super::Gun;
use super::defs::Def;
use crate::entity::Transform;
use crate::math::unity::transform::{self, Local};
use crate::math::unity::{self as u, FORWARD};
use crate::probe::{self, Site, V};
use crate::weapons::world_object::Parented;

pub const UP: Vec3 = v3(0.0, 1.0, 0.0);

/// The node poses a gun changes: the entity's `transform.localRotation`, the yaw and pitch
/// nodes' local rotations, and the mount anchor's local position (`MoveMountAnchor`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pose {
    pub root: Quat,
    pub yaw: Quat,
    pub pitch: Quat,
    pub anchor: Vec3,
}

impl Pose {
    pub fn initial(def: &Def, root: Quat) -> Self {
        let n = &def.nodes.nodes;
        Self {
            root,
            yaw: n[def.yaw].local.rotation,
            pitch: n[def.pitch].local.rotation,
            anchor: n[def.mount_anchor].local.position,
        }
    }

    /// `node.localRotation` of a node the gun rotates (the root, yaw or pitch node; a gun's yaw
    /// node may be its root).
    pub fn local_rotation(&self, def: &Def, node: usize) -> Quat {
        match node {
            0 => self.root,
            n if n == def.yaw => self.yaw,
            _ => self.pitch,
        }
    }

    /// `node.localRotation = q` for a node the gun rotates (the root, yaw or pitch node).
    pub fn set_local_rotation(&mut self, def: &Def, node: usize, q: Quat) {
        if node == 0 {
            self.root = q;
        } else if node == def.yaw {
            self.yaw = q;
        } else if node == def.pitch {
            self.pitch = q;
        }
    }
}

/// The entity's local position and parent: a spawned child's (`Parented` off no bone), a restored
/// child's local `Transform`, else its world position (`entity::bounds::world_frame`'s levels).
fn level(world: &World, e: Entity) -> (Vec3, Quat, Option<Entity>) {
    if let Some(p) = world.get::<Parented>(e).filter(|p| p.bone == 0) {
        return (p.local_pos, p.local_rot, Some(p.parent));
    }
    let tf = world.get::<Transform>(e).copied().unwrap_or_default();
    let parent = crate::entity::bounds::parent_entity(world, e).filter(|&p| world.get::<Transform>(p).is_some());
    (tf.position.into(), crate::entity::bounds::transform_rotation(world, e), parent)
}

/// `e`'s Transform chain, root first, its rotations as Unity's transforms hold them
/// (`entity::bounds::transform_rotation`).
pub fn entity_chain(world: &World, e: Entity) -> Vec<Local> {
    let mut chain = vec![];
    let mut at = Some(e);
    while let Some(x) = at.filter(|_| chain.len() < 8) {
        let (pos, rot, parent) = level(world, x);
        let held = world.get::<Parented>(x).is_none().then(|| crate::entity::bounds::held_rotation(world, x)).flatten();
        chain.push(held.map_or_else(|| transform::local(pos, rot), |q| Local { position: pos, rotation: q, scale: Vec3::ONE }));
        at = parent;
    }
    chain.reverse();
    chain
}

/// The gun's parent entity, if any (`transform.parent`).
pub fn parent(world: &World, e: Entity) -> Option<Entity> {
    level(world, e).2
}

/// The topmost parent, or the gun itself (`GetRootParentEntity`).
pub fn root_parent(world: &World, e: Entity) -> Entity {
    let mut at = e;
    for _ in 0..8 {
        match level(world, at).2 {
            Some(p) => at = p,
            None => break,
        }
    }
    at
}

/// The chain root → `node` of the gun's prefab under its parent's chain, with the gun's poses.
pub fn chain(world: &World, e: Entity, gun: &Gun, node: usize) -> Vec<Local> {
    let (pos, _, parent) = level(world, e);
    let mut out = parent.map_or_else(Vec::new, |p| entity_chain(world, p));
    let nodes = &gun.def.nodes.nodes;
    let mut path = vec![];
    let mut at = Some(node);
    while let Some(i) = at {
        path.push(i);
        at = nodes[i].parent;
    }
    out.extend(path.into_iter().rev().map(|i| node_local(gun, i, pos)));
    out
}

fn node_local(gun: &Gun, i: usize, root_pos: Vec3) -> Local {
    let def = &gun.def;
    let mut l = def.nodes.nodes[i].local;
    if i == 0 {
        l = Local { position: root_pos, rotation: gun.pose.root, scale: Vec3::ONE };
    } else if i == def.yaw {
        l.rotation = gun.pose.yaw;
    } else if i == def.pitch {
        l.rotation = gun.pose.pitch;
    }
    if i == def.mount_anchor {
        l.position = gun.pose.anchor;
    }
    l
}

/// The gun entity's own chain (`base.transform`).
pub fn self_chain(world: &World, e: Entity, gun: &Gun) -> Vec<Local> {
    chain(world, e, gun, 0)
}

/// `node.position`
pub fn position(world: &World, e: Entity, gun: &Gun, node: usize) -> Vec3 {
    transform::world_position(&chain(world, e, gun, node))
}

/// `node.rotation`
pub fn rotation(world: &World, e: Entity, gun: &Gun, node: usize) -> Quat {
    transform::world_rotation(&chain(world, e, gun, node))
}

/// A probe record of a call on the gun `e` (no player parameter).
pub fn probe_site(world: &World, e: Entity, v: Vec<(&'static str, V)>) -> Site {
    Site { ent: probe::ent(world, e), user: None, v }
}

/// A probe record of the gun's node poses (the entity, its yaw and pitch nodes).
pub fn nodes_probe(world: &World, e: Entity, gun: &Gun) -> Site {
    let me = self_chain(world, e, gun);
    let pitch = chain(world, e, gun, gun.def.pitch);
    probe_site(world, e, vec![
        ("this.transform.position", transform::world_position(&me).into()),
        ("this.transform.rotation", transform::world_rotation(&me).into()),
        ("this.transform.localRotation", gun.pose.root.into()),
        ("this.yawTransform.localRotation", gun.pose.local_rotation(&gun.def, gun.def.yaw).into()),
        ("this.pitchTransform.localRotation", gun.pose.local_rotation(&gun.def, gun.def.pitch).into()),
        ("this.pitchTransform.rotation", transform::world_rotation(&pitch).into()),
        ("this.pitchTransform.forward", forward_of(&pitch).into()),
    ])
}

/// `Transform.forward` of a chain (managed: `rotation * Vector3.forward`).
pub fn forward_of(chain: &[Local]) -> Vec3 {
    u::rotate(transform::world_rotation(chain), FORWARD)
}

/// `Transform.up` of a chain.
pub fn up_of(chain: &[Local]) -> Vec3 {
    u::rotate(transform::world_rotation(chain), UP)
}

/// `Transform.TransformPoint(p)` on a chain's last node.
pub fn transform_point(chain: &[Local], p: Vec3) -> Vec3 {
    let mut c = chain.to_vec();
    c.push(Local { position: p, rotation: Quat::IDENTITY, scale: Vec3::ONE });
    transform::world_position(&c)
}

/// The mount anchor's world position, where `MountedPlayerSync` holds the rider.
pub fn anchor_position(world: &World, seat: Entity) -> Option<Vec3> {
    let gun = world.get::<Gun>(seat)?;
    Some(position(world, seat, gun, gun.def.mount_anchor))
}

/// The mount anchor's world rotation: it turns with the gun's yaw.
pub fn mount_anchor_rotation(world: &World, seat: Entity) -> Option<Quat> {
    let gun = world.get::<Gun>(seat)?;
    Some(rotation(world, seat, gun, gun.def.mount_anchor))
}

/// Writes a changed `transform.localRotation` back to the entity: its networked angles (a
/// spawned child's world pose too), its colliders, and `hasChanged`.
pub fn apply_root(world: &mut World, e: Entity, root: Quat) {
    let spawned_under = world.get::<Parented>(e).filter(|p| p.bone == 0).map(|p| p.parent);
    let euler = match spawned_under {
        Some(parent) => {
            let mut c = entity_chain(world, parent);
            c.push(transform::local(Vec3::ZERO, root));
            if let Some(mut p) = world.get_mut::<Parented>(e) {
                p.local_rot = root;
            }
            u::euler_angles(transform::world_rotation(&c))
        }
        None => u::euler_angles(root),
    };
    if let Some(mut tf) = world.get_mut::<Transform>(e) {
        tf.rotation = euler.into();
    }
    world.entity_mut(e).insert(crate::entity::PositionDirty);
    crate::entity::colliders::move_colliders(world, e);
}
