//! `Construction.UpdatePlacement`: each male socket that can attach to the target proposes a
//! pose, which must pass its socket mods, rock/wall/road tests, reach, deploy volumes and
//! building proximity. The first to pass wins.

use rsf_physics::layers::mask;
use rsf_physics::{Quat, Vec3, v3};

use super::Cx;
use super::defs::Construction;
use super::errors;
use super::geom::{distance, normalized, obb, rot};
use super::rays::{linecast, raycast};
use super::socket::{do_placement, test_target};
use super::socket_mod::check_socket_mods;
use super::target::{Placement, Target};

/// `Layers.Mask.Construction | Deployed`… the road topology bits `0x80800` (Road, Roadside).
const ROAD_TOPOLOGY: i32 = 0x80800;

/// port: Construction.TestPlacingThroughRock — the player's ducked centre must see the ray
/// origin, and the origin the box (its ray entry, else its closest point), past no World collider.
#[crate::probe::hit]
fn through_rock_ok(cx: &Cx, c: &Construction, p: &Placement, target: &Target) -> bool {
    let b = obb(p.position, p.rotation, c.bounds);
    let center = crate::entity::bounds::position(cx.world, target.player).unwrap_or_default()
        + v3(0.0, 0.55, 0.0);
    let origin = target.ray_origin;
    if linecast(cx, center, origin, mask::WORLD) {
        return false;
    }
    let end = match b.trace(origin, target.ray_dir, f32::INFINITY) {
        Some(t) => origin + target.ray_dir * t,
        None => b.closest_point(origin),
    };
    !linecast(cx, origin, end, mask::WORLD)
}

/// port: Construction.TestPlacingThroughWall — the first Construction hit from the ray origin
/// to the placement is the target block itself, or within 0.2 m of the placement.
#[crate::probe::hit]
fn through_wall_ok(cx: &Cx, c: &Construction, p: &Placement, target: &Target) -> bool {
    let mut position = p.position;
    if let Some(off) = c.deploy_offset {
        position = position + rot(p.rotation, off);
    }
    let v = position - target.ray_origin;
    let len = super::geom::magnitude(v);
    let Some(hit) = raycast(
        cx,
        target.ray_origin,
        normalized(v),
        len,
        mask::CONSTRUCTION,
    ) else {
        return true;
    };
    let hit_entity = super::vis::entity_of(cx.world, hit.owner);
    let is_stability =
        hit_entity.is_some_and(|e| cx.world.get::<crate::stability::Stability>(e).is_some());
    if !c.enforce_los_against_parent && is_stability && hit_entity == target.entity() {
        return true;
    }
    len - hit.distance < 0.2
}

/// port: Construction.TestPlacingCloseToRoad — within 9 m above/below the terrain, the box's
/// centre and corners keep clear of road topology by up to 3 m.
#[crate::probe::hit]
fn close_to_road_ok(cx: &Cx, c: &Construction, p: &Placement) -> bool {
    if c.can_place_on_roads {
        return true;
    }
    let Some(layers) = cx
        .world
        .get_resource::<crate::populate::Spawner>()
        .map(|s| s.layers())
    else {
        return true;
    };
    let b = obb(p.position, p.rotation, c.bounds);
    let dy = (cx.phys.world.terrain_height(b.position.x, b.position.z) - b.position.y).abs();
    if dy > 9.0 {
        return true;
    }
    let radius = crate::math::mathf::lerp(3.0, 0.0, dy / 9.0);
    let one_over = 1.0 / layers.size;
    let topo = |q: Vec3| {
        layers.topology.topology_radius(
            layers.normalize(q.x),
            layers.normalize(q.z),
            one_over,
            radius,
        )
    };
    let all = topo(b.position)
        | topo(b.get_point(-1.0, 0.0, -1.0))
        | topo(b.get_point(-1.0, 0.0, 1.0))
        | topo(b.get_point(1.0, 0.0, -1.0))
        | topo(b.get_point(1.0, 0.0, 1.0));
    all & ROAD_TOPOLOGY == 0
}

/// Whether socket `i` of the target entity already holds its connections (`IsOccupied`),
/// linking the entity to its neighbours first as `GetEntityLinks` does.
fn target_occupied(cx: &Cx, target: &Target) -> bool {
    let (Some(e), Some((i, _))) = (target.entity(), target.socket.as_ref()) else {
        return false;
    };
    super::manager::is_occupied(cx.world, e, *i)
}

