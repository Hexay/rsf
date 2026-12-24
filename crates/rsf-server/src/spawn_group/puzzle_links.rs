//! What a truth puzzle reset is linked to when several objects stand at one point. Vanilla has no such lookup:
//! `ElectricGenerator` takes the `PuzzleReset` on its own GameObject (`GetComponent`), so each reset has one generator
//! and each generator one reset.

use bevy_ecs::prelude::*;

use super::puzzle::PuzzleOf;
use crate::math::Vec3;

/// The entity of class `class` (truth `$entity`) at exactly `at` that carries no reset yet: `(entity, net id, place)`.
/// The dump names no net id, so twins pair in net id order. TODO(exact): matters only for twins whose rows differ (none
/// in the dumped worlds); those need the carrier's `net.ID` in tools/truth SpawnGroupDump.
pub fn carrier(world: &mut World, at: Vec3, class: Option<&str>) -> Option<(Entity, u64, String)> {
    let mut found = super::entities_at(world, at);
    found.retain(|&(e, ..)| world.get::<PuzzleOf>(e).is_none() && class.is_none_or(|c| crate::deployable::ctx::is(world, e, c)));
    found.into_iter().min_by_key(|f| f.1)
}

/// The entity at exactly `at` with component `C`, whatever else stands there.
pub fn with<C: Component>(world: &mut World, at: Vec3) -> Option<Entity> {
    super::entities_at(world, at).into_iter().map(|f| f.0).find(|&e| world.get::<C>(e).is_some())
}
