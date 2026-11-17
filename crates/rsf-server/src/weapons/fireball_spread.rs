//! A fireball's spread child.

use bevy_ecs::prelude::*;
use rsf_physics::Vec3 as PVec3;

use super::{FireBall, spawn_fireball};
use crate::entity::Transform;
use crate::rand;
use crate::truth::Prefabs;

const SPREAD_SITE: &str = "FireBall.TryToSpread";

/// port: FireBall.TryToSpread — won against `0.9 − generation × 0.1`, the `spreadSubEntity`
/// spawns 0.25 m up and flies off a 45° cone around up at 5–8 m/s. `CreateEntity` made it at the
/// origin: `pose_sync` may put it back there.
#[crate::probe::hit]
pub(super) fn try_to_spread(world: &mut World, e: Entity) {
    let Some(f) = world.get::<FireBall>(e).cloned() else {
        return;
    };
    let won = rand::range(world, SPREAD_SITE, 0.0, 1.0) < 0.9 - f.generation * 0.1;
    if let Some(mut fb) = world.get_mut::<FireBall>(e) {
        fb.spread_at = None;
    }
    let child = f.fields.spread_sub_entity.as_deref().filter(|_| won);
    let Some(prefab) = child.and_then(|p| world.resource::<Prefabs>().id_of(p)) else {
        return;
    };
    let pos: PVec3 = world.get::<Transform>(e).map_or(PVec3::ZERO, |x| x.position.into());
    let Some(c) = spawn_fireball(world, prefab, pos + rsf_physics::v3(0.0, 0.25, 0.0), None) else {
        return;
    };
    // `SendMessage("SetGeneration", float)` reaches `SetGeneration(int)`: vanilla's rolls
    // (heli-main f6712: 0.83 fails) put the child at the parent's generation + 1
    if let Some(mut fb) = world.get_mut::<FireBall>(c) {
        fb.creator = f.creator;
        fb.generation = f.generation + 1.0;
    }
    let dir = super::super::launcher::aim_cone_direction(world, 45.0, PVec3::UP);
    crate::plugins::event_hooks::pair(world, rsf_plugins::Hook::OnFireBallSpread, e, c);
    let speed = rand::range(world, SPREAD_SITE, 5.0, 8.0);
    crate::item_physics::launch(world, c, dir * speed);
    crate::item_physics::pose_sync::moved_from_origin(world, c, true);
}
