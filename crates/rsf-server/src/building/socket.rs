//! Male sockets of the construction being placed: `TestTarget` (can it attach to what the player
//! aims at) and `DoPlacement` (the pose it puts the construction in), per `Socket_Base` subclass.
//! Compatibility of two sockets is W3's `stability::socket::is_compatible`.

use bevy_ecs::entity::Entity;
use rsf_physics::{Quat, Vec3, v3};

use super::Cx;
use super::defs::Construction;
use super::geom::{
    angle, dot_degrees, euler, euler_angles, inverse, lerp, look_rotation, mul, normalized, rot,
    xz3d,
};
use super::socket_def::{ConstructionSocketDef, FreeDef, Socket, SocketKind, socket_type};
use super::socket_mod::check_socket_mods;
use super::target::{Placement, Target};

const UP: Vec3 = v3(0.0, 1.0, 0.0);

/// `IsCompatible(target.socket)` of socket `si` of `c` against the target's socket.
fn compatible(c: &Construction, si: usize, target: &Target) -> bool {
    target
        .socket
        .as_ref()
        .is_some_and(|(_, ts)| crate::stability::socket::is_compatible(&c.sockets[si], ts))
}

/// port: Socket_Base.TestTarget and its overrides.
#[crate::probe::hit]
pub fn test_target(c: &Construction, si: usize, target: &Target) -> bool {
    let s = &c.sockets[si];
    match &s.kind {
        SocketKind::Terrain { .. } | SocketKind::Free(_) | SocketKind::FreeSnappable(_) | SocketKind::BoatBuildingNetting { .. } => {
            target.on_terrain
        }
        SocketKind::Construction(_) | SocketKind::Elevator(_) => {
            target.socket.is_some() && compatible(c, si, target)
        }
        SocketKind::Specific {
            target_socket_name,
            block_placement_on_child_entities,
            ..
        } => {
            let Some((_, ts)) = target.socket.as_ref() else {
                return false;
            };
            let SocketKind::SpecificFemale {
                allowed_male_sockets,
                ..
            } = &ts.kind
            else {
                return false;
            };
            // TODO: blockPlacementOnChildEntities' parent/boat checks (no parented entities yet).
            let _ = block_placement_on_child_entities;
            allowed_male_sockets.iter().any(|n| n == target_socket_name)
        }
        SocketKind::SpecificFemale { .. } => target.socket.is_some(),
        SocketKind::Stability { .. }
        | SocketKind::Neighbour
        | SocketKind::Corner => false,
    }
}

/// port: Socket_Base.DoPlacement — face the target normal, then the player's rotation.
#[crate::probe::hit]
fn base_placement(s: &Socket, target: &Target) -> Placement {
    let q = mul(look_rotation(target.normal, UP), euler(target.rotation));
    let mut p = Placement::new(target);
    p.rotation = q;
    p.position = target.position - rot(q, s.position);
    p
}

/// port: Socket_Terrain.DoPlacement — along the flattened aim, the socket's yaw kept.
#[crate::probe::hit]
fn terrain_placement(s: &Socket, align_to_normal: bool, target: &Target) -> Placement {
    let yaw = euler_angles(s.rotation).y;
    let dir = normalized(xz3d(target.ray_dir));
    let up = if align_to_normal { target.normal } else { UP };
    let q = mul(
        mul(look_rotation(dir, up), euler(v3(0.0, yaw, 0.0))),
        euler(target.rotation),
    );
    let mut p = Placement::new(target);
    p.rotation = q;
    p.position = target.position - rot(q, s.position);
    p
}

/// port: Socket_Free.DoPlacement
#[crate::probe::hit]
fn free_placement(cx: &Cx, s: &Socket, f: &FreeDef, target: &Target) -> Placement {
    let q = if let Some(snapped) = super::socket_snap::rotation(cx, f, target) {
        snapped
    } else if f.use_target_normal {
        let normal = target.normal;
        let mut up = f.ideal_placement_normal;
        if f.blend_aim_angle || target.normal.y.abs() > 0.98 {
            let aim = normalized(target.position - target.ray_origin);
            up = lerp(aim, f.ideal_placement_normal, rsf_physics::vanilla::dot_managed(aim, normal).abs());
        }
        mul(
            mul(look_rotation(normal, up), inverse(s.rotation)),
            euler(target.rotation),
        )
    } else {
        let mut aim = normalized(target.position - target.ray_origin);
        aim.y = 0.0;
        mul(
            look_rotation(aim, f.ideal_placement_normal),
            euler(target.rotation),
        )
    };
    let mut p = Placement::new(target);
    p.rotation = q;
    p.position = target.position - rot(q, s.position);
    p
}

/// `ConstructionSocket.ShouldInheritFemaleSocketRotation`.
fn inherits_female_rotation(t: i32) -> bool {
    matches!(
        t,
        socket_type::WALL_FRAME
            | socket_type::DOORWAY
            | socket_type::FLOOR_FRAME_TRIANGLE
            | socket_type::FLOOR_FRAME
            | socket_type::WINDOW
            | socket_type::SHUTTERS
    )
}

/// port: ConstructionSocket.TestRestrictedAngles
#[crate::probe::hit]
fn restricted_angles_ok(d: &ConstructionSocketDef, suggested: Quat, target: &Target) -> bool {
    if !d.restrict_placement_angle {
        return true;
    }
    let q = mul(euler(v3(0.0, d.face_angle, 0.0)), suggested);
    let a = dot_degrees(xz3d(target.ray_dir), rot(q, v3(0.0, 0.0, 1.0)));
    a <= d.angle_allowed * 0.5 && a >= d.angle_allowed * -0.5
}

