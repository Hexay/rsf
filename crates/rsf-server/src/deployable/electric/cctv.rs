//! CCTV_RC (deployed and monument cameras): the aim, zoom index and RC identifier they save and
//! load, the RC registry (`installed`), identifier changes on `rsf_deploy::cctv` (RPCs:
//! `cctv_rpc.rs`), aim (`cctv_aim.rs`), power (rsf-io `Kind::Cctv` → `update_rc_access`),
//! ServerTick's `Locked` (`cctv_tick.rs`). A static camera's initial aim: both prefabs' pitch/yaw
//! local rotations are identity (0).

use bevy_ecs::prelude::*;
use rsf_proto::generated::protobuf::{Entity as ProtoEntity, RCEntity};
use rsf_proto::generated::unityengine::Vector3;

use crate::deployable::ctx;
use crate::entity::Networkable;
use crate::entity::save::SaveInfo;
use crate::persist::load::SavedRecord;

#[derive(Component, Debug, Clone, Default)]
pub struct Camera {
    pub pitch: f32,
    pub yaw: f32,
    /// `fovScaleIndex`
    pub zoom: i32,
    /// `rcIdentifier`
    pub identifier: String,
    pub is_static: bool,
    /// In `RemoteControlEntity.allControllables` (`UpdateRCAccess`).
    pub installed: bool,
    /// ServerTick's state, PTZ cameras only (a field: a new component would move the archetype).
    pub tick: Option<super::cctv_tick::Pose>,
}

/// The engine side of `rsf_deploy::cctv`: CanBuild, IsBuildingAuthed, the registry.
pub struct CamEnv<'w>(pub &'w World);

impl rsf_deploy::env::Env for CamEnv<'_> {
    fn can_build(&mut self, player: u64) -> bool {
        crate::farming::entity_of(self.0, player).is_some_and(|p| crate::privilege::lookup::can_build(self.0, p))
    }

    fn is_building_authed(&mut self, player: u64) -> bool {
        crate::farming::entity_of(self.0, player).is_some_and(|p| crate::privilege::lookup::is_building_authed(self.0, p))
    }

    fn id_in_use(&mut self, id: &str) -> bool {
        find_by_id(self.0, id)
    }
}

/// port: RemoteControlEntity.FindByID — over the installed cameras and the turrets (installed from InitShared on).
/// TODO(exact): drones.
#[crate::probe::hit]
pub(super) fn find_by_id(world: &World, id: &str) -> bool {
    let camera = world.try_query::<&Camera>().is_some_and(|mut q| q.iter(world).any(|c| c.installed && c.identifier == id));
    let turrets = world.try_query_filtered::<Entity, With<crate::io::turret::TurretAuth>>();
    camera || turrets.is_some_and(|mut q| q.iter(world).any(|e| super::turret_rc::identifier(world, e) == id))
}

fn field<'a>(world: &'a World, e: Entity, name: &str) -> Option<&'a serde_json::Value> {
    ctx::prefab(world, e)?.io.as_ref()?.get(name)
}

/// CCTV_RC.Load's `fovScaleIndex`: `Mathf.Clamp((int)zoom, 0, fovScales.Length - 1)`, min tested
/// first, so without fovScales 0 → -1 but -1 → 0 (a static camera flips on every restart).
pub fn loaded_zoom(info: &crate::truth::PrefabInfo, zoom: f32) -> i32 {
    let scales = info.io.as_ref().and_then(|m| m.get("fovScales")?.as_array().map(Vec::len)).unwrap_or(0) as i32;
    let z = crate::math::cast::f32_i32(zoom);
    if z < 0 { 0 } else { z.min(scales - 1) }
}

/// `f` on `e`'s camera as `rsf_deploy::cctv` sees it; `f` true = it ran `UpdateIdentifier`, which
/// sends a network update unless a save is loading.
pub fn with_camera(world: &mut World, e: Entity, f: impl FnOnce(&mut CamEnv, &mut rsf_deploy::cctv::Camera) -> bool) {
    let Some(mut c) = world.entity_mut(e).take::<Camera>() else { return };
    let id = ctx::net_id(world, e);
    let mut cam = rsf_deploy::cctv::Camera { id, identifier: std::mem::take(&mut c.identifier), is_static: c.is_static };
    let updated = f(&mut CamEnv(world), &mut cam);
    c.identifier = cam.identifier;
    world.entity_mut(e).insert(c);
    if updated && world.get_resource::<crate::stability::LoadingSave>().is_none() {
        ctx::update(world, e);
    }
}

