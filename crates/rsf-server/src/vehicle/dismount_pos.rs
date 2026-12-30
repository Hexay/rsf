//! Where a rider gets off: `BaseMountable.HasValidDismountPosition` / `GetDismountPosition` /
//! `ValidDismountPosition` and `BaseVehicle.GetDismountPosition`'s point order. Points and mount
//! anchors: components.json (`truth::vehicle_parts`); pose, style, flags: entities.json
//! (`truth::vehicle::Dismount`). Not ported: PlayerBoat's building-block check start and
//! `ignoreChildrenOfIgnoreEntity`.

use bevy_ecs::prelude::*;
use rsf_physics::math::unity::transform_point_native;
use rsf_physics::{Vec3 as PVec3, v3};

use crate::entity::Networkable;
use crate::entity::antihack::AntiHackConfig;
use crate::entity::bounds::world_frame;
use crate::entity::colliders::owner;
use crate::physics::Physics;
use crate::truth::vehicle::Dismount;

/// `ValidDismountPosition`'s clearance capsule mask.
const CLEARANCE_MASK: i32 = 1_537_286_401;
/// `DismountPlayer`: a point farther than this from the seat kills the rider.
pub const MAX_DISMOUNT_DISTANCE: f32 = 10.0;

fn fields(world: &World, e: Entity) -> Dismount {
    super::prefab(world, e).and_then(|i| i.fields.vehicle.as_ref()).map(|v| v.dismount).unwrap_or_default()
}

fn is(world: &World, e: Entity, class: &str) -> bool {
    super::prefab(world, e).is_some_and(|i| i.is(class))
}

/// port: BaseMountable.VehicleParent — none when `ignoreVehicleParent`, else the parent when it is
/// a `BaseVehicle`.
#[crate::probe::hit]
pub(super) fn mountable_vehicle_parent(world: &World, e: Entity) -> Option<Entity> {
    if ignores_vehicle_parent(world, e) {
        return None;
    }
    super::parent_of(world, e).filter(|&p| is(world, p, "BaseVehicle"))
}

/// `ignoreVehicleParent`
pub(super) fn ignores_vehicle_parent(world: &World, e: Entity) -> bool {
    fields(world, e).ignore_vehicle_parent
}

/// The mountable whose points decide for `seat`: `BaseMountable.GetDismountPosition` defers to its
/// `VehicleParent()` when that lists it among `allMountPoints` and does not leave them to its seats
/// (`childMountableHandleDismountPoints`); `BaseVehicle.GetDismountPosition` defers to its own
/// `VehicleParent()` (a module's car; none for a root).
fn points_owner(world: &World, seat: Entity) -> Entity {
    use super::base_vehicle::vehicle_parent;
    let mut at = seat;
    if !is(world, seat, "BaseVehicle") {
        match vehicle_parent(world, seat) {
            Some(v) if !fields(world, v).child_handles && is_vehicle_mount_point(world, v, seat) => at = v,
            _ => return seat,
        }
    }
    while let Some(v) = vehicle_parent(world, at) {
        at = v;
    }
    at
}

/// port: BaseVehicle.IsVehicleMountPoint — among `allMountPoints`: the seat's own vehicle lists
/// its prefab in `mountPoints`, and that vehicle is `vehicle` or one of its child vehicles' (car
/// modules', `childVehicles`) chain.
#[crate::probe::hit]
pub(super) fn is_vehicle_mount_point(world: &World, vehicle: Entity, seat: Entity) -> bool {
    let Some(mut owner) = super::parent_of(world, seat) else { return false };
    let (Some(v), Some(s)) = (super::prefab(world, owner), super::prefab(world, seat)) else {
        return false;
    };
    let path = s.path.to_lowercase();
    if !v.fields.vehicle.as_ref().is_some_and(|f| f.mount_points.iter().any(|m| m.prefab == path)) {
        return false;
    }
    while owner != vehicle {
        let Some(p) = super::parent_of(world, owner).filter(|_| is(world, owner, "BaseVehicleModule")) else { return false };
        owner = p;
    }
    true
}

/// `m`'s `dismountPositions` in world space, in prefab order. A gun's hang under its aimed node
/// chain (the mortar's under `mortarBaseRot`, its yaw node).
fn points(world: &World, m: Entity) -> Vec<PVec3> {
    use super::ballista::pose;
    if let Some(gun) = world.get::<super::ballista::Gun>(m).filter(|g| !g.def.nodes.dismounts.is_empty()) {
        return gun.def.nodes.dismounts.iter().map(|&n| pose::position(world, m, gun, n)).collect();
    }
    let (p, q) = world_frame(world, m);
    super::prefab(world, m)
        .and_then(|i| i.components.mount.as_ref())
        .map(|mp| mp.dismounts.iter().map(|&l| transform_point_native(q, p, v3(1.0, 1.0, 1.0), l)).collect())
        .unwrap_or_default()
}

