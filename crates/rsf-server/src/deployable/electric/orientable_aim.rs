//! `OrientableLight.pitchAmount` / `yawAmount`, saved as `rcEntity.aim`: the loaded one, else 0
//! (`ResetRotation` leaves both), then what a hammer aims (`SERVER_SetDir`).

use bevy_ecs::prelude::*;
use rsf_physics::{Quat, Vec3, v3};
use rsf_proto::generated::protobuf::{Entity as ProtoEntity, RCEntity};
use rsf_proto::generated::unityengine::Vector3;

use super::cctv_aim::{convert, rig};
use crate::deployable::ctx::{self, Rpc};
use crate::entity::bounds::{position, rotation_of};
use crate::entity::player_eyes::head_ray;
use crate::entity::rpc_server::RpcError;
use crate::entity::saved::Restored;
use crate::math::mathf::{clamp, delta_angle};
use crate::math::unity::{dot_v, euler, euler_angles, inverse, lerp_v, look_rotation, normalized_v, sub_v};

/// `yaw`'s position under the root (truth fieldposes.json): on the tripod, on the wall light.
const TRIPOD: Vec3 = v3(-0.0009, 1.2122, 0.0005);
const WALL: Vec3 = v3(-0.0008934692, 0.0008624196, 0.20679632);
const REORIENT: &str = "assets/prefabs/deployable/playerioents/lights/cozypack/orientablespotlight/effects/electric-spotlight-reorient.prefab";

/// `(pitchAmount, yawAmount)` of a loaded light; a spawned one's sit in its `Restored` record (a
/// component added at the first aim would move its archetype).
#[derive(Component, Debug, Clone, Copy)]
pub struct OrientableAim(f32, f32);

fn is_orientable(world: &World, e: Entity) -> bool {
    ctx::prefab(world, e).is_some_and(|p| p.is("OrientableLight"))
}

fn rc_entity(msg: &mut ProtoEntity) -> &mut RCEntity {
    let empty = || Box::new(RCEntity { identifier: Some(String::new()), password: Some(String::new()), ..Default::default() });
    msg.rc_entity.get_or_insert_with(empty)
}

fn aim(world: &World, e: Entity) -> (f32, f32) {
    if let Some(&OrientableAim(pitch, yaw)) = world.get::<OrientableAim>(e) {
        return (pitch, yaw);
    }
    world.get::<Restored>(e).and_then(|r| r.0.rc_entity.as_ref()).map_or((0.0, 0.0), |rc| (rc.aim.x, rc.aim.y))
}

fn set_aim(world: &mut World, e: Entity, (pitch, yaw): (f32, f32)) {
    if let Some(mut a) = world.get_mut::<OrientableAim>(e) {
        *a = OrientableAim(pitch, yaw);
    } else if let Some(mut r) = world.get_mut::<Restored>(e) {
        rc_entity(&mut r.0).aim = Vector3 { x: pitch, y: yaw, z: 0.0 };
    }
}

/// port: OrientableLight.Load — an OrientableLight's record (`persist::load::on_spawned` checks).
#[crate::probe::hit]
pub fn load(world: &mut World, e: Entity, disk: &ProtoEntity) {
    if let Some(rc) = disk.rc_entity.as_deref() {
        world.entity_mut(e).insert(OrientableAim(rc.aim.x, rc.aim.y));
    }
}

/// port: OrientableLight.Save — `rcEntity` from the pool (ResetToPool's `identifier`/`password` "").
#[crate::probe::hit]
pub fn save(world: &World, e: Entity, msg: &mut ProtoEntity) {
    if !is_orientable(world, e) {
        return;
    }
    let (x, y) = aim(world, e);
    rc_entity(msg).aim = Vector3 { x, y, z: 0.0 };
}

/// port: OrientableLight.SERVER_SetDir — aims along the look, lifted 30 % from the line to the eyes.
/// TODO(exact): ServerTick (the server's own yaw and pitch transforms, never networked).
#[crate::probe::hit]
pub fn server_set_dir(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let (e, player) = (rpc.target, rpc.player);
    if !crate::privilege::lookup::can_build(world, player) {
        return Ok(());
    }
    let at = position(world, e).unwrap_or_default();
    let root = rotation_of(world, e);
    let tripod = ctx::prefab(world, e).is_some_and(|p| p.path.contains("tripod"));
    let yaw_at = at + root.rotate(if tripod { TRIPOD } else { WALL });
    // `ServerInit`'s Reserved18.
    let facing_down = dot_v(root.rotate(v3(0.0, 0.0, 1.0)), Vec3::UP).abs() > 0.9;
    let pivot = if facing_down { root.mul_native(euler(v3(90.0, 0.0, 180.0))) } else { root };
    let (eyes, look) = head_ray(world, player);
    let (pitch, yaw) = toward(pivot, normalized_v(sub_v(eyes, yaw_at)), look);
    let limits = rig(world, e);
    let limit = |v: f32, [min, max]: [f32; 2]| if facing_down { v } else { clamp(v, min, max) };
    let (pitch, yaw) = (limit(pitch, limits.pitch_clamp), limit(yaw, limits.yaw_clamp));
    let (old_pitch, old_yaw) = aim(world, e);
    set_aim(world, e, (old_pitch + delta_angle(old_pitch, pitch), old_yaw + delta_angle(old_yaw, yaw)));
    crate::combat::effects::run_at(world, REORIENT, at, Vec3::ZERO, 0);
    ctx::update(world, e);
    Ok(())
}

/// (pitch, yaw) under `pivot` of `to_eyes` turned 0.3 of the way to `look`.
fn toward(pivot: Quat, to_eyes: Vec3, look: Vec3) -> (f32, f32) {
    let dir = normalized_v(lerp_v(to_eyes, normalized_v(look), 0.3));
    let local = euler_angles(look_rotation(inverse(pivot).rotate(dir), Vec3::UP));
    (convert(local.x), convert(local.y))
}
