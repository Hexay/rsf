//! `BaseMelee.PlayerAttack`'s AntiHack block (BaseMelee.cs:597-806) at `antihack.melee_protection`
//! 5: every failed check is logged and marks the attack invalid; the caller drops an invalid one
//! (`AddViolation(melee_penalty 0)`). Convar defaults from out/truth/25675327/convars.json.

use bevy_ecs::prelude::*;
use rsf_physics::Vec3 as PVec3;
use rsf_physics::layers::mask;
use rsf_physics::math::unity::normalized_managed as normalized;

use crate::combat::hit::HitInfo;
use crate::entity::attack::desync_clamped;
use crate::entity::bounds::{
    antihack_padding, antihack_velocity, center_point, closest_point, distance, eyes_center,
    eyes_position, rotation_of,
};
use crate::entity::colliders::owner;
use crate::entity::player::{Player, flags};
use crate::entity::tick_history::{TickHistory, magnitude};
use crate::entity::{Networkable, Transform};
use crate::item_physics::net_position::PositionTick;
use crate::physics::Physics;
use crate::sim::SimTime;
use crate::truth::Prefabs;

/// `antihack.melee_forgiveness`.
const FORGIVENESS: f32 = 0.5;
/// `antihack.melee_clientframes` / `melee_serverframes`.
const CLIENT_FRAMES: f32 = 2.0;
const SERVER_FRAMES: f32 = 2.0;
/// `Time.fixedDeltaTime` (`physics.steps` 16).
const FIXED_DELTA: f32 = 0.0625;
const BACKTRACKING: f32 = 0.01;
const LOS_FORGIVENESS: f32 = 0.2;
const REALPOS_DISTANCE: f32 = 1.3;
const ENTITY_BOUNDS_RADIUS: f32 = 0.05;
const TICK_HISTORY_FORGIVENESS: f32 = 0.1;
/// `Layers.MeleeLineOfSightCheck` + Terrain (`melee_terraincheck`) + Vehicle_Large (`melee_vehiclecheck`).
const LOS_MASK: i32 = mask::MELEE_LINE_OF_SIGHT_CHECK | mask::TERRAIN | 0x0800_0000;

fn is(world: &World, e: Entity, t: &str) -> bool {
    world
        .get::<Networkable>(e)
        .and_then(|n| world.resource::<Prefabs>().get(n.prefab_id))
        .is_some_and(|p| p.is(t))
}

fn reject(why: &str) -> bool {
    tracing::debug!(target: "rsf_server::validate", "AntiHack MeleeHack: {why}");
    false
}