/// port: BaseMountable.GetDismountCheckStart — the mount anchor plus `NoClipOffset`, then back
/// along and up the anchor by the mount pose.
#[crate::probe::hit]
fn dismount_check_start(world: &World, m: Entity) -> PVec3 {
    let f = fields(world, m);
    let mut r = super::mount::anchor_position(world, m) + rsf_antihack::noclip::noclip_offset();
    if f.back != 0.0 || f.up != 0.0 {
        let (_, q) = world_frame(world, m);
        let anchor = super::prefab(world, m).and_then(|i| i.components.mount.as_ref()?.anchor);
        let gun = world.get::<super::ballista::Gun>(m);
        let rot = match gun {
            Some(g) => super::ballista::pose::rotation(world, m, g, g.def.mount_anchor),
            None => anchor.map_or(q, |(_, a)| q.mul_native(a)),
        };
        r = r + (-rot.rotate(v3(0.0, 0.0, 1.0))) * f.back;
        r = r + rot.rotate(v3(0.0, 1.0, 0.0)) * f.up;
    }
    r
}

/// port: BaseMountable.ValidDismountPosition — a clear standing capsule, the point seen from the
/// mountable and seeing it, and (unless `legacyDismount`) no noclip from the check start.
/// BiofuelStirMount: no visibility test, its parent ignored, vehicles not skipped. Zipline,
/// Parachute and ragdolls turn their own colliders off for the test.
#[crate::probe::hit]
pub fn valid_dismount_position(world: &mut World, m: Entity, dis: PVec3) -> bool {
    failure(world, m, dis).is_none()
}

/// Which of `ValidDismountPosition`'s checks refuses `dis` (`None`: valid).
fn failure(world: &mut World, m: Entity, dis: PVec3) -> Option<&'static str> {
    let Some(me) = world.get::<Networkable>(m).map(|n| owner(n.id)) else { return Some("no entity") };
    let own_off = ["ZiplineMountable", "Parachute", "BaseRagdoll"].iter().any(|c| is(world, m, c));
    let up = v3(0.0, 1.0, 0.0);
    // A world without physics (unit fixtures) has nothing to block.
    let phys = world.get_resource::<Physics>().cloned()?;
    let game = phys.game();
    if game.check_capsule(dis + up * 0.5, dis + up * 1.3, 0.5, CLEARANCE_MASK, own_off.then_some(me)) {
        return Some("capsule");
    }
    let biofuel = is(world, m, "BiofuelStirMount");
    if !biofuel {
        let (_, q) = world_frame(world, m);
        if !crate::entity::guards::is_visible_and_can_see(world, m, dis + q.rotate(up) * 0.5) {
            return Some("visibility");
        }
        if fields(world, m).legacy {
            return None;
        }
    }
    let (ignore, skip_vehicles) = if biofuel {
        (super::parent_of(world, m).and_then(|p| world.get::<Networkable>(p)).map_or(0, |n| owner(n.id)), false)
    } else {
        // TODO(exact): a PlayerBoat's `IgnoreChildEntitiesForDismountClipChecks` (true): rsf-antihack's
        // dismount test has no child-entity ignore yet.
        let _ignore_children = super::mountable_port::dismount_ignores_children(world, m);
        (me, super::mountable_port::dismount_skips_vehicles(world, m))
    };
    let start = dismount_check_start(world, m);
    let cfg = world.get_resource_or_init::<AntiHackConfig>().0.clone();
    let env = crate::entity::antihack_env::ServerEnv::snapshot(world);
    let radius = rsf_antihack::PLAYER_RADIUS - cfg.noclip_margin_dismount;
    let end = dis + rsf_antihack::noclip::noclip_offset();
    rsf_antihack::dismount::test_no_clipping_ignoring(&game, &env, start, end, radius, cfg.noclip_backtracking, ignore, true, skip_vehicles)
        .map(|_| "noclip")
}

/// For a log line: the deciding mountable's prefab and each point (prefab order) with its verdict.
pub fn explain(world: &mut World, seat: Entity) -> String {
    let m = points_owner(world, seat);
    let name = super::prefab(world, m).map_or("?".to_owned(), |i| i.path.rsplit('/').next().unwrap_or("").to_owned());
    let verdicts: Vec<String> = points(world, m)
        .into_iter()
        .map(|p| {
            let why = failure(world, m, p);
            let blockers = if why == Some("capsule") { capsule_blockers(world, p) } else { String::new() };
            format!("({:.3},{:.3},{:.3}) {}{blockers}", p.x, p.y, p.z, why.unwrap_or("ok"))
        })
        .collect();
    format!("{name}: {}", verdicts.join("; "))
}

