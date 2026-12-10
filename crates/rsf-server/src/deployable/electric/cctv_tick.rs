//! CCTV_RC.ServerTick (`CCTVWorkQueue`, run in ServerMgr.Update just before the battery discharge
//! queue): the server-side yaw/pitch transforms lerp toward the aim and a viewed (`Reserved5`)
//! deployed camera sets `Locked` while geometry blocks its eye. Only PTZ cameras are queued
//! (`skipMoveUpdate`), static ones too; checked live: a fixed cctv_deployed never locks. Eye chains are read off
//! the bundles (`rsf-assets-scan --prefab`): CCTVArm/CCTV_YAW/CCTV_PITCH/Eye,
//! PTZSecurityCamera/CameraMechanism_helper/Camera_helper/CameraLens_helper/Eye.

use bevy_ecs::prelude::*;
use rsf_physics::{Quat, Vec3, v3};

use super::cctv::Camera;
use crate::base::flags::{LOCKED, RESERVED5};
use crate::deployable::ctx;
use crate::math::unity::{self as u, native, transform::{self, Local}};

/// `IsObstructedByGeometry`'s mask (World | Construction).
const GEOMETRY: i32 = 2_162_688;

/// Parent of the yaw node, yaw, pitch, then the nodes down to `Eye` (positions; rotations identity).
struct EyeChain {
    arm: Vec3,
    yaw: Vec3,
    pitch: Vec3,
    below: &'static [Vec3],
}

const FIXED: EyeChain = EyeChain { arm: v3(0.0, 0.11, 0.221), yaw: v3(0.0009, -0.005, 0.0183), pitch: v3(0.0, 0.0, 0.0), below: &[v3(0.0, 0.0727, 0.179)] };
const PTZ: EyeChain = EyeChain {
    arm: v3(0.0, 0.0, 0.0),
    yaw: v3(-0.0, -0.19224101, 0.0),
    pitch: v3(-2.4223324e-8, -0.09335662, 4.0807464e-9),
    below: &[v3(-7.3225292e-9, -0.00127187, 0.16751985), v3(0.0, -0.0, -0.0179)],
};

/// `yaw.localRotation`, `pitch.localRotation` and `timeSinceLastServerTick`'s start.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pose {
    yaw: Quat,
    pitch: Quat,
    last: f64,
}

fn pose(world: &World, e: Entity) -> Option<Pose> {
    world.get::<Camera>(e)?.tick
}

fn set_pose(world: &mut World, e: Entity, p: Pose) {
    if let Some(mut c) = world.get_mut::<Camera>(e) {
        c.tick = Some(p);
    }
}

/// The prefab's `rcControls` (`RemoteControllableControls` flags, dumped as their names); 0 without one.
pub fn rc_controls(world: &World, e: Entity) -> i32 {
    let Some(names) = ctx::prefab(world, e).and_then(|p| p.io.as_ref()?.get("rcControls")?.as_str().map(str::to_owned)) else { return 0 };
    names.split(", ").map(|n| match n {
        "Movement" => 1,
        "Mouse" => 2,
        "SprintAndDuck" => 4,
        "Fire" => 8,
        "Reload" => 0x10,
        "Crosshair" => 0x20,
        _ => 0,
    }).fold(0, |a, b| a | b)
}

/// ServerInit: `timeSinceLastServerTick = 0`, the transforms at the prefab's identity; queued
/// unless `skipMoveUpdate` (`rcControls` None: the fixed cameras never tick, never lock).
pub fn server_init(world: &mut World, e: Entity) {
    if world.get::<Camera>(e).is_some() && !crate::emit::live::rc::skip_move_update(world, e) {
        let last = crate::autoturret::realtime(world);
        set_pose(world, e, Pose { yaw: Quat::IDENTITY, pitch: Quat::IDENTITY, last });
    }
}

