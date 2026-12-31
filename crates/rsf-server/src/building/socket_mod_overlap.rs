//! The overlap-based socket mods (`SocketMod_SphereCheck`, `SocketMod_AreaCheck`) and the
//! helpers every `DoCheck` shares.

use rsf_physics::layers::mask;
use rsf_physics::{Vec3, Volume};

use super::Cx;
use super::blocked_by::blocked_by_error;
use super::defs::Bounds;
use super::errors::{self, Phrase};
use super::geom::{mul, obb, obb_volume, rot};
use super::socket_def::SocketModDef;
use super::target::Placement;
use super::vis;
use super::volume::DeployHit;

/// `Layers.Mask.Vehicle_Large`.
const VEHICLE_LARGE: i32 = 134_217_728;

/// `SocketMod.GetTranslatedErrorMessage` with the class's `ErrorPhrase` as fallback.
pub fn fail(cx: &Cx, m: &SocketModDef, fallback: Phrase) -> bool {
    match &m.failed_phrase {
        Some((t, e)) => cx.error.set_owned(t.clone(), e.clone()),
        None => cx.error.set(fallback),
    }
    false
}

/// The mod's world position for a placement: `place.position + place.rotation * worldPosition`.
pub fn at(m: &SocketModDef, p: &Placement) -> Vec3 {
    p.position + rot(p.rotation, m.position)
}

fn not_ignored(cx: &Cx, place: &Placement, owner: u64) -> bool {
    vis::entity_of(cx.world, owner).is_none_or(|e| !place.should_ignore(e))
}

fn prefab_of(cx: &Cx, owner: u64) -> Option<u32> {
    let e = vis::entity_of(cx.world, owner)?;
    cx.world
        .get::<crate::entity::Networkable>(e)
        .map(|n| n.prefab_id)
}

/// The construction-mask error both checks pick, if the mask is one of them.
fn construction_error(layer_mask: i32, wants: bool) -> Option<Phrase> {
    (layer_mask == mask::CONSTRUCTION || layer_mask == 136_314_880).then_some(if wants {
        errors::MUST_PLACE_ON_CONSTRUCTION
    } else {
        errors::CANT_PLACE_ON_CONSTRUCTION
    })
}

/// The anti-large-vehicle tail: no Vehicle_Large collider or trigger within 5 m of the placement.
fn large_vehicle_ok(cx: &Cx, m: &SocketModDef, place: &Placement, applies: bool) -> bool {
    !applies
        || !cx.game().check_sphere_global(place.position, 5.0, VEHICLE_LARGE)
        || fail(cx, m, errors::INVALID_AREA_VEHICLE_LARGE)
}

/// port: SocketMod_SphereCheck.DoCheck (no monument data: `requireMonument` finds none).
#[allow(clippy::too_many_arguments)]
#[crate::probe::hit]
pub fn sphere_check(
    cx: &Cx,
    m: &SocketModDef,
    place: &Placement,
    radius: f32,
    layer_mask: i32,
    wants_collide: bool,
    require_monument: bool,
    ignore_large_vehicle: bool,
    whitelist: &[u32],
) -> bool {
    let center = at(m, place);
    // TODO(exact): this overlap and area_check's hit triggers in vanilla (Collide, UseGlobal)
    let mut hits: Vec<_> = vis::colliders(cx.phys, &Volume::Sphere { center, radius }, layer_mask)
        .into_iter()
        .filter(|h| not_ignored(cx, place, h.owner))
        .collect();
    if require_monument {
        hits.clear();
    }
    let mut ok = wants_collide == !hits.is_empty();
    if !whitelist.is_empty() {
        for h in &hits {
            if let Some(p) = prefab_of(cx, h.owner) {
                ok = whitelist.contains(&p);
            }
        }
    }
    if !ok {
        let owners: Vec<_> = hits
            .iter()
            .map(|h| {
                let c = match h.collider {
                    rsf_physics::ColliderRef::Static(i) => cx.phys.world.static_collider(i).map(|c| c.geom.aabb()),
                    _ => None,
                };
                (h.owner, h.layer, c)
            })
            .collect();
        tracing::debug!(target: "rsf_server::building", "SphereCheck r {radius} mask {layer_mask:#x} at {center:?} failed: {owners:?}");
        if let Some(e) = construction_error(layer_mask, wants_collide) {
            return fail(cx, m, e);
        }
        if !wants_collide && require_monument {
            return fail(cx, m, errors::CANT_PLACE_ON_MONUMENT);
        }
        // the first named one, in our overlap order
        let named = hits.into_iter().filter(|_| !wants_collide).find_map(|h| blocked_by_error(cx, &DeployHit::Collider(h)));
        fail(cx, m, errors::NOT_STABLE_ENOUGH);
        if let Some(text) = named.filter(|n| !n.is_empty() && m.failed_phrase.is_none()) {
            cx.error.set_owned(String::new(), text);
        }
        return false;
    }
    let applies = !ignore_large_vehicle && wants_collide && layer_mask & VEHICLE_LARGE == 0;
    large_vehicle_ok(cx, m, place, applies)
}

/// port: SocketMod_AreaCheck.DoCheck(ref Placement) — an OBB overlap; a parenting placement
/// records finding its parent.
#[crate::probe::hit]
pub fn area_check(
    cx: &Cx,
    m: &SocketModDef,
    place: &mut Placement,
    bounds: Bounds,
    layer_mask: i32,
    wants_inside: bool,
    ignore_large_vehicle: bool,
) -> bool {
    let b = obb(at(m, place), mul(place.rotation, m.rotation), bounds);
    let parent = (!place.parent_passed && place.should_parent && wants_inside)
        .then_some(place.transform)
        .flatten();
    let hits: Vec<_> = vis::colliders(cx.phys, &obb_volume(&b), layer_mask)
        .into_iter()
        .filter(|h| not_ignored(cx, place, h.owner))
        .collect();
    place.parent_passed |= parent.is_some_and(|p| {
        hits.iter()
            .any(|h| vis::entity_of(cx.world, h.owner) == Some(p))
    });
    if (!hits.is_empty()) != wants_inside {
        let owners: Vec<_> = hits.iter().map(|h| (h.owner, h.layer)).collect();
        tracing::debug!(target: "rsf_server::building", "AreaCheck inside {wants_inside} mask {layer_mask:#x} {b:?} of {:?} {:?} failed: {owners:?}", place.position, place.rotation);
        let e = construction_error(layer_mask, wants_inside).unwrap_or(errors::NOT_STABLE_ENOUGH);
        return fail(cx, m, e);
    }
    let applies = !ignore_large_vehicle && wants_inside && layer_mask & VEHICLE_LARGE == 0;
    large_vehicle_ok(cx, m, place, applies)
}
