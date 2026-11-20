//! The spawn point cleared before a purchase spawns: old vehicles and gibs killed, players
//! pushed out to the nudge radius.

use bevy_ecs::prelude::*;
use rsf_physics::{Vec3, v3};

use super::{is_spawn_user, spawn_point};
use crate::deployable::ctx::{self, Args};
use crate::entity::broadcast::vis_entities_collide;
use crate::truth::vehicle_spawners::{LocalBox, SpawnerDef, SpawnerType};

/// `GetOccupyLayer`'s base 32768 (CleanupArea's mask), `ServerGib`'s -2147483647, players' 131072.
const VEHICLE_MASK: i32 = 32768;
const GIB_MASK: i32 = -2_147_483_647;
const PLAYER_MASK: i32 = 131_072;

/// port: VehicleSpawner.CleanupArea — spawn users (a boat spawner spares helicopters), then
/// server gibs, killed.
#[crate::probe::port(this = spawner)]
pub(super) fn cleanup_area(world: &mut World, spawner: Entity, d: &SpawnerDef, radius: f32) {
    let (at, _) = spawn_point(world, spawner, d);
    for v in vis_entities_collide(world, at, radius, VEHICLE_MASK) {
        let spared = d.kind == SpawnerType::Boats && ctx::is(world, v, "BaseHelicopter");
        if is_spawn_user(world, v) && !spared && world.get_entity(v).is_ok() {
            crate::entity::kill::kill(world, v);
        }
    }
    for g in vis_entities_collide(world, at, radius, GIB_MASK) {
        if ctx::is(world, g, "ServerGib") && world.get_entity(g).is_ok() {
            crate::entity::kill::kill(world, g);
        }
    }
}

/// port: VehicleSpawner.NudgePlayersInRadius — connected, unmounted, non-NPC players (inside
/// the nudge trigger, when there is one) moved `radius` out from the spawn point and told so.
#[crate::probe::port(this = spawner)]
pub(super) fn nudge_players_in_radius(world: &mut World, spawner: Entity, d: &SpawnerDef, radius: f32) {
    let (at, _) = spawn_point(world, spawner, d);
    for p in vis_entities_collide(world, at, radius, PLAYER_MASK) {
        let Some(pos) = world.get::<crate::entity::player::Player>(p).filter(|pl| pl.owner.is_some()).and_then(|_| crate::entity::bounds::position(world, p)) else {
            continue;
        };
        let inside = d.nudge.as_ref().is_none_or(|b| in_trigger(world, spawner, b, pos));
        if !inside || crate::npc::is(world, p) || world.get::<super::super::Mounted>(p).is_some() {
            continue;
        }
        let to = at + direction_2d(pos, at) * radius + v3(0.0, 0.1, 0.0);
        crate::vehicle::mount::move_position(world, p, to.into());
        ctx::rpc_player(world, p, p, "ForcePositionTo", Args::new().vec3([to.x, to.y, to.z]));
    }
}

/// `Vector3Ex.Direction2D(a, b)`: (a - b) flattened, normalized (zero stays zero).
fn direction_2d(a: Vec3, b: Vec3) -> Vec3 {
    let d = v3(a.x - b.x, 0.0, a.z - b.z);
    let len = d.length();
    if len > 1e-5 { d * (1.0 / len) } else { Vec3::ZERO }
}

/// `additionalNudgeTrigger.entityContents.Contains(player)` — TODO trigger membership (the
/// player's collider against the box, its interest layers): ours tests the player's position.
fn in_trigger(world: &World, spawner: Entity, b: &LocalBox, pos: Vec3) -> bool {
    let (sp, sr) = crate::entity::bounds::world_frame(world, spawner);
    let (bp, br) = (sp + sr.rotate(b.position), rsf_physics::math::unity::mul_hierarchy(sr, b.rotation));
    let scaled = |v: Vec3| v3(v.x * b.scale.x, v.y * b.scale.y, v.z * b.scale.z);
    let local = br.rotate_inv(pos - bp) - scaled(b.center);
    let half = scaled(b.size) * 0.5;
    local.x.abs() <= half.x && local.y.abs() <= half.y && local.z.abs() <= half.z
}
