//! `Socket_Base.CheckSocketMods` and each `SocketMod.DoCheck` placement evaluates.

use rsf_physics::layers::mask;
use rsf_physics::{Vec3, v3};

use super::Cx;
use super::defs::{Bounds, Construction};
use super::errors;
use super::geom::{dot_degrees, mul, rot};
use super::socket_def::{ModKind, Socket, SocketModDef};
use super::socket_mod_overlap::{area_check, at, fail, sphere_check};
use super::target::Placement;
use super::vis;
use crate::farming::Growable;

/// port: SocketMod_TerrainCheck.IsInTerrain (no tutorial islands, deep sea or terrain ignore
/// volumes; world colliders carry no monument/tag data, so a World hit counts as terrain).
#[crate::probe::hit]
fn is_in_terrain(cx: &Cx, p: Vec3) -> bool {
    let Some(terrain) = cx.phys.world.terrain() else {
        return false;
    };
    if terrain.out_of_bounds(p.x, p.z) {
        return false;
    }
    let mut hits = Vec::new();
    cx.game().trace_all_unordered(
        p + v3(0.0, 3.0, 0.0),
        v3(0.0, -1.0, 0.0),
        0.0,
        3.0,
        mask::WORLD,
        None,
        &mut hits,
    );
    !hits.is_empty() || terrain.mesh_height(p.x, p.z) > p.y
}

/// `WaterLevel.GetWaterInfo(pos, waves, volumes).isValid` — the ocean at rest, as rsf-antihack.
fn in_water(cx: &Cx, p: Vec3) -> bool {
    p.y <= 0.0 && p.y >= cx.phys.world.terrain_height(p.x, p.z) - 1.0
}

