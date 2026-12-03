//! `BaseMountable.IsSeatClipping` for every mountable but the siege guns (their own port:
//! `ballista::clipping`): a seat's own mount gate and a vehicle's seat choice.

use bevy_ecs::prelude::*;

use super::prefab;
use crate::entity::Networkable;
use crate::math::unity as u;
use crate::physics::Physics;
use crate::probe::{self, Site, V};
use crate::truth::vehicle::SeatClip;

#[path = "clip_vector.rs"]
mod vector;

/// `BaseMountable.GetClipCheckMask`.
const MOUNTABLE_MASK: i32 = 1_210_122_497;
/// `BaseVehicle.GetClipCheckMask`'s `checkVehicleClipping` bit (Vehicle Large).
const VEHICLE_LARGE: i32 = 0x2000;
/// `RidableHorse.GetClipCheckMask` drops the tree layer.
const TREE: i32 = 0x4000_0000;

fn clip(world: &World, e: Entity) -> Option<SeatClip> {
    prefab(world, e).and_then(|i| i.fields.vehicle.as_ref()).map(|v| v.clip)
}

/// port: BaseMountable.GetClipCheckMask (never flipped here,
/// `physics.treecollision` on) / RidableHorse.GetClipCheckMask
/// port: BaseVehicle.GetClipCheckMask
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

/// port: BaseVehicle.VehicleFixedUpdate's `clippingChecks == Always` part — a mounted vehicle's
/// bounds `CheckBox` (triggers hit), then `CheckSeatsForClipping`: a seat clipping the world
/// dismounts its rider (`SeatClippedWorld`); under replay pins the dismount is vanilla's, logged only.
#[crate::probe::hit]
pub fn vehicle_fixed_update(world: &mut World, e: Entity) {
    let Some(c) = clip(world, e).filter(|c| c.always) else { return };
    use crate::base::flags::{self, IN_USE, RESERVED12};
    // RidableHorse.VehicleFixedUpdate returns before its base on Reserved12
    if !flags::has(world, e, IN_USE) || (flags::has(world, e, RESERVED12) && prefab(world, e).is_some_and(|i| i.is("RidableHorse"))) {
        return;
    }
    let seats = super::seats_of(world, e);
    let player = |w: &World, s: Entity| super::mount::mounted_on(w, s).filter(|&p| !(c.players_only && crate::npc::is(w, p)));
    if c.players_only && !seats.iter().any(|&s| player(world, s).is_some()) {
        return;
    }
    let (Some(b), Some(phys)) = (prefab(world, e).and_then(|i| i.bounds), world.get_resource::<Physics>()) else { return };
    let (pos, rot) = crate::entity::bounds::world_frame(world, e);
    let filter = rsf_physics::QueryFilter::mask(clip_check_mask(world, e, &c)).with_triggers();
    if !phys.world.check_box(pos + rot.rotate(b.center), b.extents, rot, &filter) {
        return;
    }
    for s in seats {
        let Some(p) = player(world, s) else { continue };
        if is_seat_clipping(world, e, s) {
            tracing::debug!(target: "rsf_server::validate", "SeatClippedWorld: seat clipping [vehicle {e:?}]");
            if !super::pins::replaying(world) {
                super::dismount::dismount_player(world, p, s, None);
            }
        }
    }
}

/// The probe records both `BaseMountable.IsSeatClipping` overloads: the entry and, when reached
/// (`clippingAndVisChecks`, not `BaseVehicle`'s own overlap), the base 6-arg body inside it.
pub(super) fn probed(world: &World, this: Entity, mountable: Entity, base_body: bool, body: impl FnOnce() -> bool) -> bool {
    let site = |w: &World| site(w, this, mountable);
    let outer = probe::call(world, "BaseMountable.IsSeatClipping", site);
    let r = if base_body {
        let inner = probe::call(world, "BaseMountable.IsSeatClipping", site);
        probe::ret(inner, body())
    } else {
        body()
    };
    probe::ret(outer, r)
}

fn site(world: &World, this: Entity, mountable: Entity) -> Site {
    Site { ent: probe::ent(world, this), user: None, v: vec![("mountable", V::ent(world, mountable))] }
}

/// port: BaseMountable.IsSeatClipping(BaseMountable) past `clippingAndVisChecks` on a mountable
/// without `eyePositionOverride` (a car module's own mount): a NullReferenceException, recorded
/// without a result (clocks2-warp-s13: "RPC Error in RPC_WantsMount").
#[crate::probe::hit]
pub fn seat_clip_throws(world: &World, this: Entity, mountable: Entity) -> bool {
    let no_eye = prefab(world, mountable).and_then(|i| i.components.mount.as_ref()).and_then(|m| m.eye).is_none();
    let throws = no_eye && clip(world, this).is_some_and(|c| c.checks);
    if throws {
        probe::ret(probe::call(world, "BaseMountable.IsSeatClipping", |w| site(w, this, mountable)), V::Null);
    }
    throws
}

fn clipping(world: &World, this: Entity, mountable: Entity) -> bool {
    let (Some(c), Some(m)) = (clip(world, this), clip(world, mountable)) else { return false };
    let eye_local = prefab(world, mountable).and_then(|i| i.components.mount.as_ref()).and_then(|m| m.eye.map(|e| e.0));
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
    let is_vehicle = prefab(world, this).is_some_and(|i| i.is("BaseVehicle"));
    if !(is_vehicle && c.vehicle_clipping) {
        return seat_clipping_at(phys, c.head_only, start, radius, mask, seat, dir);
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
    let filter = rsf_physics::QueryFilter::mask(phys.game().handle_ignore_collision(start, mask));
    phys.world.overlap(&volume, &filter, &mut hits);
    hits.into_iter().any(|h| phys.world.describe(h).is_none_or(|(_, owner)| owner != own && owner != seat_id))
}

/// port: BaseMountable.IsSeatClipping(BaseMountable,Vector3,Single,Int32,Vector3,Vector3) — a sphere at
/// `start` (HeadOnly), else a capsule from `start` to 0.05 past the radius beyond the seat.
#[crate::probe::hit]
pub fn seat_clipping_at(phys: &Physics, head_only: bool, start: rsf_physics::Vec3, radius: f32, mask: i32, seat: rsf_physics::Vec3, dir: rsf_physics::Vec3) -> bool {
    if head_only {
        return phys.game().check_sphere(start, radius, mask);
    }
    phys.game().check_capsule(start, seat + dir * (radius + 0.05), radius, mask, None)
}
