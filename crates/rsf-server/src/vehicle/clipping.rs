//! `BaseMountable.IsSeatClipping` for every mountable but the siege guns (their own port:
//! `ballista::clipping`): a seat's own mount gate and a vehicle's seat choice.

use bevy_ecs::prelude::*;

use super::prefab;
use crate::entity::Networkable;
use crate::math::unity as u;
use crate::physics::Physics;
use crate::probe::{self, Site, V};
use crate::truth::vehicle::SeatClip;

/// `BaseMountable.GetClipCheckMask`.
const MOUNTABLE_MASK: i32 = 1_210_122_497;
/// `BaseVehicle.GetClipCheckMask`'s `checkVehicleClipping` bit (Vehicle Large).
const VEHICLE_LARGE: i32 = 0x2000;
/// `RidableHorse.GetClipCheckMask` drops the tree layer.
const TREE: i32 = 0x4000_0000;

fn clip(world: &World, e: Entity) -> Option<SeatClip> {
    prefab(world, e).and_then(|i| i.fields.vehicle.as_ref()).map(|v| v.clip)
}

/// port: BaseMountable.GetClipCheckMask / BaseVehicle.GetClipCheckMask (never flipped here,
/// `physics.treecollision` on) / RidableHorse.GetClipCheckMask
#[crate::probe::hit]
fn clip_check_mask(world: &World, this: Entity, c: &SeatClip) -> i32 {
    let Some(info) = prefab(world, this) else { return MOUNTABLE_MASK };
    if !info.is("BaseVehicle") {
        return MOUNTABLE_MASK;
    }
    let mask = if c.vehicle_clipping { MOUNTABLE_MASK | VEHICLE_LARGE } else { MOUNTABLE_MASK };
    if info.is("RidableHorse") { mask & !TREE } else { mask }
}

/// port: BaseMountable.IsSeatClipping(BaseMountable) — `this`'s check (a seat's own, or its
/// vehicle's for one of its mount points) on `mountable`'s eye-to-seat line.
#[crate::probe::hit]
pub fn is_seat_clipping(world: &World, this: Entity, mountable: Entity) -> bool {
    let base_body = clip(world, this).is_some_and(|c| {
        c.checks && !(c.vehicle_clipping && prefab(world, this).is_some_and(|i| i.is("BaseVehicle")))
    });
    probed(world, this, mountable, base_body, || clipping(world, this, mountable))
}

/// The probe records both `BaseMountable.IsSeatClipping` overloads: the entry and, when reached
/// (`clippingAndVisChecks`, not `BaseVehicle`'s own overlap), the base 6-arg body inside it.
pub(super) fn probed(world: &World, this: Entity, mountable: Entity, base_body: bool, body: impl FnOnce() -> bool) -> bool {
    let site = |w: &World| Site { ent: probe::ent(w, this), user: None, v: vec![("mountable", V::ent(w, mountable))] };
    let outer = probe::call(world, "BaseMountable.IsSeatClipping", site);
    let r = if base_body {
        let inner = probe::call(world, "BaseMountable.IsSeatClipping", site);
        probe::ret(inner, body())
    } else {
        body()
    };
    probe::ret(outer, r)
}

fn clipping(world: &World, this: Entity, mountable: Entity) -> bool {
    let (Some(c), Some(m)) = (clip(world, this), clip(world, mountable)) else { return false };
    let eye_local = prefab(world, mountable).and_then(|i| i.components.mount.as_ref()).and_then(|m| m.eye);
    let (true, Some(eye_local), Some(phys)) = (c.checks, eye_local, world.get_resource::<Physics>()) else {
        return false;
    };
    let (seat, rot) = crate::entity::bounds::world_frame(world, mountable);
    let eye = seat + rot.rotate(eye_local);
    let dir = u::normalized_v(eye - seat);
    let radius = c.radius_for(&m);
    let start = eye - dir * (radius - 0.2);
    let end = seat + dir * (radius + 0.05);
    let mask = clip_check_mask(world, this, &c);
    let game = phys.game();
    let is_vehicle = prefab(world, this).is_some_and(|i| i.is("BaseVehicle"));
    if !(is_vehicle && c.vehicle_clipping) {
        return if c.head_only {
            game.check_sphere(start, radius, mask)
        } else {
            game.check_capsule(start, end, radius, mask, None)
        };
    }
    // port: BaseVehicle.IsSeatClipping — any collider but the vehicle's and the seat's own.
    if mountable == this {
        return false;
    }
    let id = |e: Entity| world.get::<Networkable>(e).map_or(u64::MAX, |n| n.id.0);
    let (own, seat_id) = (id(this), id(mountable));
    let volume = if c.head_only {
        rsf_physics::Volume::Sphere { center: start, radius }
    } else {
        rsf_physics::Volume::Capsule { a: start, b: end, radius }
    };
    let mut hits = Vec::new();
    let filter = rsf_physics::QueryFilter::mask(game.handle_ignore_collision(start, mask));
    phys.world.overlap(&volume, &filter, &mut hits);
    hits.into_iter().any(|h| phys.world.describe(h).is_none_or(|(_, owner)| owner != own && owner != seat_id))
}
