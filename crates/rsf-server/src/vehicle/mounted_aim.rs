//! `MountedWeapon.SV_ReceiveClientAim`: the mounted player's client turns the turret, the server passes it on.

use bevy_ecs::prelude::*;
use rsf_net::{NetReader, RpcMessage};
use rsf_physics::{Quat, Vec3, v3};
use rsf_proto::Limits;
use rsf_proto::generated::protobuf::ServersideMountedWeaponSnapshot;

use super::ballista::pose::entity_chain;
use super::mounted_weapon::{Aim, flip_pitch, turret_angle_to_world_angle, update_client};
use crate::conn::convars;
use crate::entity::rpc_server::RpcError;
use crate::math::unity::{self as u, transform};
use crate::rpc_surface::dispatch;
use crate::weapons::world_object::Parented;

const KEY: &str = "MountedWeapon.SV_ReceiveClientAim";
/// `FindMountedWeapon`'s Vis.Entities radius.
const SEAT_RADIUS: f32 = 2.0;

/// `false` when `msg` is another call.
pub fn on_rpc(world: &mut World, player: Entity, target: Entity, msg: &RpcMessage) -> Result<bool, RpcError> {
    let Some(decl) = dispatch::decl_for(world, target, msg.name_id).filter(|d| d.key == KEY) else { return Ok(false) };
    if dispatch::conditions(world, player, target, decl, msg)? {
        receive_client_aim(world, player, target, &msg.args)?;
    }
    Ok(true)
}

/// port: MountedWeaponSeat.FindMountedWeapon — TODO(exact): vanilla looks once, 0.05 s after the seat spawns.
#[crate::probe::hit]
fn find_mounted_weapon(world: &World, seat: Entity) -> Option<Entity> {
    let at = crate::entity::bounds::world_frame(world, seat).0;
    let near = crate::weapons::explosive::radius::vis_entities(world, at, SEAT_RADIUS, -1);
    near.into_iter().find(|&e| super::prefab(world, e).is_some_and(|i| i.is("MountedWeapon")))
}

/// The seat `player` aims `turret` from: `_seat.GetMounted() == player`.
fn seat_of(world: &World, player: Entity, turret: Entity) -> Option<Entity> {
    let seat = world.get::<super::Mounted>(player)?.seat;
    let is_seat = super::prefab(world, seat).is_some_and(|i| i.is("MountedWeaponSeat"));
    (is_seat && find_mounted_weapon(world, seat) == Some(turret)).then_some(seat)
}

/// `GetYawClamp` / `GetPitchClamp`.
fn clamp_of(world: &World, seat: Entity, field: &str) -> Option<(f32, f32)> {
    let info = super::prefab(world, seat)?;
    let c = info.io.as_ref()?.get(field)?;
    let side = |k: &str| c.get(k).and_then(serde_json::Value::as_f64).map(|v| v as f32);
    Some((side("x")?, side("y")?))
}

/// port: MountedWeapon.NormalizeAngle
#[crate::probe::hit]
fn normalize_angle(angle: f32) -> f32 {
    let mut a = angle % 360.0;
    if a > 180.0 {
        a -= 360.0;
    }
    if a < -180.0 {
        a += 360.0;
    }
    a
}

/// `transform.rotation = Quaternion.Euler(0f, transform.rotation.eulerAngles.y, 0f)`: a turret on a rolling boat stays
/// upright. The world rotation it has now.
fn stand_upright(world: &mut World, turret: Entity) -> Quat {
    let rotation = |w: &World| crate::entity::bounds::world_frame(w, turret).1;
    let y = u::euler_angles(rotation(world)).y;
    let local = transform::local_for_world(&entity_chain(world, turret), u::euler(v3(0.0, y, 0.0)));
    if let Some(mut p) = world.get_mut::<Parented>(turret) {
        p.local_rot = local;
    }
    rotation(world)
}

