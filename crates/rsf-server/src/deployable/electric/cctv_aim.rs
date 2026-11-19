//! CCTV_RC aim: `SetLookingAtPoint` and `Server_SetDir`. The yaw transform's local chain is read
//! off the bundles (`rsf-assets-scan --prefab`; not in truth): `CCTVArm/CCTV_YAW` on the fixed
//! cameras, `PTZSecurityCamera/CameraMechanism_helper` on the PTZ ones.

use bevy_ecs::prelude::*;
use rsf_physics::{Quat, Vec3, v3};

use super::cctv::Camera;
use crate::deployable::ctx::{self, Rpc};
use crate::entity::rpc_server::RpcError;
use crate::math::mathf;
use crate::math::unity::{self as u, transform::{self, Local}};

const FIXED: [Vec3; 2] = [v3(0.0, 0.11, 0.221), v3(0.0009, -0.005, 0.0183)];
const PTZ: [Vec3; 2] = [v3(0.0, 0.0, 0.0), v3(-0.0, -0.19224101, 0.0)];

/// The camera's pitch/yaw limits and whether it is a PTZ one (prefab fields).
#[derive(Debug, Clone, Copy)]
pub struct Rig {
    pub ptz: bool,
    pub pitch_clamp: [f32; 2],
    pub yaw_clamp: [f32; 2],
}

/// `yaw.transform.position` under the entity chain `root` (root first).
pub fn yaw_position(root: &[Local], ptz: bool) -> Vec3 {
    let mut chain = root.to_vec();
    let rest = if ptz { PTZ } else { FIXED };
    chain.extend(rest.iter().map(|&p| Local { position: p, rotation: Quat::IDENTITY, scale: Vec3::ONE }));
    transform::world_position(&chain)
}

/// `BaseMountable.ConvertVector`
fn convert(a: f32) -> f32 {
    if a > 180.0 {
        a - 360.0
    } else if a < -180.0 {
        a + 360.0
    } else {
        a
    }
}

/// `CCTV_RC.SetLookingAtPoint`'s aim (pitch, yaw) toward `point` from the camera chain `root`.
pub fn looking_at(root: &[Local], rig: Rig, point: Vec3) -> (f32, f32) {
    let from = yaw_position(root, rig.ptz);
    let dir = u::normalized_v(v3(point.x - from.x, point.y - from.y, point.z - from.z));
    let dir = transform::inverse_transform_direction(root, dir);
    let e = u::euler_angles(u::look_rotation(dir, v3(0.0, 1.0, 0.0)));
    let pitch = mathf::clamp(convert(e.x), rig.pitch_clamp[0], rig.pitch_clamp[1]);
    let yaw = mathf::clamp(convert(e.y), rig.yaw_clamp[0], rig.yaw_clamp[1]);
    (pitch, yaw)
}

pub(super) fn rig(world: &World, e: Entity) -> Rig {
    let f = |n: &str| ctx::prefab(world, e).and_then(|p| p.io.as_ref()?.get(n).cloned());
    let pair = |n: &str| {
        let v = f(n).unwrap_or_default();
        let c = |k: &str| v.get(k).and_then(|x| x.as_f64()).unwrap_or(0.0) as f32;
        [c("x"), c("y")]
    };
    Rig { ptz: f("hasPTZ").and_then(|v| v.as_bool()).unwrap_or(false), pitch_clamp: pair("pitchClamp"), yaw_clamp: pair("yawClamp") }
}

/// port: CCTV_RC.SetLookingAtPoint — aim, then `SendNetworkUpdate`.
#[crate::probe::hit]
pub fn set_looking_at_point(world: &mut World, e: Entity, point: Vec3) {
    if world.get::<Camera>(e).is_none() {
        return;
    }
    let root = crate::vehicle::ballista::pose::entity_chain(world, e);
    let (pitch, yaw) = looking_at(&root, rig(world, e), point);
    if let Some(mut c) = world.get_mut::<Camera>(e) {
        (c.pitch, c.yaw) = (pitch, yaw);
    }
    ctx::update(world, e);
}

/// port: CCTV_RC.Server_SetDir — a builder with privilege aims a non-static camera from their eyes.
#[crate::probe::hit]
pub fn server_set_dir(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    if world.get::<Camera>(rpc.target).is_none_or(|c| c.is_static) {
        return Ok(());
    }
    let p = rpc.player;
    if !(crate::privilege::lookup::can_build(world, p) && crate::privilege::lookup::is_building_authed(world, p)) {
        return Ok(());
    }
    let eyes = crate::entity::bounds::eyes_position(world, p);
    set_looking_at_point(world, rpc.target, eyes);
    Ok(())
}

fn camera(w: &World, e: Entity) -> Option<&Camera> {
    w.get::<Camera>(e)
}

