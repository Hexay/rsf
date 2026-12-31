//! `TreeEntity`: the hotspot bonus game (an X marker entity, `tree_marker`; hitting it raises
//! `gatherScale`), crack sounds, birds, and the fall when it dies.

use bevy_ecs::prelude::*;
use rsf_physics::Vec3 as PVec3;

use crate::entity::invoke::Invoke;
use super::resource::{Resource, base_on_attacked};
use super::tree_marker::{
    cleanup_marker, did_hit_marker, marker_entity, marker_pose, spawn_marker,
};
use crate::combat::effects::run_at;
use crate::combat::hit::HitInfo;
use crate::entity::bounds::position;
use crate::entity::rpc::{rpc_to_group, vector_arg};
use crate::entity::{NetId, Networkable, kill};
use crate::math::mathf::clamp;
use crate::truth::{Prefabs, StringPool};

const BIRDS: &str = "assets/prefabs/npc/birds/birdemission.prefab";

#[derive(Component, Debug, Clone)]
pub struct TreeState {
    pub last_hit_time: f32,
    pub bonus_level: i32,
    pub marker: Option<NetId>,
    pub last_direction: f32,
    pub last_hit_marker_index: i32,
    pub next_bird_time: f32,
    pub bird_cycle: u32,
}

/// port: TreeEntity.ServerInit — `lastDirection` ±1 at random, then the tree addition; one recorded
/// call of the site, as vanilla's tap records it.
#[crate::probe::hit]
pub fn server_init(world: &mut World, e: Entity) {
    crate::rand::with_span(world, SERVER_INIT, |world| server_init_draws(world, e));
}

/// [`server_init`]'s rand site: TryAddTreeAddition's draw is part of its call.
pub(super) const SERVER_INIT: &str = "TreeEntity.ServerInit";

fn server_init_draws(world: &mut World, e: Entity) {
    let dir = if crate::rand::range_int(world, SERVER_INIT, 0, 2) != 0 {
        1.0
    } else {
        -1.0
    };
    world.entity_mut(e).insert(TreeState {
        last_hit_time: 0.0,
        bonus_level: 0,
        marker: None,
        last_direction: dir,
        last_hit_marker_index: -1,
        next_bird_time: 0.0,
        bird_cycle: 0,
    });
    super::tree_addition::try_add(world, e);
}

/// port: TreeEntity.OnAttacked — the bonus needs the marker hit, unless the tool bypasses the
/// game (`ResourceGatherItemConfig`: every hit is a bonus hit at the hit point, capped by its
/// scale, and no new marker); the first gathering hit starts the game and places a marker.
#[crate::probe::hit]
pub fn on_attacked(world: &mut World, e: Entity, info: &mut HitInfo) {
    let now = crate::determinism::start::time(world);
    // Before the clone: the re-insert below would otherwise undo its bird cycle and time.
    do_birds(world, e);
    let Some(mut s) = world.get::<TreeState>(e).cloned() else {
        return base_on_attacked(world, e, info);
    };
    let since = now - s.last_hit_time;
    s.last_hit_time = now;
    world.entity_mut(e).insert(s.clone());
    let bypass = super::bypass::hotspot_bypass(world, e, info);
    let has_bonus_game = prefab_info(world, e).is_some_and(|r| r.0);
    let marker = marker_entity(world, &s);
    let hit_marker = marker.is_some_and(|m| did_hit_marker(world, m, info));
    if !has_bonus_game
        || !info.can_gather
        || info.initiator.is_none()
        || (marker.is_some() && bypass.is_none() && !hit_marker)
    {
        return base_on_attacked(world, e, info);
    }
    if (bypass.is_some() || marker.is_some()) && !info.did_gather && info.gather_scale > 0.0 {
        let (pos, up) = match marker {
            Some(m) if bypass.is_none() => marker_pose(world, m),
            _ => (info.hit_position_world, info.hit_normal_world),
        };
        let mut args = vector_arg(pos.into());
        args.extend(vector_arg(up.into()));
        args.extend(s.bonus_level.to_le_bytes());
        let name = world.resource::<StringPool>().get("HotspotHit");
        rpc_to_group(world, e, name, args);
        s.bonus_level += 1;
        info.gather_scale = 1.0 + clamp(s.bonus_level as f32 * 0.125, 0.0, bypass.unwrap_or(1.0));    }
    let from = marker.map_or(info.hit_position_world, |m| marker_pose(world, m).0);
    cleanup_marker(world, &mut s);
    world.entity_mut(e).insert(s.clone());
    if since > 5.0 {
        crate::entity::invoke_lockstep::invoke(world, e, Invoke::StopBonusGame, 60.0);
    }
    base_on_attacked(world, e, info);
    let Some(health) = world
        .get::<Resource>(e)
        .map(|r| r.health)
        .filter(|h| *h > 0.0)
    else {
        return;
    };
    if bypass.is_none() {
        spawn_marker(world, e, from);
    }
    let k = crate::math::mathf::ceil_to_int(health / info.damage_types.total());
    let crack = match k {
        ..2 => Some(1i32),
        2..5 => Some(0),
        _ => None,
    };
    if let Some(c) = crack {
        let name = world.resource::<StringPool>().get("CrackSound");
        rpc_to_group(world, e, name, c.to_le_bytes().to_vec());
    }
}

