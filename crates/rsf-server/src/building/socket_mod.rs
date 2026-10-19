//! `Socket_Base.CheckSocketMods` and each `SocketMod.DoCheck` placement evaluates.

use rsf_physics::layers::mask;
use rsf_physics::{Vec3, Volume, v3};

use super::Cx;
use super::defs::{Bounds, Construction};
use super::errors::{self, Phrase};
use super::geom::{dot_degrees, mul, obb, obb_volume, rot};
use super::socket_def::{ModKind, Socket, SocketModDef};
use super::target::Placement;
use super::vis;
use crate::building::growable::Growable;

/// `Layers.Mask.Vehicle_Large`.
const VEHICLE_LARGE: i32 = 134_217_728;

/// `SocketMod.GetTranslatedErrorMessage` with the class's `ErrorPhrase` as fallback.
fn fail(cx: &Cx, m: &SocketModDef, fallback: Phrase) -> bool {
    match &m.failed_phrase {
        Some((t, e)) => cx.error.set_owned(t.clone(), e.clone()),
        None => cx.error.set(fallback),
    }
    false
}

/// The mod's world position for a placement: `place.position + place.rotation * worldPosition`.
fn at(m: &SocketModDef, p: &Placement) -> Vec3 {
    p.position + rot(p.rotation, m.position)
}

/// port: SocketMod_TerrainCheck.IsInTerrain (no tutorial islands, deep sea or terrain ignore
/// volumes; world colliders carry no monument/tag data, so a World hit counts as terrain).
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

fn not_ignored(cx: &Cx, place: &Placement, owner: u64) -> bool {
    vis::entity_of(cx.world, owner).is_none_or(|e| !place.should_ignore(e))
}

/// The prefab of a collider owner, for entity lists.
fn prefab_of(cx: &Cx, owner: u64) -> Option<u32> {
    let e = vis::entity_of(cx.world, owner)?;
    cx.world.get::<crate::entity::Networkable>(e).map(|n| n.prefab_id)
}

/// port: SocketMod.DoCheck and its overrides. `Other` (attraction, hot spot, road, boat
/// building…) passes: those mods sit on prefabs placement does not cover yet.
fn do_check(cx: &Cx, s: &Socket, mods: &[SocketModDef], i: usize, place: &mut Placement) -> bool {
    let m = &mods[i];
    match &m.kind {
        ModKind::TerrainCheck {
            wants_in_terrain, ..
        } => is_in_terrain(cx, at(m, place)) == *wants_in_terrain || fail(cx, m, errors::NOT_IN_TERRAIN),
        ModKind::Grouping => mods
            .iter()
            .enumerate()
            .filter(|(_, c)| c.grouping == Some(i))
            .any(|(j, _)| do_check(cx, s, mods, j, place)),
        ModKind::AngleCheck {
            world_normal,
            within_degrees,
            use_placement_normal,
        } => {
            let v = if *use_placement_normal { v3(0.0, 0.0, 1.0) } else { v3(0.0, 1.0, 0.0) };
            let a = dot_degrees(*world_normal, rot(place.rotation, v));
            let ok = if *use_placement_normal { a >= *within_degrees } else { a < *within_degrees };
            ok || fail(cx, m, errors::INVALID_ANGLE)
        }
        ModKind::SphereCheck {
            radius,
            layer_mask,
            wants_collide,
            require_monument,
            ignore_anti_large_vehicle_check,
            entity_whitelist,
        } => {
            let center = at(m, place);
            let mut hits: Vec<_> = vis::colliders(cx.phys, &Volume::Sphere { center, radius: *radius }, *layer_mask)
                .into_iter()
                .filter(|h| not_ignored(cx, place, h.owner))
                .collect();
            if *require_monument {
                hits.clear();
            }
            let mut ok = *wants_collide == !hits.is_empty();
            if !entity_whitelist.is_empty() {
                for h in &hits {
                    if let Some(p) = prefab_of(cx, h.owner) {
                        ok = entity_whitelist.contains(&p);
                    }
                }
            }
            if !ok {
                let e = if *layer_mask == mask::CONSTRUCTION || *layer_mask == 136_314_880 {
                    if *wants_collide { errors::MUST_PLACE_ON_CONSTRUCTION } else { errors::CANT_PLACE_ON_CONSTRUCTION }
                } else if !*wants_collide && *require_monument {
                    errors::CANT_PLACE_ON_MONUMENT
                } else {
                    errors::NOT_STABLE_ENOUGH
                };
                return fail(cx, m, e);
            }
            if !*ignore_anti_large_vehicle_check && *wants_collide && layer_mask & VEHICLE_LARGE == 0 {
                return !cx.game().check_sphere(place.position, 5.0, VEHICLE_LARGE)
                    || fail(cx, m, errors::INVALID_AREA_VEHICLE_LARGE);
            }
            true
        }
        ModKind::AreaCheck {
            center,
            extents,
            layer_mask,
            wants_inside,
            ignore_anti_large_vehicle_check,
        } => {
            let position = at(m, place);
            let rotation = mul(place.rotation, m.rotation);
            let b = obb(position, rotation, Bounds { center: *center, extents: *extents });
            let parent = (!place.parent_passed && place.should_parent && *wants_inside)
                .then_some(place.transform)
                .flatten();
            let hits: Vec<_> = vis::colliders(cx.phys, &obb_volume(&b), *layer_mask)
                .into_iter()
                .filter(|h| not_ignored(cx, place, h.owner))
                .collect();
            let found_parent = parent.is_some_and(|p| {
                hits.iter().any(|h| vis::entity_of(cx.world, h.owner) == Some(p))
            });
            place.parent_passed |= found_parent;
            if (!hits.is_empty()) != *wants_inside {
                let e = if *layer_mask == mask::CONSTRUCTION || *layer_mask == 136_314_880 {
                    if *wants_inside { errors::MUST_PLACE_ON_CONSTRUCTION } else { errors::CANT_PLACE_ON_CONSTRUCTION }
                } else {
                    errors::NOT_STABLE_ENOUGH
                };
                return fail(cx, m, e);
            }
            if !*ignore_anti_large_vehicle_check && *wants_inside && layer_mask & VEHICLE_LARGE == 0 {
                return !cx.game().check_sphere(place.position, 5.0, VEHICLE_LARGE)
                    || fail(cx, m, errors::INVALID_AREA_VEHICLE_LARGE);
            }
            true
        }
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
                let p = cx.world.get::<crate::entity::Networkable>(e).map(|n| n.prefab_id);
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
            let outside = super::rays::inside_mod_is_outside(cx, pos, mul(q, m.local_rotation), &super::rays::inside_lookup_dirs());
            let e = if *wants_inside { errors::WANTS_INSIDE } else { errors::WANTS_OUTSIDE };
            (!*wants_inside == outside) || fail(cx, m, e)
        }
        ModKind::Other(_) => true,
    }
}

/// port: Socket_Base.CheckSocketMods — every ungrouped mod (groupings check their children);
/// a parenting placement with an area check must have found its parent.
pub fn check_socket_mods(cx: &Cx, c: &Construction, si: usize, place: &mut Placement) -> bool {
    let s = &c.sockets[si];
    let mut area = false;
    for (i, m) in s.mods.iter().enumerate().filter(|(_, m)| m.grouping.is_none()) {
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