fn ticking(world: &mut World) -> Vec<Entity> {
    // registering `Camera` here would renumber later components (try_query never registers)
    if world.component_id::<Camera>().is_none() {
        return Vec::new();
    }
    crate::entity::net_cached::with_query::<(Entity, &Camera), (), _>(world, |q, world| q.iter(world).filter(|(_, c)| c.tick.is_some()).map(|(e, _)| e).collect())
}

/// PostServerLoad's `UpdateRotation(10000)`: the transforms snap to the aim.
pub fn post_server_load(world: &mut World) {
    for e in ticking(world) {
        update_rotation(world, e, 10_000.0);
    }
}

pub fn frame(world: &mut World) {
    for e in ticking(world) {
        server_tick(world, e);
    }
}

/// port: CCTV_RC.ServerTick
#[crate::probe::hit]
fn server_tick(world: &mut World, e: Entity) {
    let now = crate::autoturret::realtime(world);
    let Some(mut p) = pose(world, e) else { return };
    let delta = now - p.last;
    if delta < 0.014999999664723873 {
        return;
    }
    p.last = now;
    set_pose(world, e, p);
    update_rotation(world, e, delta as f32);
    if !ctx::has(world, e, RESERVED5) || world.get::<Camera>(e).is_none_or(|c| c.is_static) {
        return;
    }
    let b = is_obstructed_by_geometry(world, e);
    if ctx::has(world, e, LOCKED) != b {
        ctx::set_local(world, e, LOCKED, b);
        ctx::update(world, e);
    }
}

/// port: CCTV_RC.UpdateRotation — `Mathx.Lerp` toward the aim: serverLerpSpeed, clientLerpSpeed
/// while controlled; the zoom lerp is client-only state.
#[crate::probe::hit]
fn update_rotation(world: &mut World, e: Entity, delta: f32) {
    let (Some(c), Some(mut p)) = (world.get::<Camera>(e), pose(world, e)) else { return };
    let to_pitch = u::euler(v3(c.pitch, 0.0, 0.0));
    let to_yaw = u::euler(v3(0.0, c.yaw, 0.0));
    let controlled = world.get::<super::cctv_view::Viewers>(e).is_some_and(|v| v.count > 0 && v.controller.is_some());
    let name = if controlled { "clientLerpSpeed" } else { "serverLerpSpeed" };
    let speed = ctx::prefab(world, e).and_then(|p| p.io.as_ref()?.get(name)?.as_f64()).unwrap_or(if controlled { 10.0 } else { 15.0 }) as f32;
    let t = 2f32.powf(-speed * delta);
    p.pitch = transform::store(native::lerp(to_pitch, p.pitch, t));
    p.yaw = transform::store(native::lerp(to_yaw, p.yaw, t));
    set_pose(world, e, p);
}

/// port: CCTV_RC.IsObstructedByGeometry — anything of World/Construction within 0.17 m of the eye
/// 0.1 m back, else a 0.2 m ray ahead.
#[crate::probe::hit]
fn is_obstructed_by_geometry(world: &World, e: Entity) -> bool {
    let (Some(p), Some(phys)) = (pose(world, e), world.get_resource::<crate::physics::Physics>()) else { return false };
    let rig = if super::cctv_aim::rig(world, e).ptz { &PTZ } else { &FIXED };
    let mut chain = crate::vehicle::ballista::pose::entity_chain(world, e);
    let node = |position: Vec3, rotation: Quat| Local { position, rotation, scale: Vec3::ONE };
    chain.push(node(rig.arm, Quat::IDENTITY));
    chain.push(node(rig.yaw, p.yaw));
    chain.push(node(rig.pitch, p.pitch));
    chain.extend(rig.below.iter().map(|&b| node(b, Quat::IDENTITY)));
    let eye = transform::world_position(&chain);
    let fwd = u::rotate(transform::world_rotation(&chain), v3(0.0, 0.0, 1.0));
    let from = v3(eye.x - fwd.x * 0.1, eye.y - fwd.y * 0.1, eye.z - fwd.z * 0.1);
    let game = phys.game();
    game.check_sphere(from, 0.17, GEOMETRY) || game.trace(from, fwd, 0.0, 0.2, GEOMETRY, None).is_some()
}