/// For [`explain`]: the clearance capsule's colliders as `[layer:owner …]` (terrain `t`).
fn capsule_blockers(world: &World, dis: PVec3) -> String {
    use rsf_physics::{ColliderRef, QueryFilter};
    let Some(phys) = world.get_resource::<Physics>().cloned() else { return String::new() };
    let game = phys.game();
    let up = v3(0.0, 1.0, 0.0);
    let volume = rsf_physics::Volume::Capsule { a: dis + up * 0.5, b: dis + up * 1.3, radius: 0.5 };
    let mut hits = Vec::new();
    game.world.overlap(&volume, &QueryFilter::mask(CLEARANCE_MASK), &mut hits);
    let names: Vec<String> = hits
        .into_iter()
        .map(|r| match r {
            ColliderRef::Terrain => "t".to_owned(),
            ColliderRef::Static(i) => game.world.static_collider(i).map_or(format!("s{i}"), |c| {
                let b = c.geom.aabb();
                format!("s{i}:{} {:?}..{:?}", c.layer, b.min, b.max)
            }),
            ColliderRef::Dynamic(h) => game.world.dynamic(h).map_or("d?".to_owned(), |c| format!("{}:{}", c.layer, c.owner)),
            ColliderRef::Water => "w".to_owned(),
            ColliderRef::Trigger(t) => format!("trigger {t:?}"),
        })
        .collect();
    format!(" [{}]", names.join(" "))
}

/// The first of the points that decide for `seat`, unchecked.
pub fn first_point(world: &World, seat: Entity) -> Option<PVec3> {
    points(world, points_owner(world, seat)).first().copied()
}

/// MotorRowboat's `stationaryDismounts` in world space — only while the boat moves at most
/// 4 m/s (its pinned track's velocity; a boat without one is at rest).
fn stationary_points(world: &World, m: Entity) -> Vec<PVec3> {
    if !is(world, m, "MotorRowboat") {
        return vec![];
    }
    let speed = super::base_vehicle::local_velocity_server(world, m).length();
    if speed > 4.0 {
        return vec![];
    }
    let (p, q) = world_frame(world, m);
    super::prefab(world, m)
        .and_then(|i| i.components.mount.as_ref())
        .map(|mp| mp.stationary.iter().map(|&l| p + q.rotate(l)).collect())
        .unwrap_or_default()
}

/// port: BaseMountable.HasValidDismountPosition (+ MotorRowboat's) — any valid point, a still
/// boat's stationary ones first, then prefab order.
#[crate::probe::hit]
pub fn has_valid_dismount_position(world: &mut World, seat: Entity) -> bool {
    let m = points_owner(world, seat);
    let mut all = stationary_points(world, m);
    all.extend(points(world, m));
    all.into_iter().any(|p| valid_dismount_position(world, m, p))
}

/// port: BaseMountable.GetDismountPosition — the points' owner's (a vehicle's: below), else the
/// first valid point; PooltableMountable falls back to its mount anchor. `None`: no valid point.
#[crate::probe::hit]
pub fn get_dismount_position(world: &mut World, seat: Entity, player: Entity) -> Option<PVec3> {
    let m = points_owner(world, seat);
    let at = world.get::<crate::entity::Transform>(player).map_or(PVec3::ZERO, |t| t.position.into());
    if is(world, m, "BaseVehicle") {
        return vehicle_dismount_position(world, m, at);
    }
    let hit = points(world, m).into_iter().find(|&p| valid_dismount_position(world, m, p));
    hit.or_else(|| is(world, seat, "PooltableMountable").then(|| super::mount::anchor_position(world, seat)))
}

/// port: BaseVehicle.GetDismountPosition (MotorRowboat's first: the valid stationary point nearest
/// the rider) — the first valid point, nearest the player's `TriggerPoint` first with
/// `dismountStyle` Closest. `points_owner` already walked up the vehicle parents.
#[crate::probe::hit]
fn vehicle_dismount_position(world: &mut World, m: Entity, at: PVec3) -> Option<PVec3> {
    let mut still: Vec<PVec3> = stationary_points(world, m).into_iter().filter(|&p| valid_dismount_position(world, m, p)).collect();
    still.sort_by(|a, b| crate::math::unity::sqr_magnitude(*a - at).total_cmp(&crate::math::unity::sqr_magnitude(*b - at)));
    if let Some(&p) = still.first() {
        return Some(p);
    }
    let mut pts = points(world, m);
    if fields(world, m).closest {
        let tp = at + rsf_antihack::noclip::noclip_offset();
        // Gotcha: .NET's List.Sort is unstable; equal distances may order differently there.
        pts.sort_by(|a, b| crate::math::unity::sqr_magnitude(*a - tp).total_cmp(&crate::math::unity::sqr_magnitude(*b - tp)));
    }
    pts.into_iter().find(|&p| valid_dismount_position(world, m, p))
}
