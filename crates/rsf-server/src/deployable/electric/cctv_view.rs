//! A CCTV camera's viewers (PoweredRemoteControlEntity `ViewerCount`, `ControllingViewerId`):
//! ComputerStations start and stop control (`computer.rs`), the controller's input aims a PTZ
//! camera, `Reserved5` while anyone watches.

use bevy_ecs::prelude::*;

use super::cctv::Camera;
use crate::base::flags::RESERVED5;
use crate::deployable::ctx;
use crate::entity::player::buttons::FIRE_PRIMARY;

/// `ViewerCount` and `ControllingViewerId` (the viewer's user id).
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct Viewers {
    pub count: i32,
    pub controller: Option<u64>,
}

fn field(world: &World, e: Entity, name: &str) -> Option<serde_json::Value> {
    ctx::prefab(world, e)?.io.as_ref()?.get(name).cloned()
}

/// `CanAcceptInput` = `hasPTZ`.
fn accepts_input(world: &World, e: Entity) -> bool {
    field(world, e, "hasPTZ").and_then(|v| v.as_bool()).unwrap_or(false)
}

/// port: PoweredRemoteControlEntity.CanControl — powered, or a static camera.
#[crate::probe::hit]
pub fn can_control(world: &World, e: Entity) -> bool {
    crate::emit::live::getters::io_is_powered(world, e) || (world.get::<Camera>(e).is_some() && crate::emit::live::rc::is_static(world, e))
}

/// `RemoteControlEntity.FindByID` over the installed cameras: the first by net id.
pub fn find(world: &mut World, id: &str) -> Option<Entity> {
    let mut q = world.query::<(Entity, &crate::entity::Networkable, &Camera)>();
    q.iter(world).filter(|(_, _, c)| c.installed && c.identifier == id).min_by_key(|(_, n, _)| n.id).map(|(e, _, _)| e)
}

/// port: CCTV_RC.InitializeControl (PoweredRemoteControlEntity's, then `UpdateViewers`) — whether
/// the viewer has full control.
#[crate::probe::hit]
pub fn initialize_control(world: &mut World, e: Entity, viewer: u64) -> bool {
    let input = accepts_input(world, e);
    let mut v = world.get::<Viewers>(e).copied().unwrap_or_default();
    v.count += 1;
    let full = if input && v.controller.is_none() {
        v.controller = Some(viewer);
        true
    } else {
        !input
    };
    world.entity_mut(e).insert(v);
    update_viewers(world, e);
    full
}

/// port: CCTV_RC.StopControl (PoweredRemoteControlEntity's, then `UpdateViewers`)
#[crate::probe::hit]
pub fn stop_control(world: &mut World, e: Entity, viewer: u64) {
    let mut v = world.get::<Viewers>(e).copied().unwrap_or_default();
    v.count -= 1;
    if v.controller == Some(viewer) {
        v.controller = None;
    }
    world.entity_mut(e).insert(v);
    update_viewers(world, e);
}

/// port: CCTV_RC.UpdateViewers — `Reserved5` while `ViewerCount > 0` (flags scope: an update on a
/// change).
#[crate::probe::hit]
fn update_viewers(world: &mut World, e: Entity) {
    let watched = crate::emit::live::rc::viewer_count(world, e) > 0;
    if ctx::has(world, e, RESERVED5) != watched {
        ctx::set_local(world, e, RESERVED5, watched);
        ctx::update(world, e);
    }
}

/// port: CCTV_RC.UserInput (UpdateManualAim) — a PTZ camera turns by the mouse, FIRE_PRIMARY
/// steps the zoom; any change sends an update.
#[crate::probe::hit]
pub fn user_input(world: &mut World, e: Entity, buttons: (i32, i32), mouse: (f32, f32)) {
    if !accepts_input(world, e) {
        return;
    }
    let num = field(world, e, "turnSpeed").and_then(|v| v.as_f64()).unwrap_or(0.0) as f32;
    let scales = field(world, e, "fovScales").and_then(|v| v.as_array().map(Vec::len)).unwrap_or(0) as i32;
    let rig = super::cctv_aim::rig(world, e);
    let (dy, dx) = (-mouse.1, mouse.0);
    let pressed = buttons.0 & FIRE_PRIMARY != 0 && buttons.1 & FIRE_PRIMARY == 0;
    let Some(mut c) = world.get_mut::<Camera>(e) else { return };
    c.pitch = crate::math::mathf::clamp(c.pitch + dy * num, rig.pitch_clamp[0], rig.pitch_clamp[1]);
    c.yaw = crate::math::mathf::clamp(c.yaw + dx * num, rig.yaw_clamp[0], rig.yaw_clamp[1]) % 360.0;
    if pressed && scales > 0 {
        c.zoom = (c.zoom + 1) % scales;
    }
    if dy != 0.0 || dx != 0.0 || pressed {
        ctx::update(world, e);
    }
}