fn set_aim(w: &mut World, e: Entity, v: &serde_json::Value, pitch: bool) -> Result<(), String> {
    let a = rsf_vectors::format::f32_of(v).ok_or("not a float")?;
    let mut c = w.get_mut::<Camera>(e).ok_or("no Camera")?;
    *(if pitch { &mut c.pitch } else { &mut c.yaw }) = a;
    Ok(())
}

fn set_pitch(w: &mut World, e: Entity, v: &serde_json::Value) -> Result<(), String> {
    set_aim(w, e, v, true)
}

fn set_yaw(w: &mut World, e: Entity, v: &serde_json::Value) -> Result<(), String> {
    set_aim(w, e, v, false)
}

fn set_identifier(w: &mut World, e: Entity, v: &serde_json::Value) -> Result<(), String> {
    w.get_mut::<Camera>(e).ok_or("no Camera")?.identifier = v.as_str().ok_or("not a string")?.to_owned();
    Ok(())
}

macro_rules! cctv_field {
    ($path:literal, $read:expr, $set:expr) => {
        crate::probe::inventory::submit! { crate::watch::Field { path: $path, read: $read, set: $set } }
    };
}

use crate::probe::V;
cctv_field!("pitchAmount", |w, e| camera(w, e).map(|c| V::F32(c.pitch)), Some(set_pitch));
cctv_field!("yawAmount", |w, e| camera(w, e).map(|c| V::F32(c.yaw)), Some(set_yaw));
cctv_field!("rcIdentifier", |w, e| camera(w, e).map(|c| V::Str(c.identifier.clone())), Some(set_identifier));
cctv_field!("isStatic", |w, e| camera(w, e).map(|c| V::Bool(c.is_static)), None);
cctv_field!("fovScaleIndex", |w, e| camera(w, e).map(|c| V::Int(c.zoom.into())), None);
cctv_field!("hasPTZ", |w, e| camera(w, e).map(|_| V::Bool(rig(w, e).ptz)), None);
cctv_field!("pitchClamp", |w, e| camera(w, e).map(|_| V::from(rig(w, e).pitch_clamp)), None);
cctv_field!("yawClamp", |w, e| camera(w, e).map(|_| V::from(rig(w, e).yaw_clamp)), None);
cctv_field!("disableWhenShot", |w, e| camera(w, e).map(|_| {
    let on = ctx::prefab(w, e).and_then(|p| p.io.as_ref()?.get("disableWhenShot")?.as_bool());
    V::Bool(on.unwrap_or(false))
}), None);
cctv_field!("yaw.position", |w, e| camera(w, e).map(|_| {
    let p = yaw_position(&crate::vehicle::ballista::pose::entity_chain(w, e), rig(w, e).ptz);
    V::from(p)
}), None);

#[cfg(test)]
mod tests {
    use super::*;

    fn bits(v: &serde_json::Value) -> f32 {
        f32::from_bits(u32::from_str_radix(v.as_str().unwrap().trim_start_matches("0x"), 16).unwrap())
    }

    fn vec(v: &serde_json::Value) -> Vec<f32> {
        v.as_array().unwrap().iter().map(bits).collect()
    }

    /// Vanilla's SetLookingAtPoint vectors (data/scenarios/cctv.txt): yaw position and aim, bit for bit.
    #[test]
    fn set_looking_at_point_vectors() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/vectors/CCTV_RC.SetLookingAtPoint.jsonl");
        let mut n = 0;
        for line in std::fs::read_to_string(path).unwrap().lines() {
            let rec: serde_json::Value = serde_json::from_str(line).unwrap();
            let pre = &rec["pre"]["nodes"][0]["v"];
            let post = &rec["post"]["nodes"][0]["v"];
            let (p, r) = (vec(&pre["transform.position"]), vec(&pre["transform.rotation"]));
            let root = [Local { position: v3(p[0], p[1], p[2]), rotation: rsf_physics::quat(r[0], r[1], r[2], r[3]), scale: Vec3::ONE }];
            let (pc, yc) = (vec(&pre["pitchClamp"]), vec(&pre["yawClamp"]));
            let rig = Rig { ptz: pre["hasPTZ"].as_bool().unwrap(), pitch_clamp: [pc[0], pc[1]], yaw_clamp: [yc[0], yc[1]] };
            let yp = vec(&pre["yaw.position"]);
            let got = yaw_position(&root, rig.ptz);
            assert_eq!([got.x, got.y, got.z].map(f32::to_bits), [yp[0], yp[1], yp[2]].map(f32::to_bits), "yaw.position {line}");
            let pt = vec(&rec["args"]["point"]);
            let (pitch, yaw) = looking_at(&root, rig, v3(pt[0], pt[1], pt[2]));
            let want = |k: &str| post.get(k).or(pre.get(k)).map(bits).unwrap();
            assert_eq!((pitch.to_bits(), yaw.to_bits()), (want("pitchAmount").to_bits(), want("yawAmount").to_bits()), "aim {line}");
            n += 1;
        }
        assert_eq!(n, 4);
    }
}
