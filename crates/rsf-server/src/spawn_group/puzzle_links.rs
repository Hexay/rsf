//! What a truth puzzle reset is linked to when several objects stand at one point. Vanilla has no such lookup:
//! `ElectricGenerator` takes the `PuzzleReset` on its own GameObject (`GetComponent`), so each reset has one generator
//! and each generator one reset; `GetSpawnGroups` is an overlap that returns every group once.

use bevy_ecs::prelude::*;
use serde_json::Value;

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

/// A spawn group by its place and, for places that several groups share, its truth `$handlerIndex`.
#[derive(Debug, Clone, PartialEq)]
pub struct GroupRef {
    pub place: String,
    pub handler: Option<i64>,
}

/// A truth reset's `$spawnGroups` with their `$spawnGroupHandlers`, in vanilla's overlap order.
pub fn parse(reset: &Value) -> Vec<GroupRef> {
    let list = |k: &str| reset.get(k).and_then(Value::as_array).map_or(&[][..], Vec::as_slice);
    let handlers = list("$spawnGroupHandlers");
    let handler = |i: usize| handlers.get(i).and_then(Value::as_i64).filter(|&h| h >= 0);
    list("$spawnGroups").iter().enumerate().filter_map(|(i, p)| Some(GroupRef { place: p.as_str()?.to_owned(), handler: handler(i) })).collect()
}

/// `named` as indices into `live`, each group taken once: a place named twice is two groups. TODO(exact): a dump
/// without `$spawnGroupHandlers` doesn't say which of them the overlap gave first; they are then taken in `live` order.
pub fn groups(live: &[GroupRef], named: &[GroupRef]) -> Vec<usize> {
    let mut out = Vec::new();
    for n in named {
        let same = |l: &GroupRef| l.place == n.place && (n.handler.is_none() || l.handler == n.handler);
        out.extend((0..live.len()).find(|i| same(&live[*i]) && !out.contains(i)));
    }
    out
}