/// port: ConstructionSocket_Elevator.CanConnectToEntity — not onto a floor at `MaxFloor`, nor
/// where a 2 × 0.5 × 2 box at the female socket hits Construction.
#[crate::probe::hit]
fn elevator_can_connect_to_entity(cx: &Cx, d: &ConstructionSocketDef, te: Entity, at: Vec3, rot: Quat) -> bool {
    if crate::deployable::ctx::is(cx.world, te, "Elevator") && crate::deployable::elevator::floor(cx.world, te) >= d.max_floor {
        return false;
    }
    let filter = rsf_physics::QueryFilter::mask(rsf_physics::layers::mask::CONSTRUCTION);
    !cx.phys.world.check_box(at, v3(1.0, 0.25, 1.0), rot, &filter)
}

/// port: ConstructionSocket.DoPlacement
#[crate::probe::hit]
fn construction_placement(
    cx: &Cx,
    c: &Construction,
    si: usize,
    d: &ConstructionSocketDef,
    target: &Target,
) -> Placement {
    let s = &c.sockets[si];
    let (Some(at), Some(female_rot), Some(te)) = (
        target.world_position(),
        target.world_rotation(true),
        target.entity.as_ref(),
    ) else {
        return Placement::none();
    };
    if matches!(s.kind, SocketKind::Elevator(_)) && !elevator_can_connect_to_entity(cx, d, te.entity, at, female_rot) {
        return Placement::none();
    }
    let target_def = target
        .socket
        .as_ref()
        .and_then(|(_, ts)| ts.kind.construction());
    if target_def.is_some() && !compatible(c, si, target) {
        return Placement::none();
    }
    if d.wants_inside {
        let probe = te.position + s.local_position + rot(te.rotation, v3(1.0, 0.0, 0.0)) * 0.2;
        if super::rays::construction_socket_is_outside(cx, probe, te.rotation) {
            cx.error.set(super::errors::WANTS_INSIDE);
            return Placement::none();
        }
    }
    let restricts = target_def.is_some_and(|t| t.restrict_placement_rotation);
    if d.rotation_degrees > 0 && !restricts {
        let step = d.rotation_degrees as usize;
        let (mut best, mut best_i) = (f32::MAX, 0.0f32);
        for i in (0..360).step_by(step) {
            let q = euler(v3(0.0, (d.rotation_offset + i) as f32, 0.0));
            let a = angle(target.ray_dir, rot(mul(q, female_rot), UP));
            if a < best {
                best = a;
                best_i = i as f32;
            }
        }
        let base = mul(female_rot, inverse(s.rotation));
        let player = euler(target.rotation);
        for j in (0..360).step_by(step) {
            let yaw = euler(v3(0.0, (d.rotation_offset + j) as f32 + best_i, 0.0));
            let q = mul(mul(player, yaw), base);
            let mut p = Placement::new(target);
            p.position = at - rot(q, s.position);
            p.rotation = q;
            if check_socket_mods(cx, c, si, &mut p) {
                return p;
            }
        }
    }
    let mut q = mul(female_rot, inverse(s.rotation));
    if inherits_female_rotation(d.socket_type) {
        q = mul(q, euler(target.rotation));
    }
    let mut p = Placement::new(target);
    p.position = at - rot(q, s.position);
    p.rotation = q;
    if !restricted_angles_ok(d, female_rot, target) {
        return Placement::none();
    }
    p
}

/// port: Socket_Specific.DoPlacement (female bones are the entity transform: no skeletons yet).
#[crate::probe::hit]
fn specific_placement(
    cx: &Cx,
    s: &Socket,
    use_female_rotation: bool,
    can_rotate: bool,
    target: &Target,
) -> Placement {
    let (Some(te), Some((_, ts))) = (target.entity.as_ref(), target.socket.as_ref()) else {
        return Placement::none();
    };
    let mut female = ts.rotation;
    if ts.male && ts.female {
        female = mul(ts.rotation, euler(v3(180.0, 0.0, 180.0)));
    }
    let at = super::geom::trs_point(te.position, te.rotation, ts.local_position);
    let q2 = if use_female_rotation {
        mul(te.rotation, female)
    } else {
        let eyes = crate::entity::bounds::eyes_position(cx.world, target.player);
        let flat = |v: Vec3| v3(v.x, 0.0, v.z);
        mul(look_rotation(normalized(flat(at) - flat(eyes)), UP), female)
    };
    let mut q = mul(q2, inverse(s.rotation));
    if can_rotate {
        q = mul(q, euler(target.rotation));
    }
    let mut p = Placement::new(target);
    p.position = at - rot(q, s.position);
    p.rotation = q;
    p
}

/// port: Socket_Base.DoPlacement and its overrides, for socket `si` of `c`.
#[crate::probe::hit]
pub fn do_placement(cx: &Cx, c: &Construction, si: usize, target: &Target) -> Placement {
    let s = &c.sockets[si];
    match &s.kind {
        SocketKind::Terrain {
            align_to_normal, ..
        }
        // Socket_BoatBuildingNetting.DoPlacement has the terrain socket's body.
        | SocketKind::BoatBuildingNetting { align_to_normal } => terrain_placement(s, *align_to_normal, target),
        // TODO: Socket_Free_Snappable's shift-held snapping (wall/corner/same-deployable) falls
        // back to the free placement, as vanilla does without shift.
        SocketKind::Free(f) | SocketKind::FreeSnappable(f) => free_placement(cx, s, f, target),
        SocketKind::Construction(d) | SocketKind::Elevator(d) => {
            construction_placement(cx, c, si, d, target)
        }
        SocketKind::Specific {
            use_female_rotation,
            can_rotate,
            ..
        } => specific_placement(cx, s, *use_female_rotation, *can_rotate, target),
        _ => base_placement(s, target),
    }
}
