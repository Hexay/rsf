//! `rsf.call` on cameras for `+rsf.scenario` (data/scenarios/cctv.txt): SetID with a player tag,
//! UpdateRCAccess, SetLookingAtPoint `x,y,z`, TryDisableCamera.

use bevy_ecs::prelude::*;

use super::cctv::{Camera, with_camera};
use crate::deployable::ctx;

/// `None`: `e` is no camera or `method` none of these.
pub fn call(world: &mut World, e: Entity, method: &str, args: &[String], first: Option<Entity>) -> Option<String> {
    world.get::<Camera>(e)?;
    let arg = |i: usize| args.get(i).map_or("", String::as_str);
    match method {
        "SetID" => {
            let player = first.map_or(0, |p| ctx::net_id(world, p));
            let bypass = arg(3).eq_ignore_ascii_case("true");
            let (old, new) = (arg(1).to_string(), arg(2).to_string());
            with_camera(world, e, |env, cam| rsf_deploy::cctv::set_id(env, cam, player, &old, &new, bypass));
        }
        "UpdateRCAccess" => super::cctv::update_rc_access(world, e, arg(0).eq_ignore_ascii_case("true")),
        "SetLookingAtPoint" => {
            let p: Vec<f32> = arg(0).split(',').filter_map(|s| s.parse().ok()).collect();
            let [x, y, z] = p[..] else { return Some(format!("rsf.call: {method} x,y,z")) };
            super::cctv_aim::set_looking_at_point(world, e, rsf_physics::v3(x, y, z));
        }
        // disableWhenShot is off on every captured prefab: only CancelInvoke(EndCameraDisable)
        "TryDisableCamera" => {}
        _ => return None,
    }
    Some(String::new())
}
