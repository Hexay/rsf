//! The navigator's writes to the NPC's body and their sends. A parented one's `Transform` (the world
//! pose as of its last write) is brought to where the parent stands now before the brain runs;
//! `BasePlayer.OnParentChanging`'s eyes.

use bevy_ecs::prelude::*;
use rsf_ai::math::V3;
use rsf_physics::{Quat, Vec3, v3};

use super::host::pv;
use super::{Live, NpcBrain};
use crate::children::parenting::{set_pose, set_world_pose, set_world_position, world_pose};
use crate::entity::bounds::{StoredRotation, rotation_of, transform_rotation};
use crate::entity::groups::switch_group;
use crate::entity::network::{send_network_group_change, send_network_update_position};
use crate::entity::regroup::grid_group;
use crate::entity::{Networkable, Transform, body_facing, colliders};
use crate::math::unity::transform::{inverse_transform_direction, local, store};
use crate::math::unity::{eq, inverse, lerp, look_rotation, mul, rotate};
use crate::weapons::world_object::Parented;

/// `BasePlayer.TransformState`'s eyes part for a live brain (`body_facing::transform_state`).
pub fn on_parent_changing(world: &mut World, e: Entity, old: Option<Entity>, new: Option<Entity>) {
    let Some(q) = eyes(world, e, |q| *q) else { return };
    let q = body_facing::re_expressed(world, q, old, new);
    eyes(world, e, |at| *at = q);
}

fn eyes<R>(world: &mut World, e: Entity, f: impl FnOnce(&mut Quat) -> R) -> Option<R> {
    let mut brain = world.get_mut::<NpcBrain>(e)?;
    Some(f(&mut brain.body.as_mut()?.get_mut().eyes.rotation))
}

/// The body and its colliders at the parent's current pose.
pub(super) fn follow_parent(world: &mut World, e: Entity) {
    let Some((pos, rot)) = world_pose(world, e) else { return };
    let was = world.get::<Transform>(e).map(|t| Vec3::from(t.position));
    if was != Some(pos) || transform_rotation(world, e) != rot {
        set_pose(world, e, pos, rot);
        colliders::move_colliders(world, e);
    }
}

/// `ServerRotation = eyes.rotation`: the transform keeps the stored quaternion (roll included).
fn set_server_rotation(world: &mut World, e: Entity, q: Quat) {
    let s = StoredRotation::new(q);
    if let Some(mut t) = world.get_mut::<Transform>(e) {
        t.rotation = s.euler;
    }
    world.entity_mut(e).insert(s);
}

impl Live<'_> {
    /// The transform's position only; whether it changed.
    pub(super) fn move_body(&mut self, p: V3) -> bool {
        let pos = crate::math::Vec3::new(p[0], p[1], p[2]);
        let Some(mut tf) = self.w.get_mut::<Transform>(self.e) else { return false };
        let changed = tf.position != pos;
        tf.position = pos;
        // attachToParent's: Unity keeps the local pose (`children::parenting::set_world_pose`)
        let rot = transform_rotation(self.w, self.e);
        set_world_pose(self.w, self.e, v3(p[0], p[1], p[2]), rot);
        changed
    }

    /// `ServerRotation = eyes.rotation` (parented: `bodyRotation`); whether the transform's rotation changed.
    pub(super) fn turn(&mut self, q: Quat) -> bool {
        if self.parent().is_some() {
            return self.turn_local(q);
        }
        let was = self.w.get::<Transform>(self.e).map(|t| t.rotation);
        set_server_rotation(self.w, self.e, q);
        was != self.w.get::<Transform>(self.e).map(|t| t.rotation)
    }

    /// After the body moved or turned (`changed`): colliders, grid group, `SendNetworkUpdate_Position`.
    pub(super) fn sync_if(&mut self, changed: bool) {
        if !changed {
            return;
        }
        let (w, e) = (&mut *self.w, self.e);
        colliders::move_colliders(w, e);
        if w.get::<Parented>(e).is_some() {
            // a rider with its own NetworkPositionTick (`spawn_group::anchored::enter_triggers`) sends there
            if !crate::item_physics::net_position::mark_changed(w, e) {
                send_network_update_position(w, e);
            }
            return;
        }
        let group = grid_group(w, e);
        let was = w.get::<Networkable>(e).and_then(|n| n.group);
        if was != Some(group) && switch_group(w, e, group) && was.is_some() {
            send_network_group_change(w, e);
            crate::npc::follow(w, e);
        }
        send_network_update_position(w, e);
    }

    pub(super) fn parent(&self) -> Option<Entity> {
        self.w.get::<Parented>(self.e).map(|p| p.parent)
    }

    /// `HumanNPC.SetAimDirection` under a parent: the aim's height in the parent's space, the
    /// parent's up. Returns the new `eyes.bodyRotation`.
    pub(super) fn parented_aim(&self, parent: Entity, aim: Vec3, t: f32) -> Quat {
        let q = rotation_of(self.w, parent);
        let level = inverse_transform_direction(&[local(Vec3::ZERO, q)], aim).y;
        let yaw = body_facing::parent_rotation(self.w, self.e);
        let look = look_rotation(v3(aim.x, level, aim.z), rotate(q, Vec3::UP));
        mul(inverse(yaw), lerp(mul(yaw, self.b.eyes.rotation), look, t))
    }

    /// `eyes.BodyForward()`.
    pub(super) fn look_forward(&self) -> V3 {
        let q = mul(body_facing::parent_rotation(self.w, self.e), self.b.eyes.rotation);
        pv(rotate(q, crate::math::unity::FORWARD))
    }

    /// `transform.position = p`; whether the position changed.
    pub(super) fn set_transform_position(&mut self, p: V3) -> bool {
        let was = self.me();
        if set_world_position(self.w, self.e, v3(p[0], p[1], p[2])).is_none() {
            return self.move_body(p);
        }
        was != self.me()
    }

    /// `ServerRotation = q` (`localRotation`) under a parent; whether it was written.
    pub(super) fn turn_local(&mut self, q: Quat) -> bool {
        let Some(par) = self.w.get::<Parented>(self.e).copied() else { return false };
        if eq(par.local_rot, q) {
            return false;
        }
        self.w.entity_mut(self.e).insert(Parented { local_rot: store(q), ..par });
        if let Some((pos, rot)) = world_pose(self.w, self.e) {
            set_pose(self.w, self.e, pos, rot);
        }
        true
    }
}
