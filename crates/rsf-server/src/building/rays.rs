//! Raycast-based placement tests: `ConstructionSocket.IsOutside`, `SocketMod_Inside.IsOutside`,
//! and the `OBB` box placement checks are built from (`vis` has the overlaps).

use rsf_physics::{Quat, QueryFilter, Vec3, v3};

use super::Cx;
use super::geom::{normalized, rot};

/// `Physics.Raycast(origin, dir, max, mask)`: the nearest hit's distance and layer.
pub fn raycast(cx: &Cx, origin: Vec3, dir: Vec3, max: f32, mask: i32) -> Option<rsf_physics::Hit> {
    cx.phys
        .world
        .raycast(origin, dir, max, &QueryFilter::mask(mask))
}

/// `Physics.Linecast(a, b, mask)`.
pub fn linecast(cx: &Cx, a: Vec3, b: Vec3, mask: i32) -> bool {
    let d = b - a;
    let len = super::geom::magnitude(d);
    len > 0.0 && raycast(cx, a, normalized(d), len, mask).is_some()
}

/// port: ConstructionSocket.IsOutside — any of four axes from 5 m away misses the
/// Construction layer before reaching the point.
#[crate::probe::hit]
pub fn construction_socket_is_outside(cx: &Cx, pos: Vec3, tr: Quat) -> bool {
    const DIRS: [Vec3; 4] = [
        v3(0.0, 1.0, 0.0),
        v3(1.0, 0.0, 0.0),
        v3(0.0, 0.0, 1.0),
        v3(0.0, 0.0, -1.0),
    ];
    let num = 5.0;
    DIRS.iter().any(|&d| {
        let v = tr.rotate(d);
        let origin = pos + v * num;
        raycast(
            cx,
            origin,
            -v,
            num - 0.5,
            rsf_physics::layers::mask::CONSTRUCTION,
        )
        .is_none()
    })
}

/// port: SocketMod_Inside.IsOutside(Vector3,Quaternion,Vector3[],int) (pos, rotation, dirs, layerMask 136380416) — outside unless
/// every ray hits and at least two of them hit the mask's layers.
#[crate::probe::hit]
pub fn inside_mod_is_outside(cx: &Cx, pos: Vec3, rotation: Quat, dirs: &[Vec3]) -> bool {
    const MASK: i32 = 136_380_416;
    let mut hits = 0;
    for &d in dirs {
        match raycast(cx, pos, rot(rotation, d), 19.5, MASK) {
            Some(h) if rsf_physics::layers::in_mask(MASK, h.layer) => hits += 1,
            Some(_) => {}
            None => return true,
        }
    }
    hits < 2
}

/// `SocketMod_Inside.outsideLookupDirs`.
pub fn inside_lookup_dirs() -> [Vec3; 8] {
    [
        normalized(v3(1.0, 1.0, 0.0)),
        v3(0.0, -1.0, 0.0),
        normalized(v3(0.0, 1.0, 1.0)),
        normalized(v3(-1.0, 1.0, 0.0)),
        v3(0.0, 0.0, 1.0),
        v3(0.0, 1.0, 0.0),
        normalized(v3(1.0, 0.0, 0.5)),
        normalized(v3(-1.0, 0.0, 0.5)),
    ]
}
