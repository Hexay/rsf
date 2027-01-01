//! The joints of towing horses (`TowingAttachment._towingJoint`; its data words: rsf-physx tow.rs).

use bevy_ecs::prelude::*;
use rsf_physx::joints::Joint;
use rsf_physx::tow::{self, Limits};

use super::Scene;
use crate::vehicle::ballista::pose::entity_chain;

/// `TowConfig.Combine`: the horse's X limits (prefabattributes.json) are inside every siege weapon's, Y and Z are equal.
const LIMITS: Limits = Limits { x: (-30.0, 30.0), y: 60.0, z: 55.0 };
/// `Joint.breakForce` at the attach.
const UNBREAKABLE: f32 = 1e20;

/// Gotcha: dropped before a body of it leaves the scene ([`Scene::forget_tows`]).
pub struct TowJoint {
    horse: Entity,
    other: Entity,
    frames: [[f32; 7]; 2],
    force: f32,
    swapped: bool,
    joint: Option<Joint>,
    id: u32,
}

impl Scene {
    /// `e`'s actor is about to leave: a joint on it goes, to be made again once both actors stand ([`sync`]).
    pub(super) fn forget_tows(&mut self, e: Entity) {
        for t in self.tows.iter_mut().filter(|t| t.horse == e || t.other == e) {
            t.joint = None;
        }
    }

    fn body_of(&self, e: Entity) -> Option<u32> {
        self.cars.iter().find(|c| c.e == e).map(|c| c.id)
    }

    fn make(&mut self, i: usize) {
        let t = &self.tows[i];
        let (Some(a), Some(b)) = (self.body_of(t.horse), self.body_of(t.other)) else { return };
        let t = &mut self.tows[i];
        t.joint = tow::join(&mut self.world, (a, b), t.frames, LIMITS, t.force, t.swapped);
        if let Some(j) = &mut t.joint {
            j.set_constraint_id(t.id);
        }
    }
}

/// Whether the scene simulates `e`.
pub fn holds(world: &World, e: Entity) -> bool {
    world.get_non_send::<Scene>().is_some_and(|s| s.body_of(e).is_some())
}

/// The joint between `horse`'s local `anchor` and `other`'s, made where they stand; false without both actors.
pub fn attach(world: &mut World, horse: Entity, other: Entity, anchor: rsf_physics::Vec3, connected: rsf_physics::Vec3) -> bool {
    detach(world, horse);
    let frames = tow::frames(&entity_chain(world, horse), anchor, &entity_chain(world, other), connected);
    let Some(mut s) = world.get_non_send_mut::<Scene>() else { return false };
    let id = s.wheel_ids.draw_joint();
    s.tows.push(TowJoint { horse, other, frames, force: UNBREAKABLE, swapped: false, joint: None, id });
    let last = s.tows.len() - 1;
    s.make(last);
    s.tows[last].joint.is_some()
}

pub fn detach(world: &mut World, horse: Entity) {
    let Some(mut s) = world.get_non_send_mut::<Scene>() else { return };
    let Scene { tows, wheel_ids, .. } = &mut *s;
    tows.retain(|t| {
        if t.horse == horse {
            wheel_ids.free_joint(t.id);
        }
        t.horse != horse
    });
}

/// After the actors joined or were rebuilt.
pub(super) fn sync(world: &mut World) {
    let Some(mut s) = world.get_non_send_mut::<Scene>().filter(|s| !s.tows.is_empty()) else { return };
    for i in 0..s.tows.len() {
        if s.tows[i].joint.is_none() {
            s.make(i);
        }
    }
}

/// port: TowingAttachment.MoveToNormalBreakForce — false without a joint.
#[crate::probe::hit]
pub fn move_to_normal_break_force(world: &mut World, horse: Entity, ideal: f32, dt: f32) -> bool {
    let Some(mut s) = world.get_non_send_mut::<Scene>() else { return false };
    let Some(i) = s.tows.iter().position(|t| t.horse == horse && t.joint.is_some()) else { return false };
    let t = &mut s.tows[i];
    if rsf_unity::mathf::approximately(t.force, ideal) {
        if !t.swapped {
            (t.swapped, t.joint) = (true, None);
            s.make(i);
        }
    } else {
        t.force = rsf_unity::mathf::lerp(t.force, ideal, dt * 10.0);
        let force = t.force;
        if let Some(j) = &mut t.joint {
            j.set_break_force(force);
        }
    }
    true
}

/// Each joint the step broke: `OnJointBreak`.
pub(super) fn on_breaks(world: &mut World) {
    let broken: Vec<Entity> = world
        .get_non_send::<Scene>()
        .map(|s| s.tows.iter().filter(|t| t.joint.as_ref().is_some_and(Joint::broken)).map(|t| t.horse).collect())
        .unwrap_or_default();
    for horse in broken {
        if world.get_entity(horse).is_ok() {
            crate::vehicle::horse_tow::tow_detach(world, horse);
        }
        detach(world, horse);
    }
}
