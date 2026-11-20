//! Whether two sockets on two posed entities connect: `Socket_Base.IsCompatible`/`CanConnect` and
//! the overrides of `ConstructionSocket`, `StabilitySocket`, `NeighbourSocket`, `CornerSocket`.

use rsf_physics::vanilla::{Obb, rotate_managed};
use rsf_physics::{Quat, Vec3, v3};

use crate::building::socket_def::{Socket, SocketKind, socket_type};

const FORWARD: Vec3 = v3(0.0, 0.0, 1.0);

/// An entity's `transform.position` and `transform.rotation`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pose {
    pub position: Vec3,
    pub rotation: Quat,
}

/// port: ConstructionSocket.IsCompatible — `Socket_Base.IsCompatible` (one side male, one side
/// female, the same class) plus, for construction sockets, equal non-None socket and block types.
#[crate::probe::hit]
pub fn is_compatible(a: &Socket, b: &Socket) -> bool {
    if (!b.male && !a.male) || (!b.female && !a.female) || b.kind.type_tag() != a.kind.type_tag() {
        return false;
    }
    match (a.kind.construction(), b.kind.construction()) {
        (Some(ca), Some(cb)) => {
            ca.socket_type != socket_type::NONE
                && cb.socket_type != socket_type::NONE
                && ca.socket_type == cb.socket_type
                && ca.block_type == cb.block_type
        }
        _ => true,
    }
}

/// port: Socket_Base.CanConnect — dispatched on `a`'s class as the C# virtual is.
#[crate::probe::hit]
pub fn can_connect(a: &Socket, pa: Pose, b: &Socket, pb: Pose) -> bool {
    if !is_compatible(a, b) {
        return false;
    }
    match a.kind {
        SocketKind::Construction(_) => construction_can_connect(a, pa, b, pb),
        // TODO: ConstructionSocket_Elevator.CanConnect's CheckOBB clearance (physics-free here; DoPlacement's
        // CanConnectToEntity has it: building::socket)
        SocketKind::Elevator(_) => construction_can_connect(a, pa, b, pb),
        SocketKind::Stability { .. } | SocketKind::Neighbour => {
            select_bounds(a, pa).intersects(&select_bounds(b, pb))
        }
        SocketKind::Corner => {
            angle(world_forward(a, pa), world_forward(b, pb)) <= 2.0
                && select_bounds(a, pa).intersects(&select_bounds(b, pb))
        }
        _ => true,
    }
}

/// port: ConstructionSocket.CanConnect — pivots within 2 cm, forwards within 2° (either way round
/// for a socket that is both male and female).
#[crate::probe::hit]
fn construction_can_connect(a: &Socket, pa: Pose, b: &Socket, pb: Pose) -> bool {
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
fn world_forward(s: &Socket, p: Pose) -> Vec3 {
    p.rotation.rotate(rotate_managed(s.rotation, FORWARD))
}

/// port: Socket_Base.GetSelectBounds
#[crate::probe::hit]
pub fn select_bounds(s: &Socket, p: Pose) -> Obb {
    Obb::new(
        p.position + rotate_managed(p.rotation, s.position),
        Vec3::ONE,
        p.rotation.mul_native(s.rotation),
        s.select(),
    )
}

/// port: Vector3.Distance
#[crate::probe::hit]
pub(crate) fn distance(a: Vec3, b: Vec3) -> f32 {
    let d = a - b;
    ((d.x as f64 * d.x as f64 + d.y as f64 * d.y as f64 + d.z as f64 * d.z as f64).sqrt()) as f32
}

/// port: Vector3.Angle — degrees; 0 when either vector is (near) zero.
#[crate::probe::hit]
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
