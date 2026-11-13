//! CCTV_RC (deployed and monument cameras): the aim, zoom index and RC identifier they save and
//! load. Not ported: viewing (no ComputerStation: `Reserved5` stays off, so `ServerTick`'s
//! `Locked` test never runs and `UpdateRotation` only moves server-side transforms),
//! `Server_SetDir` / `Server_SetID`, a static camera's initial aim (its pitch/yaw transforms are
//! not in truth: 0), `RemoteControlEntity`'s registry (`IDInUse` = another camera's identifier).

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
}

fn field<'a>(world: &'a World, e: Entity, name: &str) -> Option<&'a serde_json::Value> {
    ctx::prefab(world, e)?.io.as_ref()?.get(name)
}

/// port: ComputerStation.IsValidIdentifier
#[crate::probe::hit]
pub fn is_valid_identifier(s: &str) -> bool {
    !s.is_empty() && s.chars().count() <= 32 && s.chars().all(char::is_alphanumeric)
}

/// port: PoweredRemoteControlEntity.UpdateIdentifier — kept unless another camera holds the id.
#[crate::probe::hit]
fn update_identifier(world: &mut World, e: Entity, id: String) {
    let taken = world.query::<(Entity, &Camera)>().iter(world).any(|(o, c)| o != e && c.identifier == id);
    if !taken && let Some(mut c) = world.get_mut::<Camera>(e) {
        c.identifier = id;
    }
}

/// port: CCTV_RC.ServerInit, PoweredRemoteControlEntity.Spawn (a static camera's `#ID` becomes
/// its net id), CCTV_RC.Load / PoweredRemoteControlEntity.Load from disk.
#[crate::probe::hit]
pub fn server_init(world: &mut World, e: Entity) {
    if !ctx::is(world, e, "CCTV_RC") {
        return;
    }
    let identifier = field(world, e, "rcIdentifier").and_then(|v| v.as_str()).unwrap_or("").to_string();
    let is_static = field(world, e, "isStatic").and_then(|v| v.as_bool()).unwrap_or(false);
    let scales = field(world, e, "fovScales").and_then(|v| v.as_array()).map_or(0, Vec::len) as i32;
    world.entity_mut(e).insert(Camera { identifier: identifier.clone(), is_static, ..Default::default() });
    if let Some(rc) = world.get::<SavedRecord>(e).and_then(|r| r.0.rc_entity.as_deref().cloned()) {
        if let Some(mut c) = world.get_mut::<Camera>(e) {
            (c.pitch, c.yaw) = (rc.aim.x, rc.aim.y);
            // Mathf.Clamp(int): min tested first, so without fovScales 0 → -1 but -1 → 0
            let z = rc.zoom as i32;
            c.zoom = if z < 0 { 0 } else { z.min(scales - 1) };
        }
        if let Some(id) = rc.identifier.filter(|s| is_valid_identifier(s)) {
            update_identifier(world, e, id);
        }
    }
    let current = world.get::<Camera>(e).map(|c| c.identifier.clone()).unwrap_or_default();
    if is_static && let Some(k) = current.find("#ID") {
        let net = world.get::<Networkable>(e).map_or(0, |n| n.id.0);
        update_identifier(world, e, format!("{}{net}", &current[..k]));
    }
}

/// port: CCTV_RC.Save, PoweredRemoteControlEntity.Save — the identifier on disk or for a static
/// camera; aim and zoom always.
#[crate::probe::hit]
pub fn save(world: &World, e: Entity, info: SaveInfo, msg: &mut ProtoEntity) {
    let Some(c) = world.get::<Camera>(e) else { return };
    let identifier = (info.for_disk || c.is_static).then(|| c.identifier.clone());
    let aim = Vector3 { x: c.pitch, y: c.yaw, z: 0.0 };
    msg.rc_entity = Some(Box::new(RCEntity { aim, zoom: c.zoom as f32, identifier, password: None }));
}
