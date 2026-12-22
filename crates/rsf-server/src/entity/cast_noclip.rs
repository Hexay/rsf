//! `BaseEntity.ShouldUseCastNoClipChecks` and its overrides: the entity colliders AntiHack's
//! noclip test hands to the ray/sphere recheck instead of blocking on the capsule overlap, so a
//! player standing inside one (just placed, animating, or always-cast) can walk out of it.

use std::sync::Arc;

use bevy_ecs::prelude::*;
use rsf_physics::shape::Owner;
use rustc_hash::{FxHashMap, FxHashSet};

use super::Networkable;
use super::net_cached::{net_cached, with_query};
use crate::base::flags::{self, BUSY};
use crate::events::cargo::CargoShip;
use crate::events::ch47::Ch47;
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
struct Rules(FxHashMap<u32, Rule>);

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
#[crate::probe::hit]
pub fn server_init(world: &mut World, e: Entity) {
    stamp_animation(world, e);
}

/// port: AnimatedBuildingBlock.OnFlagsChanged → UpdateAnimationParameters.
#[crate::probe::hit]
pub fn on_flags_changed(world: &mut World, e: Entity) {
    stamp_animation(world, e);
}

/// port: BaseEntity.ShouldUseCastNoClipChecks and the overrides above, for every entity now: the
/// owners of the colliders the noclip overlap defers to the casts. The base rule (a moving
/// entity, `GetWorldVelocity().magnitude > 0`) holds for a sailing cargo ship or flying CH47, what is
/// parented to them, and the replay's pinned bodies (`vehicle::track::moving`).
/// TODO(exact): other live vehicles, what rides on a pinned body.
#[crate::probe::hit]
pub fn casting_owners(world: &mut World) -> Casting {
    ensure_rules(world);
    let candidates = net_cached(world, (), build_candidates);
    let mut current: FxHashSet<Owner> =
        crate::vehicle::track::moving(world).into_iter().map(super::colliders::owner).collect();
    let now = world.resource::<SimTime>().seconds();
    // Registers TimePlaced, then AnimationStateChange, as a scan of every networkable did.
    with_query::<(&Networkable, &TimePlaced, Option<&AnimationStateChange>), (), _>(world, |q, world| {
        let rules = world.resource::<Rules>();
        current.extend(
            q.iter(world)
                .filter(|(n, p, _)| now - p.0 <= 5.0 && rules.0.get(&n.prefab_id) == Some(&Rule::Decay))
                .map(|(n, ..)| super::colliders::owner(n.id)),
        );
    });
    // `isAnimating`: a door's leaf is moving while `Busy`. `&Networkable` only narrows the archetypes
    // a rebuild walks (lookups by entity, so its order is moot): every candidate has one.
    with_query::<(&Networkable, Option<&AnimationStateChange>, flags::Parts), (), _>(world, |q, world| {
        let q = q.query(world);
        let animating = |e: Entity| q.get(e).is_ok_and(|(_, a, p)| a.is_some_and(|a| now - a.0 <= 10.0) || flags::of(p) & BUSY != 0);
        current.extend(candidates.animated.iter().filter(|&&(e, _)| animating(e)).map(|&(_, o)| o));
    });
    let movers: Vec<Entity> = with_query::<Entity, Or<(With<CargoShip>, With<Ch47>)>, _>(world, |q, world| q.iter(world).collect());
    for root in movers {
        let aboard = super::root_pose::under(world, root);
        current.extend(std::iter::once(root).chain(aboard).filter_map(|e| moving_owner(world, e)));
    }
    Casting { candidates, current }
}

/// `e`'s collider owner when the base rule holds for it (no override of its own) and it moves.
fn moving_owner(world: &World, e: Entity) -> Option<Owner> {
    let n = world.get::<Networkable>(e).filter(|n| !world.resource::<Rules>().0.contains_key(&n.prefab_id))?;
    let v = crate::deployable::sam::velocity::world_velocity(world, e);
    (crate::math::unity::magnitude(v) > 0.0).then(|| super::colliders::owner(n.id))
}

/// What `casting_owners` leaves in the world, in its order (the `Rules` resource, its queries'
/// component ids), without its scans: a frame that skips them ends as one that ran them.
pub fn register(world: &mut World) {
    ensure_rules(world);
    world.register_component::<Networkable>();
    if crate::populate::pinned::clock(world).is_some() {
        world.register_component::<crate::vehicle::track::Track>();
    }
    world.register_component::<TimePlaced>();
    world.register_component::<AnimationStateChange>();
    world.register_component::<crate::building::Placed>();
    world.register_component::<flags::BaseFlags>();
    world.register_component::<crate::entity::saved::Restored>();
    world.register_component::<CargoShip>();
    world.register_component::<Ch47>();
}

/// `casting_owners`' answer: the `Always` owners, shared until a networkable comes or goes, and
/// this frame's timed ones.
pub struct Casting {
    candidates: Arc<Candidates>,
    current: FxHashSet<Owner>,
}

impl Casting {
    pub fn contains(&self, owner: Owner) -> bool {
        self.candidates.always.contains(&owner) || self.current.contains(&owner)
    }
}

/// The owners whose rule is `Always`, and the entities whose rule is `Animated`.
struct Candidates {
    always: FxHashSet<Owner>,
    animated: Vec<(Entity, Owner)>,
}

fn build_candidates(world: &mut World) -> Candidates {
    let mut q = world.query::<(Entity, &Networkable)>();
    let mut c = Candidates { always: FxHashSet::default(), animated: Vec::new() };
    let rules = world.resource::<Rules>();
    for (e, n) in q.iter(world) {
        match rules.0.get(&n.prefab_id) {
            Some(Rule::Always) => {
                c.always.insert(super::colliders::owner(n.id));
            }
            Some(Rule::Animated) => c.animated.push((e, super::colliders::owner(n.id))),
            _ => {}
        }
    }
    c
}
