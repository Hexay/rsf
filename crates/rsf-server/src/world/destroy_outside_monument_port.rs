//! `DestroyOutsideMonument`: a combat entity gibbed once it leaves the monument it spawned in
//! (DestroyOutsideMonument.cs). Monuments are passed as `IsInBounds` closures in
//! `TerrainMeta.Path.Monuments` order; ours pass `Monuments::obbs`.
//! TODO(exact): `obbs` is in map prefab order (matters where two monuments' bounds overlap); a restored
//! carrier's OnEnable isn't run.

use bevy_ecs::prelude::*;
use rsf_physics::Vec3;

use super::monuments::Monuments;
use crate::entity::invoke_handler::invoke_randomized;
use crate::spawn_group::group_port::monument_is_in_bounds;

pub const CHECK: &str = "DestroyOutsideMonument.CheckPosition";
pub const DESTROY: &str = "DestroyOutsideMonument.DoOutsideMonument";

/// The prefab carrying the component and its `checkEvery` (its CheckPosition rows in vanilla's
/// det-invokes.txt repeat at 30 ± 3). TODO(exact): no truth file lists the component's carriers.
const CARRIER: (&str, f32) = ("assets/content/vehicles/crane_magnet/shreddable_pickuptruck.prefab", 30.0);

fn position(world: &World, e: Entity) -> Option<Vec3> {
    world.get::<crate::entity::Transform>(e).map(|t| our_pos(t.position.into()))
}

/// [`on_enable`] of a just created `e` of `prefab`, before its Spawn (lockstep's handler only).
pub fn enable_spawned(world: &mut World, e: Entity, prefab: u32) {
    if world.resource::<crate::truth::StringPool>().name(prefab) != CARRIER.0 {
        return;
    }
    let (Some(pos), Some(m)) = (position(world, e), world.get_resource::<Monuments>()) else { return };
    let tests: Vec<_> = m.obbs.iter().map(|o| move |p: Vec3| monument_is_in_bounds(o, p)).collect();
    let tests: Vec<&dyn Fn(Vec3) -> bool> = tests.iter().map(|t| t as _).collect();
    let mut ours = None;
    let action = on_enable(&mut ours, pos, &tests, CARRIER.1);
    if let (Some(i), Some(mut m)) = (ours, world.get_resource_mut::<Monuments>()) {
        m.ours.insert(e, i);
    }
    match action {
        OutsideMonumentAction::CheckEvery { every, jitter } => invoke_randomized(world, e, CHECK, every, every, jitter),
        OutsideMonumentAction::DestroySoon => invoke_randomized(world, e, DESTROY, 0.5, -1.0, 0.0),
        OutsideMonumentAction::Gib | OutsideMonumentAction::Nothing => {}
    }
}

/// `e`'s due CheckPosition.
pub fn run_check(world: &mut World, e: Entity) {
    let Some(pos) = position(world, e) else { return };
    let inside = world.get_resource::<Monuments>().and_then(|m| m.ours.get(&e).and_then(|&i| m.obbs.get(i))).map(|o| monument_is_in_bounds(o, pos));
    if check_position(inside) == OutsideMonumentAction::Gib {
        destroy(world, e);
    }
}

/// port: DestroyOutsideMonument.DoOutsideMonument
#[crate::probe::hit]
pub fn destroy(world: &mut World, e: Entity) {
    if let Some(mut m) = world.get_resource_mut::<Monuments>() {
        m.ours.remove(&e);
    }
    crate::entity::kill::kill_mode(world, e, rsf_net::DestroyMode::GIB);
}

/// What the component asks of its owner.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum OutsideMonumentAction {
    /// `Invoke(DoOutsideMonument, 0.5)`.
    DestroySoon,
    /// `InvokeRandomized(CheckPosition, every, every, every * 0.1)`.
    CheckEvery { every: f32, jitter: f32 },
    /// `DoOutsideMonument`: `Kill(Gib)`.
    Gib,
    Nothing,
}

/// port: DestroyOutsideMonument.get_OurPos — the entity's `transform.position`.
#[crate::probe::hit]
pub fn our_pos(entity_position: Vec3) -> Vec3 {
    entity_position
}

/// port: DestroyOutsideMonument.GetOurMonument — the first monument whose bounds hold `pos`.
#[crate::probe::hit]
pub fn get_our_monument(pos: Vec3, monuments: &[&dyn Fn(Vec3) -> bool]) -> Option<usize> {
    monuments.iter().position(|in_bounds| in_bounds(pos))
}

/// port: DestroyOutsideMonument.OnEnable — finds its monument once; none: destroyed in 0.5 s.
#[crate::probe::hit]
pub fn on_enable(our_monument: &mut Option<usize>, pos: Vec3, monuments: &[&dyn Fn(Vec3) -> bool], check_every: f32) -> OutsideMonumentAction {
    if our_monument.is_none() {
        *our_monument = get_our_monument(pos, monuments);
    }
    if our_monument.is_none() {
        OutsideMonumentAction::DestroySoon
    } else {
        OutsideMonumentAction::CheckEvery { every: check_every, jitter: (f64::from(check_every) * 0.1) as f32 }
    }
}

/// port: DestroyOutsideMonument.CheckPosition — gibbed outside its monument's bounds.
/// TODO(exact): with no monument vanilla gibs then dereferences null (throws); ours gibs once.
#[crate::probe::hit]
pub fn check_position(our_monument_in_bounds: Option<bool>) -> OutsideMonumentAction {
    match our_monument_in_bounds {
        None | Some(false) => OutsideMonumentAction::Gib,
        Some(true) => OutsideMonumentAction::Nothing,
    }
}
