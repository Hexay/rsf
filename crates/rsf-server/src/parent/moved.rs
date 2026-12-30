//! `TriggerParent.TickMode` 1's sleep: `RunOnTick` re-checks a content only when the trigger or the content moved
//! (`InitialShouldParentChecks`), so a sleeper that wakes in place is not parented. The state lives on the player's contacts.

use bevy_ecs::prelude::*;
use rsf_physics::Vec3 as PVec3;

use super::checks::obb;
use super::trigger::Contact;
use crate::entity::Transform;
use crate::entity::hierarchy_port::{axis, compare_pos};
use crate::entity::player::Player;
use crate::entity::player_flags::triggered_noclip;
use crate::truth::parent_triggers::ParentTrigger;

/// `TriggerParent.sleeping_trigger_mask_epsilon`.
const TRIGGER_EPSILON: f32 = 0.001;
const NEVER: PVec3 = PVec3 { x: f32::NEG_INFINITY, y: f32::NEG_INFINITY, z: f32::NEG_INFINITY };

/// `BaseEntity.oldPosLS`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OldLocal(PVec3);

impl Default for OldLocal {
    fn default() -> Self {
        Self(NEVER)
    }
}

/// `LastTriggerWorldPos` for an entering player: one value per trigger, so the one its other contents hold.
pub(super) fn last_trigger_pos(world: &mut World, host: Entity, i: usize) -> PVec3 {
    super::contacts::last_pos(world, host, i).unwrap_or(NEVER)
}

/// `BaseEntity.HasMovedInLS` of a player, asked once per frame.
pub(super) fn has_moved_in_ls(world: &mut World, player: Entity) -> i32 {
    let Some(tf) = world.get::<Transform>(player).map(|t| PVec3::from(t.position)) else { return axis::NONE };
    let local = match super::of(world, player) {
        Some(p) => p.local,
        None => crate::children::parenting::local_pose_of(world, player).map_or(tf, |l| l.0),
    };
    let Some(mut c) = super::contacts::get_mut(world, player) else { return axis::NONE };
    let old = std::mem::replace(&mut c.bypass_change_detection().old_local, OldLocal(local));
    compare_pos(old.0, local, 9.999_999_4e-11)
}

/// Whether `RunOnTick` looks at this content now. `moved`: [`has_moved_in_ls`].
/// TODO(exact): the collider's centre stands in for the trigger's `transform.position`, which the dump lacks.
/// TODO(exact): a content with no contacts here (`super::contacts`) keeps the trigger's last position in vanilla.
pub(super) fn awake(world: &mut World, player: Entity, k: &Contact, t: &ParentTrigger, moved: i32) -> bool {
    let at = obb(world, k.host, t, 0.0).center;
    let trigger_moved = t.trigger_mask == axis::NONE || compare_pos(k.last_pos, at, TRIGGER_EPSILON) & t.trigger_mask != 0;
    if trigger_moved
        && let Some(mut p) = super::contacts::get_mut(world, player)
        && let Some(c) = p.bypass_change_detection().inside.iter_mut().find(|c| c.host == k.host && c.trigger == k.trigger)
    {
        c.last_pos = at;
    }
    trigger_moved || t.entity_mask == axis::NONE || moved & t.entity_mask != 0 || world.get::<Player>(player).is_some() && triggered_noclip(world, player, 1.0)
}