/// port: SocketMod.DoCheck and its overrides. `Attraction` has none; `Other` (road, boat
/// building…) passes: those mods sit on prefabs placement does not cover yet.
#[crate::probe::hit]
fn do_check(cx: &Cx, s: &Socket, mods: &[SocketModDef], i: usize, place: &mut Placement) -> bool {
    let m = &mods[i];
    match &m.kind {
        ModKind::TerrainCheck {
            wants_in_terrain, ..
        } => {
            is_in_terrain(cx, at(m, place)) == *wants_in_terrain
                || fail(cx, m, errors::NOT_IN_TERRAIN)
        }
        // CheckSocketMods takes the grouping's own (usually empty) message, not the child's.
        ModKind::Grouping => {
            let mut kids = mods.iter().enumerate().filter(|(_, c)| c.grouping == Some(i)).peekable();
            kids.peek().is_none()
                || kids.any(|(j, _)| do_check(cx, s, mods, j, place))
                || fail(cx, m, ("", ""))
        }
        ModKind::AngleCheck {
            world_normal,
            within_degrees,
            use_placement_normal,
        } => {
            let v = if *use_placement_normal {
                v3(0.0, 0.0, 1.0)
            } else {
                v3(0.0, 1.0, 0.0)
            };
            let a = dot_degrees(*world_normal, rot(place.rotation, v));
            let ok = if *use_placement_normal {
                a >= *within_degrees
            } else {
                a < *within_degrees
            };
            ok || fail(cx, m, errors::INVALID_ANGLE)
        }
        ModKind::SphereCheck {
            radius,
            layer_mask,
            wants_collide,
            require_monument,
            ignore_anti_large_vehicle_check,
            entity_whitelist,
        } => sphere_check(
            cx,
            m,
            place,
            *radius,
            *layer_mask,
            *wants_collide,
            *require_monument,
            *ignore_anti_large_vehicle_check,
            entity_whitelist,
        ),
        ModKind::AreaCheck {
            center,
            extents,
            layer_mask,
            wants_inside,
            ignore_anti_large_vehicle_check,
        } => area_check(
            cx,
            m,
            place,
            Bounds {
                center: *center,
                extents: *extents,
            },
            *layer_mask,
            *wants_inside,
            *ignore_anti_large_vehicle_check,
        ),
        ModKind::InWater {
            wants_in_water,
            exclude_artificial_water,
        } => {
            let e = match (*wants_in_water, *exclude_artificial_water) {
                (false, _) => errors::IN_WATER,
                (true, false) => errors::WANTS_WATER,
                (true, true) => errors::WANTS_WATER_BODY,
            };
            in_water(cx, at(m, place) - v3(0.0, 0.1, 0.0)) == *wants_in_water || fail(cx, m, e)
        }
        ModKind::PlantCheck {
            radius,
            layer_mask,
            wants_collide,
            ..
        } => {
            let center = at(m, place);
            let mut ents = vis::entities(cx.world, cx.phys, center, *radius, *layer_mask);
            ents.extend(vis::in_sphere(cx.world, center, *radius));
            let mut ok = !*wants_collide;
            for e in ents.into_iter().filter(|&e| !place.should_ignore(e)) {
                if cx.world.get::<Growable>(e).is_some() {
                    ok = *wants_collide;
                    break;
                }
            }
            ok || fail(cx, m, ("", ""))
        }
        ModKind::BuildingBlock {
            radius,
            layer_mask,
            wants_collide,
            boat,
        } => {
            // Boat netting (SocketMod_BoatBuildingNetting) has no entities yet: never contained.
            let contained = !*boat
                && vis::entities(cx.world, cx.phys, at(m, place), *radius, *layer_mask)
                    .into_iter()
                    .any(|e| cx.world.get::<super::block::Block>(e).is_some());
            let e = match (*boat, *wants_collide) {
                (true, true) => errors::MUST_PLACE_ON_NETTING,
                (true, false) => errors::CANT_PLACE_ON_NETTING,
                _ => errors::MUST_PLACE_ON_CONSTRUCTION,
            };
            contained == *wants_collide || fail(cx, m, e)
        }
        ModKind::EntityCheck {
            radius,
            layer_mask,
            wants_collide,
            entity_types,
        } => {
            let mut ok = !*wants_collide;
            for e in vis::entities(cx.world, cx.phys, at(m, place), *radius, *layer_mask) {
                if place.should_ignore(e) {
                    continue;
                }
                let p = cx
                    .world
                    .get::<crate::entity::Networkable>(e)
                    .map(|n| n.prefab_id);
                if p.is_some_and(|p| entity_types.contains(&p)) {
                    ok = *wants_collide;
                    break;
                }
            }
            ok || fail(cx, m, errors::INVALID_ENTITY)
        }
        ModKind::Inside { wants_inside } => {
            let base = place.position + rot(place.rotation, s.local_position);
            let q = mul(place.rotation, s.local_rotation);
            let pos = base + rot(q, m.local_position);
            let outside = super::rays::inside_mod_is_outside(
                cx,
                pos,
                mul(q, m.local_rotation),
                &super::rays::inside_lookup_dirs(),
            );
            let e = if *wants_inside {
                errors::WANTS_INSIDE
            } else {
                errors::WANTS_OUTSIDE
            };
            (!*wants_inside == outside) || fail(cx, m, e)
        }
        ModKind::Attraction(_) | ModKind::Other(_) => true,
    }
}

/// Every `SocketMod_Inside` of `s` passes at `place`, grouped ones included (BuildingBlock.CheckWallpaper).
pub fn inside_mods_pass(cx: &Cx, s: &Socket, place: &mut Placement) -> bool {
    (0..s.mods.len()).all(|i| !matches!(s.mods[i].kind, ModKind::Inside { .. }) || do_check(cx, s, &s.mods, i, place))
}

/// port: Socket_Base.CheckSocketMods — every ungrouped mod (groupings check their children);
/// a parenting placement with an area check must have found its parent.
#[crate::probe::port(ent = None, user = None)]
pub fn check_socket_mods(cx: &Cx, c: &Construction, si: usize, place: &mut Placement) -> bool {
    let s = &c.sockets[si];
    for m in &s.mods {
        if let ModKind::Attraction(a) = &m.kind {
            a.modify_placement(cx, m.position, place);
        }
    }
    let mut area = false;
    for (i, m) in s
        .mods
        .iter()
        .enumerate()
        .filter(|(_, m)| m.grouping.is_none())
    {
        if place.should_parent && !area && matches!(m.kind, ModKind::AreaCheck { .. }) {
            area = true;
        }
        if !do_check(cx, s, &s.mods, i, place) {
            return false;
        }
    }
    if area && place.should_parent && !place.parent_passed {
        cx.error.set(errors::NOT_STABLE_ENOUGH);
        return false;
    }
    true
}
