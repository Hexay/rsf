//! `BuildingProximity.Check`: a new block may connect to the blocks around it through sockets,
//! or keep clear of their walls' proximity points. Socket connection is W3's
//! `stability::socket::can_connect` over the shared socket index.

use rsf_physics::{Quat, Vec3};

use super::Cx;
use super::block::Block;
use super::defs::Construction;
use super::geom::{obb, rot};
use super::socket_def::{SocketKind, socket_type};
use super::vis;
use crate::stability::socket::{Pose, can_connect};

#[derive(Debug, Clone, Copy)]
struct Proximity {
    hit: bool,
    connection: bool,
    line: (Vec3, Vec3),
    sqr: f32,
}

/// port: BuildingProximity.GetProximity
fn proximity(cx: &Cx, c1: &Construction, p1: Pose, c2: &Construction, p2: Pose) -> Proximity {
    let mut r = Proximity {
        hit: false,
        connection: false,
        line: (Vec3::ZERO, Vec3::ZERO),
        sqr: f32::MAX,
    };
    let (Some(b1), Some(b2)) = (cx.blocks.get(c1.prefab_id), cx.blocks.get(c2.prefab_id)) else {
        return r;
    };
    let connects = |filter: &dyn Fn(&SocketKind) -> bool| {
        c1.sockets
            .iter()
            .enumerate()
            .filter(|(_, s)| filter(&s.kind))
            .any(|(i, _)| {
                b2.sockets.iter().any(|s2| {
                    b1.sockets
                        .get(i)
                        .is_some_and(|s1| can_connect(s1, p1, s2, p2))
                })
            })
    };
    if connects(&|k| k.construction().is_some()) {
        r.connection = true;
        return r;
    }
    if connects(&|k| matches!(k, SocketKind::Neighbour | SocketKind::Stability { .. })) {
        r.connection = true;
        return r;
    }
    if c1.proximities.is_empty() {
        return r;
    }
    for s in &c1.sockets {
        if s.kind
            .construction()
            .is_none_or(|d| d.socket_type != socket_type::WALL)
        {
            continue;
        }
        let a = p1.position + rot(p1.rotation, s.position);
        for &q in &c2.proximities {
            let b = p2.position + rot(p2.rotation, q);
            let d = b - a;
            let sqr = d.length_squared();
            if sqr < r.sqr {
                r.hit = true;
                r.line = (a, b);
                r.sqr = sqr;
            }
        }
    }
    r
}

/// port: BuildingProximity.Check — `true` (blocked, with the error set) when too close to a
/// neighbouring block it does not connect to. Building privileges (M4) are not consulted.
pub fn check(cx: &Cx, c: &Construction, position: Vec3, rotation: Quat) -> bool {
    let box_ = obb(position, rotation, c.bounds);
    let radius = super::geom::magnitude(box_.extents) + 2.0;
    let mine = Pose { position, rotation };
    for e in vis::entities(
        cx.world,
        cx.phys,
        box_.position,
        radius,
        rsf_physics::layers::mask::CONSTRUCTION,
    ) {
        if cx.world.get::<Block>(e).is_none() {
            continue;
        }
        let (Some(other), Some(pose)) = (
            cx.world
                .get::<super::Placed>(e)
                .map(|p| p.construction.clone()),
            crate::stability::links::pose(cx.world, e),
        ) else {
            continue;
        };
        let a = proximity(cx, c, mine, &other, pose);
        let b = proximity(cx, &other, pose, c, mine);
        let line = if a.sqr <= b.sqr { a.line } else { b.line };
        if a.hit || b.hit {
            let v = line.1 - line.0;
            let flat = (v.x * v.x + v.z * v.z).sqrt();
            if v.y.abs() <= 1.49 && flat <= 1.49 {
                // A formatted string converts to a Phrase with no token.
                cx.error.set_owned(
                    String::new(),
                    super::errors::TOO_CLOSE_TO.1.replace("{0}", &other.name),
                );
                return true;
            }
        }
    }
    false
}