/// port: MountedWeapon.WorldAngleToTurretAngle
#[crate::probe::hit]
fn world_angle_to_turret_angle(world: &mut World, turret: Entity, yaw: f32, pitch: f32) -> (f32, f32) {
    let direction = u::rotate(u::euler(v3(pitch, yaw, 0.0)), u::FORWARD);
    let rotation = stand_upright(world, turret);
    let local = u::normalized_v(transform::inverse_transform_direction(&entity_chain(world, turret), direction));
    let angles = u::euler_angles(u::look_rotation(local, u::rotate(rotation, Vec3::UP)));
    let sign = if flip_pitch(world, turret).unwrap_or(false) { -1.0 } else { 1.0 };
    (normalize_angle(angles.y), normalize_angle(-angles.x * sign))
}

/// port: MountedWeapon.SV_ReceiveClientAim
/// TODO(exact): SetTargetAngles' `_yawPivot` and `_pitchPivot` rotations: the guns' firing, which reads them, is not ported.
#[crate::probe::hit]
fn receive_client_aim(world: &mut World, player: Entity, turret: Entity, args: &[u8]) -> Result<(), RpcError> {
    if !convars::flag(world, "mountedweapon.enable_client_authority", true) {
        return Ok(());
    }
    let (Some(seat), Some(aim)) = (seat_of(world, player, turret), world.get::<Aim>(turret).copied()) else {
        tracing::debug!(target: "rsf_server::validate", "SV_ReceiveClientAim: not in the turret's seat");
        return Ok(());
    };
    let now = crate::sim::realtime(world);
    let since = rsf_unity::mathf::clamp(now - aim.last_rpc, 0.0001, 0.2);
    let sent: ServersideMountedWeaponSnapshot = NetReader::new(args).game_proto(Limits::rpc())?;
    let (yaw, pitch) = (sent.yaw, sent.pitch);
    let (turret_yaw, turret_pitch) = world_angle_to_turret_angle(world, turret, yaw, pitch);
    let level = convars::int(world, "mountedweapon.antihack_level", 0);
    let (yaws, pitches) = (clamp_of(world, seat, "yawClamp"), clamp_of(world, seat, "pitchClamp"));
    if level >= 1
        && let (Some(ys), Some(ps)) = (yaws, pitches)
        && (turret_yaw < ys.0 || turret_yaw > ys.1 || turret_pitch < ps.0 || turret_pitch > ps.1)
    {
        let clamp = rsf_unity::mathf::clamp;
        let held = turret_angle_to_world_angle(world, turret, clamp(turret_yaw, ys.0, ys.1), clamp(turret_pitch, ps.0, ps.1));
        set_aim(world, turret, held);
        update_client(world, turret, true);
        return Ok(());
    }
    let turned = |from: f32, to: f32| rsf_unity::mathf::delta_angle(from, to).abs();
    let (dyaw, dpitch) = (turned(aim.last_yaw, yaw), turned(aim.last_pitch, pitch));
    let snap = convars::float(world, "mountedweapon.antihack_max_snap_degrees", 35.0);
    let snapped = level >= 2 && (dyaw > snap || dpitch > snap);
    let too_fast = level >= 3
        && (dyaw / since > convars::float(world, "mountedweapon.antihack_max_degrees_per_second_yaw", 720.0)
            || dpitch / since > convars::float(world, "mountedweapon.antihack_max_degrees_per_second_pitch", 720.0));
    if snapped || too_fast {
        update_client(world, turret, true);
        return Ok(());
    }
    set_aim(world, turret, (yaw, pitch));
    // SetTargetAngles(…, set: true)
    stand_upright(world, turret);
    if aim.sent.is_none_or(|t| crate::sim::realtime(world) - aim.start - t >= 0.05) {
        update_client(world, turret, false);
    }
    if let Some(mut a) = world.get_mut::<Aim>(turret) {
        (a.last_rpc, a.last_yaw, a.last_pitch) = (now, yaw, pitch);
    }
    Ok(())
}

fn set_aim(world: &mut World, turret: Entity, (yaw, pitch): (f32, f32)) {
    if let Some(mut a) = world.get_mut::<Aim>(turret) {
        (a.yaw, a.pitch) = (yaw, pitch);
    }
}
