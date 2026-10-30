//! `BaseEntity.ShouldUseCastNoClipChecks` and its overrides: the entity colliders AntiHack's
//! noclip test hands to the ray/sphere recheck instead of blocking on the capsule overlap, so a
//! player standing inside one (just placed, animating, or always-cast) can walk out of it.

use std::collections::{HashMap, HashSet};

use bevy_ecs::prelude::*;
use rsf_physics::shape::Owner;

use super::Networkable;
use crate::base::flags::{self, BUSY};
use crate::sim::SimTime;
use crate::truth::Prefabs;

/// `DecayEntity.timePlaced`, stamped where vanilla stamps it (Planner.DoPlace,
/// BuildingBlock.ChangeSkin).
#[derive(Component, Debug, Clone, Copy)]
pub struct TimePlaced(pub f32);

/// `AnimatedBuildingBlock.lastAnimationStateChange` (ServerInit, every OnFlagsChanged).
#[derive(Component, Debug, Clone, Copy)]
pub struct AnimationStateChange(pub f32);

/// Which override of `ShouldUseCastNoClipChecks` a prefab runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Rule {
    Always,
    Animated,
    Decay,
}

/// The rule per prefab id, built once from the truth prefabs.
#[derive(Resource, Default)]
struct Rules(HashMap<u32, Rule>);

/// Overrides that always cast: VendingMachine, ModularCarGarage, SleepingBag, JunkPile,
/// SlidingProgressDoor.
const ALWAYS: [&str; 5] = [
    "VendingMachine",
    "ModularCarGarage",
    "SleepingBag",
    "JunkPile",
    "SlidingProgressDoor",
];

fn build_rules(prefabs: &Prefabs) -> Rules {
    let rule = |p: &crate::truth::prefabs::PrefabInfo| {
        let flagged = (p.is("Door") || p.is("BuildingBlock")) && p.fields.base.use_cast_noclip_checks;
        if flagged || ALWAYS.iter().any(|t| p.is(t)) {
            Some(Rule::Always)
        } else if p.is("AnimatedBuildingBlock") {
            Some(Rule::Animated)
        } else {
            p.is("DecayEntity").then_some(Rule::Decay)
        }
    };
    Rules(prefabs.iter().filter_map(|p| Some((p.id, rule(p)?))).collect())
}

fn ensure_rules(world: &mut World) {
    if !world.contains_resource::<Rules>() {
        let rules = world.get_resource::<Prefabs>().map(build_rules).unwrap_or_default();
        world.insert_resource(rules);
    }
}

fn rule_of(world: &mut World, e: Entity) -> Option<Rule> {
    ensure_rules(world);
    let prefab = world.get::<Networkable>(e)?.prefab_id;
    world.resource::<Rules>().0.get(&prefab).copied()
}

/// Vanilla stamps these on a save load too; a replayed window's save was live (never reloaded),
/// so stamping at our load would cast-check every restored block for its first seconds.
fn loading(world: &World) -> bool {
    world.get_resource::<crate::stability::LoadingSave>().is_some()
}

/// `decayEntity.timePlaced = GetNetworkTime()` (Planner.DoPlace, BuildingBlock.ChangeSkin).
pub fn mark_placed(world: &mut World, e: Entity) {
    if !loading(world) && rule_of(world, e).is_some() {
        let now = world.resource::<SimTime>().seconds();
        world.entity_mut(e).insert(TimePlaced(now));
    }
}

fn stamp_animation(world: &mut World, e: Entity) {
    if !loading(world) && rule_of(world, e) == Some(Rule::Animated) {
        let now = world.resource::<SimTime>().seconds();
        world.entity_mut(e).insert(AnimationStateChange(now));
    }
}

/// port: AnimatedBuildingBlock.ServerInit's UpdateAnimationParameters (not while loading a save).
pub fn server_init(world: &mut World, e: Entity) {
    stamp_animation(world, e);
}

/// port: AnimatedBuildingBlock.OnFlagsChanged → UpdateAnimationParameters.
pub fn on_flags_changed(world: &mut World, e: Entity) {
    stamp_animation(world, e);
}

/// port: BaseEntity.ShouldUseCastNoClipChecks and the overrides above, for every entity now: the
/// owners of the colliders the noclip overlap defers to the casts. The base rule (a moving
/// entity, `GetWorldVelocity().magnitude > 0`) holds for the replay's pinned bodies only
/// (`vehicle::track::moving`).
pub fn casting_owners(world: &mut World) -> HashSet<Owner> {
    ensure_rules(world);
    let moving: Vec<Owner> = crate::vehicle::track::moving(world).into_iter().map(super::colliders::owner).collect();
    let now = world.resource::<SimTime>().seconds();
    let mut q = world.query::<(Entity, &Networkable, Option<&TimePlaced>, Option<&AnimationStateChange>)>();
    let world = &*world;
    let rules = world.resource::<Rules>();
    q.iter(world)
        .filter(|(e, n, placed, anim)| match rules.0.get(&n.prefab_id) {
            Some(Rule::Always) => true,
            // `isAnimating`: a door's leaf is moving while `Busy`.
            Some(Rule::Animated) => {
                anim.is_some_and(|a| now - a.0 <= 10.0) || flags::has(world, *e, BUSY)
            }
            Some(Rule::Decay) => placed.is_some_and(|p| now - p.0 <= 5.0),
            None => false,
        })
        .map(|(_, n, _, _)| super::colliders::owner(n.id))
        .chain(moving)
        .collect()
}
