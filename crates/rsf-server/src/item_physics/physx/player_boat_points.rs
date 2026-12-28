//! `PlayerBoat.CalculateBuoyancy`: a boat's own buoyancy and plane fit points, set out over its size as `Init` finds
//! it standing.

use rsf_physics::{Quat, Vec3, v3};
use rsf_unity::arr::{V3, arr};
use rsf_unity::unity::transform::{Local, inverse_transform_point, local, world_position};

use super::buoyancy_defs::Def;

/// Where the nine `BuoyancyPoint`s stand, in the prefab's `points` order (FC FR FL MC MR ML BC BR BL).
fn point_locations(at: Vec3, q: Quat, size: Vec3) -> [Vec3; 9] {
    let forward = rsf_physics::vanilla::rotate_managed(q, v3(0.0, 0.0, 1.0));
    let right = rsf_physics::vanilla::rotate_managed(q, v3(1.0, 0.0, 0.0));
    let (x, z) = (size.x / 2.0, size.z / 2.0);
    let (ahead, back) = (at + forward * z, at + (-forward) * z);
    let row = |mid: Vec3| [mid, mid + right * x, mid + (-right) * x];
    let [a, b, c] = [row(ahead), row(at), row(back)];
    [a[0], a[1], a[2], b[0], b[1], b[2], c[0], c[1], c[2]]
}

/// `Transform.position = to` of a point under its unturned holder (`Buoyancy`, `Server`), and that read back in the
/// root's space (`SavePointData`).
fn placed(root: Local, to: Vec3) -> (Vec3, Vec3) {
    let holder = local(Vec3::ZERO, Quat::IDENTITY);
    let own = inverse_transform_point(&[root, holder], to);
    let stands = world_position(&[root, holder, local(own, Quat::IDENTITY)]);
    (own, inverse_transform_point(&[root], stands))
}

/// port: PlayerBoat.CalculateBuoyancy — `prefab`'s Buoyancy with this boat's points, and its `planeFitPoints`' local
/// positions; the root at `at`, `q`.
#[crate::probe::hit]
pub(super) fn calculate_buoyancy(prefab: &Def, at: Vec3, q: Quat, size: Vec3) -> (Def, [V3; 3]) {
    let mut def = prefab.clone();
    def.scale_force_with_mass = true;
    let root = local(at, q);
    let locations = point_locations(at, q, size);
    if def.points.len() == locations.len() {
        for (point, to) in def.points.iter_mut().zip(locations) {
            (point.local, point.root_to_point) = placed(root, to);
        }
    }
    let [ahead, _, _, _, _, _, _, back_right, back_left] = locations;
    (def, [ahead, back_right, back_left].map(|to| arr(placed(root, to).0)))
}