/// (`hasBonusGame`, `fallOnDied`, `fallDuration`).
fn prefab_info(world: &World, e: Entity) -> Option<(bool, bool, f32)> {
    let id = world.get::<Networkable>(e)?.prefab_id;
    let r = world
        .resource::<Prefabs>()
        .get(id)?
        .fields
        .resource
        .clone()?;
    Some((r.has_bonus_game, r.fall_on_died, r.fall_duration))
}

/// port: TreeEntity.StopBonusGame (the invoke)
#[crate::probe::hit]
pub fn stop_bonus_game(world: &mut World, e: Entity) {
    let Some(mut s) = world.get::<TreeState>(e).cloned() else {
        return;
    };
    cleanup_marker(world, &mut s);
    s.last_hit_time = 0.0;
    s.bonus_level = 0;
    world.entity_mut(e).insert(s);
}

/// port: SeedRandom.Range(ref uint,int,int) — one xorshift32 step.
#[crate::probe::hit]
pub(crate) fn seed_range(seed: u32, min: i32, max: i32) -> i32 {
    let mut x = seed;
    x ^= x << 13;
    x ^= x >> 17;
    x ^= x << 5;
    min + (x % (max - min) as u32) as i32
}

/// port: TreeEntity.DoBirds — trees taller than 12 m, at most every 90 s, when the tree's
/// seeded coin (`net id + birdCycleIndex`) says so. `nextBirdTime` is realtime.
#[crate::probe::hit]
fn do_birds(world: &mut World, e: Entity) {
    let now = crate::sim::realtime(world);
    let Some(mut s) = world.get::<TreeState>(e).cloned() else {
        return;
    };
    let ext_y = world
        .get::<Networkable>(e)
        .and_then(|n| world.resource::<Prefabs>().get(n.prefab_id))
        .and_then(|p| p.bounds)
        .map_or(0.0, |b| b.extents.y);
    if now < s.next_bird_time || ext_y < 6.0 {
        return;
    }
    let id = world.get::<Networkable>(e).map_or(0, |n| n.id.0 as u32);
    if seed_range(id.wrapping_add(s.bird_cycle), 0, 2) == 0 {
        let h = crate::rand::range(world, "TreeEntity.DoBirds", ext_y * 0.65, ext_y * 0.9);
        let at = position(world, e).unwrap_or_default() + PVec3::UP * h;
        run_at(world, BIRDS, at, PVec3::UP, 0);
    }
    s.bird_cycle += 1;
    s.next_bird_time = now + 90.0;
    world.entity_mut(e).insert(s);
}

/// port: TreeEntity.OnDied — marker gone, then (`fallOnDied`) RPC `TreeFall(attack direction)`
/// to the group and `Kill()` after `fallDuration + 1` s; otherwise killed now.
#[crate::probe::hit]
pub fn on_died(world: &mut World, e: Entity, info: &HitInfo) {
    if world.get::<Resource>(e).is_none_or(|r| r.killed) {
        return;
    }
    if let Some(mut r) = world.get_mut::<Resource>(e) {
        r.killed = true;
    }
    if let Some(mut s) = world.get::<TreeState>(e).cloned() {
        cleanup_marker(world, &mut s);
        world.entity_mut(e).insert(s);
    }
    super::tree_addition::try_kill(world, e);
    let (_, fall, duration) = prefab_info(world, e).unwrap_or((true, true, 1.5));
    if !fall {
        return kill::kill(world, e);
    }
    crate::entity::colliders::remove_colliders(world, e);
    let mut dir = info.attack_normal();
    if dir == PVec3::ZERO {
        let p = position(world, e).unwrap_or_default();
        dir = crate::math::rot::direction_2d(p, info.point_start);
    }
    let name = world.resource::<StringPool>().get("TreeFall");
    rpc_to_group(world, e, name, vector_arg(dir.into()));
    crate::vehicle::vine::trees::on_fall_server(world, e);
    crate::entity::invoke_lockstep::invoke(world, e, Invoke::Kill(crate::entity::invoke_lockstep::kill::TREE), duration + 1.0);
}