/// port: PoweredRemoteControlEntity.UpdateIdentifier (server side of `rsf_deploy::cctv`).
#[crate::probe::hit]
fn update_identifier(world: &mut World, e: Entity, id: &str) {
    with_camera(world, e, |env, cam| {
        rsf_deploy::cctv::update_identifier(env, cam, id);
        true
    });
}

/// port: PoweredRemoteControlEntity.UpdateRCAccess — in or out of `RemoteControlEntity.allControllables`
/// (power: rsf-io's `UPDATE_RC_ACCESS`).
#[crate::probe::hit]
pub fn update_rc_access(world: &mut World, e: Entity, online: bool) {
    if let Some(mut c) = world.get_mut::<Camera>(e) {
        c.installed = online;
    }
}

/// port: CCTV_RC.ServerInit (a static camera's `UpdateRCAccess(true)` → `InstallControllable`);
/// a restored camera's Load (from disk) and Spawn run here too.
#[crate::probe::hit]
pub fn server_init(world: &mut World, e: Entity) {
    if !ctx::is(world, e, "CCTV_RC") {
        return;
    }
    let identifier = field(world, e, "rcIdentifier").and_then(|v| v.as_str()).unwrap_or("").to_string();
    let is_static = field(world, e, "isStatic").and_then(|v| v.as_bool()).unwrap_or(false);
    world.entity_mut(e).insert(Camera { identifier, is_static, installed: is_static, ..Default::default() });
    if let Some(rc) = world.get::<SavedRecord>(e).and_then(|r| r.0.rc_entity.as_deref().cloned()) {
        cctv_load(world, e, &rc);
        powered_rc_load(world, e, &rc);
    }
    powered_rc_spawn(world, e, is_static);
    super::cctv_tick::server_init(world, e);
}

/// port: CCTV_RC.Load — aim and the clamped zoom index.
#[crate::probe::hit]
fn cctv_load(world: &mut World, e: Entity, rc: &RCEntity) {
    // Gotcha: a window's live save never went through vanilla's Load: its zoom stays raw
    let live = world.get_resource::<crate::gather::pins::SpawnPins>().is_some_and(|p| p.live_save);
    let zoom = match ctx::prefab(world, e) {
        Some(p) if !live => loaded_zoom(p, rc.zoom),
        _ => crate::math::cast::f32_i32(rc.zoom),
    };
    if let Some(mut c) = world.get_mut::<Camera>(e) {
        (c.pitch, c.yaw, c.zoom) = (rc.aim.x, rc.aim.y, zoom);
    }
}

/// port: PoweredRemoteControlEntity.Load — a valid saved identifier.
#[crate::probe::hit]
fn powered_rc_load(world: &mut World, e: Entity, rc: &RCEntity) {
    if let Some(id) = rc.identifier.as_deref().filter(|s| rsf_deploy::cctv::valid(s)) {
        update_identifier(world, e, id);
    }
}

/// port: PoweredRemoteControlEntity.Spawn — a static camera's `#ID` becomes its net id.
#[crate::probe::hit]
fn powered_rc_spawn(world: &mut World, e: Entity, is_static: bool) {
    let current = world.get::<Camera>(e).map(|c| c.identifier.clone()).unwrap_or_default();
    if is_static && let Some(k) = current.find("#ID") {
        let net = world.get::<Networkable>(e).map_or(0, |n| n.id.0);
        update_identifier(world, e, &format!("{}{net}", &current[..k]));
    }
}

/// port: CCTV_RC.Save — after the base's: aim and zoom always; `password` "" (the pooled
/// message's reset value).
#[crate::probe::hit]
pub fn save(world: &World, e: Entity, info: SaveInfo, msg: &mut ProtoEntity) {
    let Some(c) = world.get::<Camera>(e) else { return };
    let identifier = powered_rc_save(c, info.for_disk);
    let aim = Vector3 { x: c.pitch, y: c.yaw, z: 0.0 };
    msg.rc_entity = Some(Box::new(RCEntity { aim, zoom: c.zoom as f32, identifier, password: Some(String::new()) }));
}

/// port: PoweredRemoteControlEntity.Save — the identifier on disk or for a static camera.
#[crate::probe::hit]
fn powered_rc_save(c: &Camera, for_disk: bool) -> Option<String> {
    (for_disk || c.is_static).then(|| c.identifier.clone())
}
