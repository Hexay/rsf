//! Whether two sockets on two posed entities connect: `Socket_Base.IsCompatible`/`CanConnect` and
//! the overrides of `ConstructionSocket`, `StabilitySocket`, `NeighbourSocket`, `CornerSocket`.

use rsf_physics::vanilla::{Obb, rotate_managed};
use rsf_physics::{Quat, Vec3, v3};

use super::defs::{SocketDef, SocketKind};

const FORWARD: Vec3 = v3(0.0, 0.0, 1.0);

/// An entity's `transform.position` and `transform.rotation`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pose {
    pub position: Vec3,
    pub rotation: Quat,
}

/// port: ConstructionSocket.IsCompatible — `Socket_Base.IsCompatible` (one side male, one side
/// female, the same class) plus, for construction sockets, equal non-None socket and block types.
pub fn is_compatible(a: &SocketDef, b: &SocketDef) -> bool {
    if (!b.male && !a.male) || (!b.female && !a.female) || b.type_name != a.type_name {
        return false;
    }
    match a.kind {
        SocketKind::Construction | SocketKind::Elevator => {
            a.socket_type != "None"
                && b.socket_type != "None"
                && a.socket_type == b.socket_type
                && a.block_type == b.block_type
        }
        _ => true,
    }
}

/// port: Socket_Base.CanConnect — dispatched on `a`'s class as the C# virtual is.
pub fn can_connect(a: &SocketDef, pa: Pose, b: &SocketDef, pb: Pose) -> bool {
    if !is_compatible(a, b) {
        return false;
    }
    match a.kind {
        SocketKind::Construction => construction_can_connect(a, pa, b, pb),
        // TODO: ConstructionSocket_Elevator's GamePhysics.CheckOBB clearance (elevators are not in M3).
        SocketKind::Elevator => construction_can_connect(a, pa, b, pb),
        SocketKind::Stability | SocketKind::Neighbour => {
            intersects(&select_bounds(a, pa), &select_bounds(b, pb))
        }
        SocketKind::Corner => {
            angle(world_forward(a, pa), world_forward(b, pb)) <= 2.0
                && intersects(&select_bounds(a, pa), &select_bounds(b, pb))
        }
        SocketKind::Other => true,
    }
}

/// port: ConstructionSocket.CanConnect — pivots within 2 cm, forwards within 2° (either way round
/// for a socket that is both male and female).
fn construction_can_connect(a: &SocketDef, pa: Pose, b: &SocketDef, pb: Pose) -> bool {
    let pivot_a = pa.position + pa.rotation.rotate(a.position);
    let pivot_b = pb.position + pb.rotation.rotate(b.position);
    if distance(pivot_a, pivot_b) > 0.02 {
        return false;
    }
    let (fa, fb) = (world_forward(a, pa), world_forward(b, pb));
    let mut deg = angle(fa, fb);
    if a.male && a.female {
        deg = deg.min(angle(-fa, fb));
    }
    if b.male && b.female {
        deg = deg.min(angle(fa, -fb));
    }
    deg <= 2.0
}

/// `matrix.MultiplyVector(worldRotation * Vector3.forward)` of `Matrix4x4.TRS(pose)`.
fn world_forward(s: &SocketDef, p: Pose) -> Vec3 {
    p.rotation.rotate(rotate_managed(s.rotation, FORWARD))
}

/// port: Socket_Base.GetSelectBounds
pub fn select_bounds(s: &SocketDef, p: Pose) -> Obb {
    Obb::new(
        p.position + rotate_managed(p.rotation, s.position),
        Vec3::ONE,
        p.rotation.mul_native(s.rotation),
        s.select,
    )
}

/// port: Vector3.Distance
fn distance(a: Vec3, b: Vec3) -> f32 {
    let d = a - b;
    ((d.x as f64 * d.x as f64 + d.y as f64 * d.y as f64 + d.z as f64 * d.z as f64).sqrt()) as f32
}

/// port: Vector3.Angle — degrees; 0 when either vector is (near) zero.
pub fn angle(from: Vec3, to: Vec3) -> f32 {
    let sq = |v: Vec3| {
        (v.x as f64 * v.x as f64 + v.y as f64 * v.y as f64 + v.z as f64 * v.z as f64) as f32
    };
    let num = ((sq(from) as f64 * sq(to) as f64).sqrt()) as f32;
    if num < 1e-15 {
        return 0.0;
    }
    let dot =
        from.x as f64 * to.x as f64 + from.y as f64 * to.y as f64 + from.z as f64 * to.z as f64;
    let cos = ((dot / num as f64) as f32).clamp(-1.0, 1.0);
    ((cos as f64).acos() as f32 as f64 * 57.29578f32 as f64) as f32
}

/// `Matrix4x4.Rotate(q)`, rows.
fn rotation_matrix(q: Quat) -> [[f64; 3]; 3] {
    let (x, y, z, w) = (q.x as f64, q.y as f64, q.z as f64, q.w as f64);
    let (x2, y2, z2) = (x * 2.0, y * 2.0, z * 2.0);
    let (xx, yy, zz) = (x * x2, y * y2, z * z2);
    let (xy, xz, yz) = (x * y2, x * z2, y * z2);
    let (wx, wy, wz) = (w * x2, w * y2, w * z2);
    [
        [1.0 - (yy + zz), xy - wz, xz + wy],
        [xy + wz, 1.0 - (xx + zz), yz - wx],
        [xz - wy, yz + wx, 1.0 - (xx + yy)],
    ]
}

/// port: OBB.Intersects(OBB) — the 15-axis separating test in `a`'s frame.
pub fn intersects(a: &Obb, b: &Obb) -> bool {
    let (ra, rb) = (rotation_matrix(a.rotation), rotation_matrix(b.rotation));
    let d = b.position - a.position;
    let d = [d.x as f64, d.y as f64, d.z as f64];
    let t: [f64; 3] = std::array::from_fn(|i| (0..3).map(|k| ra[k][i] * d[k]).sum());
    let m: [[f64; 3]; 3] =
        std::array::from_fn(|i| std::array::from_fn(|j| (0..3).map(|k| ra[k][i] * rb[k][j]).sum()));
    let am: [[f64; 3]; 3] =
        std::array::from_fn(|i| std::array::from_fn(|j| m[i][j].abs() + f32::from_bits(1) as f64));
    let ea = [a.extents.x as f64, a.extents.y as f64, a.extents.z as f64];
    let eb = [b.extents.x as f64, b.extents.y as f64, b.extents.z as f64];
    for i in 0..3 {
        let rb_i = eb[0] * am[i][0] + eb[1] * am[i][1] + eb[2] * am[i][2];
        if t[i].abs() > ea[i] + rb_i {
            return false;
        }
    }
    for j in 0..3 {
        let proj = t[0] * m[0][j] + t[1] * m[1][j] + t[2] * m[2][j];
        let ra_j = ea[0] * am[0][j] + ea[1] * am[1][j] + ea[2] * am[2][j];
        if proj.abs() > ra_j + eb[j] {
            return false;
        }
    }
    for i in 0..3 {
        let (i1, i2) = ((i + 1) % 3, (i + 2) % 3);
        for j in 0..3 {
            let (j1, j2) = ((j + 1) % 3, (j + 2) % 3);
            let proj = t[i2] * m[i1][j] - t[i1] * m[i2][j];
            let r =
                ea[i1] * am[i2][j] + ea[i2] * am[i1][j] + eb[j1] * am[i][j2] + eb[j2] * am[i][j1];
            if proj.abs() > r {
                return false;
            }
        }
    }
    true
}
