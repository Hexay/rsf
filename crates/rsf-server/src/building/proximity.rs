//! `BuildingProximity.Check`: a new block may connect to the blocks around it through sockets,
//! or keep clear of their walls' proximity points. Socket connection is W3's
//! `stability::socket::can_connect`.

use bevy_ecs::prelude::Entity;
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
#[crate::probe::hit]
fn proximity(c1: &Construction, p1: Pose, c2: &Construction, p2: Pose) -> Proximity {
    let mut r = Proximity {
        hit: false,
        connection: false,
        line: (Vec3::ZERO, Vec3::ZERO),
        sqr: f32::MAX,
    };
    let connects = |filter: &dyn Fn(&SocketKind) -> bool| {
        c1.sockets
            .iter()
            .filter(|s| filter(&s.kind))
            .any(|s1| c2.sockets.iter().any(|s2| can_connect(s1, p1, s2, p2)))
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
    for s in c1.sockets.iter() {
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
            let sqr = crate::math::unity::sqr_magnitude(d);
            if sqr < r.sqr {
                r.hit = true;
                r.line = (a, b);
                r.sqr = sqr;
            }
        }
    }
    r
}

/// The connection rule of `BuildingProximity.Check`: a connected block's cupboard must authorise
/// the player, and connections may not join two cupboard buildings. `true`: blocked.
fn connection_blocked(
    cx: &Cx,
    c: &Construction,
    player: Entity,
    block: Entity,
    seen: &mut u32,
) -> bool {
    use crate::privilege::lookup::{building_id, dominating, privilege_can_build};
    let building = building_id(cx.world, block);
    let Some(tc) = dominating(cx.world, building) else {
        return false;
    };
    let authed = privilege_can_build(cx.world, tc, player);
    if !c.can_bypass_building_permission && !authed {
        // `.translated` assigned: a Phrase with no token.
        let e = super::errors::CANNOT_ATTACH_TO_UNAUTHORIZED.1;
        cx.error.set_owned(String::new(), e.to_owned());
        return true;
    }
    if *seen == 0 {
        *seen = building;
        return false;
    }
    if *seen != building {
        cx.error.set(if authed {
            super::errors::CANNOT_CONNECT_TWO_BUILDINGS
        } else {
            super::errors::CANNOT_ATTACH_TO_UNAUTHORIZED
        });
        return true;
    }
    false
}

/// port: BuildingProximity.Check — `true` (blocked, with the error set) when connecting to an
/// unauthorised or a second cupboard building, or too close to a neighbouring block it does not
/// connect to.
#[crate::probe::port(world = cx.world, ent = None, player = player)]
pub fn check(cx: &Cx, c: &Construction, player: Entity, position: Vec3, rotation: Quat) -> bool {
    let box_ = obb(position, rotation, c.bounds);
    let radius = super::geom::magnitude(box_.extents) + 2.0;
    let mine = Pose { position, rotation };
    let mut seen = 0;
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
        let a = proximity(c, mine, &other, pose);
        let b = proximity(&other, pose, c, mine);
        let line = if a.sqr <= b.sqr { a.line } else { b.line };
        if (a.connection || b.connection) && connection_blocked(cx, c, player, e, &mut seen) {
            return true;
        }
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