/// port: BaseMelee.PlayerAttack (the `melee_protection` block) — `true` when the attack stands.
#[crate::probe::hit]
pub fn validate(world: &World, player: Entity, info: &HitInfo, max_distance: f32) -> bool {
    let phys = world.resource::<Physics>();
    let game = phys.game();
    let time = world.resource::<SimTime>();
    let mut ok = true;
    let forg = 1.0 + FORGIVENESS;
    let frames = SERVER_FRAMES * time.slack_delta().max(FIXED_DELTA);
    let desync = desync_clamped(world, Some(player)).unwrap_or(0.0);
    let dt = (desync + CLIENT_FRAMES / 60.0 + frames) * forg;
    let target = info.hit_entity;
    let target_player = target.and_then(|t| world.get::<Player>(t).map(|p| (t, p)));
    let hit = info.hit_position_world;
    if target_player.is_some()
        && crate::combat::skeleton::bone_area(world, info) == crate::combat::skeleton::area::NONE
    {
        ok = reject(&format!("Bone is invalid (bone {})", info.hit_bone));
    }
    if let Some(t) = target {
        let allowed = antihack_padding(world, t) + dt * antihack_velocity(world, t);
        let d = distance(world, t, hit);
        if d > allowed {
            ok = reject(&format!(
                "Entity too far away ({d} m > {allowed} m in {dt} s)"
            ));
        }
    }
    if let Some((t, p)) = target_player
        && ok
        && !p.has(flags::SLEEPING)
        && !p.has(crate::combat::wounded::WOUNDED)
    {
        let allowed = antihack_padding(world, t) + TICK_HISTORY_FORGIVENESS;
        let d = history_distance(world, t, hit);
        if d > allowed {
            ok = reject(&format!("Player too far away ({d} m > {allowed} m)"));
        }
    }
    let allowed = antihack_padding(world, player) + forg * max_distance;
    let d = history_distance(world, player, hit);
    if d > allowed {
        ok = reject(&format!(
            "Initiator too far away (tick history) ({d} m > {allowed} m)"
        ));
    }
    if let Some(t) = target {
        let (p0, p1) = (eyes_center(world, player), eyes_position(world, player));
        let p2 = info.point_start;
        let p4 = hit - normalized(hit - p2) * 0.001;
        let p3 = info.position_on_ray(p4);
        let back = |a: PVec3, b: PVec3| normalized(b - a) * BACKTRACKING;
        let (b1, b2, b3) = (back(p0, p1), back(p1, p2), back(p2, p3));
        let los = |a, b| game.line_of_sight(a, b, LOS_MASK, 0.0, 0.0, None);
        let segments = [
            (p0 - b1, p1 + b1),
            (p1 - b2, p2 + b2),
            (p2 - b3, p3),
            (p3, p4),
            (p1, p4),
        ];
        if let Some(i) = segments.iter().position(|&(a, b)| !los(a, b)) {
            let (a, b) = segments[i];
            let d = b - a;
            let hit = game.trace(a, normalized(d), 0.0, magnitude(d), LOS_MASK, None);
            let what = hit.map(|h| (h.owner, h.layer, h.distance, h.point));
            ok = reject(&format!(
                "Line of sight entity (segment {i} {a:?} -> {b:?}, blocked by (owner, layer, at, point) {what:?})"
            ));
        }
        if target_player.is_none() {
            let c = closest_point(world, t, hit);
            let net = world.get::<Networkable>(t).map(|n| owner(n.id));
            let seen = game.line_of_sight(p1, c, LOS_MASK, 0.0, LOS_FORGIVENESS, net)
                && game.line_of_sight(c, p1, LOS_MASK, LOS_FORGIVENESS, 0.0, net);
            if !seen || magnitude(c - hit) > REALPOS_DISTANCE {
                ok = reject(&format!(
                    "Line of sight entity real position (closest {c:?}, hit {hit:?}, seen {seen})"
                ));
            }
        }
    }
    if let Some((t, _)) = target_player
        && ok
    {
        let (eyes, centre) = (eyes_position(world, t), center_point(world, t));
        let both = |a: PVec3| {
            game.line_of_sight(hit, a, LOS_MASK, 0.0, LOS_FORGIVENESS, None)
                && game.line_of_sight(a, hit, LOS_MASK, LOS_FORGIVENESS, 0.0, None)
        };
        if !both(eyes) && !both(centre) {
            ok = reject("Line of sight player");
        }
    }
    if let Some(t) = target
        && ok
        && target_player.is_none()
        && antihack_velocity(world, t) == 0.0
        && !is_on_moving_object(world, t)
        && !is(world, t, "ResourceEntity")
        && !is(world, t, "CollectibleEntity")
        && !is(world, t, "BaseLock")
        && !NO_COLLIDER_CHECK.iter().any(|c| is(world, t, c))
        && !overlap_sphere_has_entity(world, t, hit)
    {
        ok = reject("Entity hit too far from collider");
    }
    ok
}

/// The combat entities whose `ValidateMeleeColliderAntihack` is false.
const NO_COLLIDER_CHECK: [&str; 7] =
    ["BaseDiggableEntity", "CeilingLight", "ConstructableEntity", "DoorManipulator", "GrowableEntity", "SamSite", "Workbench"];

/// port: BaseEntity.IsOnMovingObject — `syncPosition` on it or up its parents: its prefab's, or a position tick
/// turned on here (nothing whose prefab has it turns it off while alive).
#[crate::probe::hit]
fn is_on_moving_object(world: &World, e: Entity) -> bool {
    let prefabs = world.resource::<Prefabs>();
    let synced = |x: Entity| world.get::<Networkable>(x).and_then(|n| prefabs.get(n.prefab_id)).is_some_and(|p| p.position_tick.is_some());
    let mut at = Some(e);
    while let Some(x) = at {
        if synced(x) || world.get::<PositionTick>(x).is_some() || is(world, x, "BaseCorpse") {
            return true;
        }
        at = crate::children::parent_of(world, x);
    }
    false
}

/// `TickHistory.Distance(player, point)`; an empty history is `player.Distance(point)`.
pub fn history_distance(world: &World, player: Entity, point: PVec3) -> f32 {
    let (Some(h), Some(b)) = (
        world.get::<TickHistory>(player),
        world
            .get::<Networkable>(player)
            .and_then(|n| world.resource::<Prefabs>().get(n.prefab_id))
            .and_then(|p| p.bounds),
    ) else {
        return distance(world, player, point);
    };
    let pos = world
        .get::<Transform>(player)
        .map(|t| t.position.into())
        .unwrap_or_default();
    h.distance(pos, rotation_of(world, player), b, point)
}

/// port: GamePhysics.OverlapSphereHasEntity (`Layers.Client.Melee`, triggers ignored).
#[crate::probe::hit]
fn overlap_sphere_has_entity(world: &World, e: Entity, at: PVec3) -> bool {
    let phys = world.resource::<Physics>();
    let Some(id) = world.get::<Networkable>(e).map(|n| owner(n.id)) else {
        return false;
    };
    let mut hits = Vec::new();
    let filter = rsf_physics::QueryFilter::mask(mask::CLIENT_MELEE);
    phys.world
        .overlap_sphere(at, ENTITY_BOUNDS_RADIUS, &filter, &mut hits);
    hits.into_iter()
        .any(|r| phys.world.describe(r).is_some_and(|(_, o)| o == id))
}