/// UpdatePlacement's privilege gates: a cupboard not onto another's privilege (`StackPrivilege`),
/// and not building-blocked there. `Some(buildingBlocked)` when placeable.
fn privilege_ok(cx: &Cx, c: &Construction, target: &Target, p: &Placement) -> Option<bool> {
    use crate::privilege::lookup;
    let obb = lookup::obb_of(p.position, p.rotation, c.bounds);
    let is_privilege = crate::privilege::cupboard::is_privilege_prefab(cx.world, c.prefab_id);
    if is_privilege && !lookup::can_place_building_privilege(cx.world, target.player, &obb) {
        cx.error.set(errors::STACK_PRIVILEGE);
        return None;
    }
    let blocked = lookup::is_building_blocked_at(cx.world, target.player, &obb);
    if !c.can_bypass_building_permission && blocked {
        cx.error.set(errors::NO_PERMISSION);
        return None;
    }
    Some(blocked)
}

/// port: Construction.UpdatePlacement — the accepted pose, or `None` with the error set.
/// Deep sea, boats, tutorial islands and creative modes do not exist here.
#[crate::probe::hit]
pub fn update_placement(cx: &Cx, c: &Construction, target: &mut Target) -> Option<(Vec3, Quat)> {
    if !target.valid {
        return None;
    }
    if !c.can_bypass_building_permission
        && !crate::privilege::lookup::can_build(cx.world, target.player)
    {
        cx.error.set(errors::NO_PERMISSION);
        return None;
    }
    let player_eyes = crate::entity::bounds::eyes_position(cx.world, target.player);
    for si in 0..c.sockets.len() {
        let s = &c.sockets[si];
        if !s.male || s.male_dummy || !test_target(c, si, target) {
            continue;
        }
        if target_occupied(cx, target) {
            continue;
        }
        let mut p = do_placement(cx, c, si, target);
        if !p.is_populated || !check_socket_mods(cx, c, si, &mut p) {
            continue;
        }
        if !through_rock_ok(cx, c, &p, target) {
            cx.error.set(errors::THROUGH_ROCK);
            continue;
        }
        if !c.alternative_los.is_empty() {
            if target.socket.is_none() && !through_wall_ok(cx, c, &p, target) {
                cx.error.set(errors::THROUGH_WALLS);
                cx.error.debug("Placing through walls");
                continue;
            }
            if !super::los::placement_has_line_of_sight(cx, &p, c, target) {
                cx.error.set(errors::LINE_OF_SIGHT_BLOCKED);
                continue;
            }
        } else if !through_wall_ok(cx, c, &p, target) {
            cx.error.set(errors::THROUGH_WALLS);
            cx.error.debug("Placing through walls");
            continue;
        }
        if !close_to_road_ok(cx, c, &p) {
            cx.error.set(errors::TOO_CLOSE_TO_ROAD);
            continue;
        }
        if target.entity.as_ref().is_some_and(|t| t.is_door) && target.socket.is_none() {
            cx.error.set(errors::CANT_DEPLOY_ON_DOOR);
            continue;
        }
        if distance(p.position, player_eyes) > c.max_place_distance + 1.0 {
            cx.error.set(errors::TOO_FAR_AWAY);
            continue;
        }
        if let Some(hit) = super::volume::check_hit(cx, c, p.position, p.rotation, -1, None) {
            // A detailed error is a plain string: its phrase has no token.
            match super::blocked_by::blocked_by_error(cx, &hit) {
                Some(text) => cx.error.set_owned(String::new(), text),
                None => cx.error.set(errors::NOT_ENOUGH_SPACE),
            }
            continue;
        }
        if super::proximity::check(cx, c, target.player, p.position, p.rotation) {
            continue;
        }
        let Some(blocked) = privilege_ok(cx, c, target, &p) else {
            continue;
        };
        target.building_blocked = blocked;
        if c.hold_to_place_duration > 0.0 && !super::hold_place::held_long_enough(cx.world, target.player, c.hold_to_place_duration) {
            return None;
        }
        return Some((p.position, p.rotation));
    }
    None
}
