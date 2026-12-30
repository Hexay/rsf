//! `MountedWeapon` (the PT boat's turrets): the guns `ServerInit` creates half a second in — the
//! items' uids, held entities and contents in vanilla's order — and `AutoTurret.TryAddWeaponToTurret`
//! networking each gun as the turret's child. Aiming: `mounted_aim`. The turret's firing is not ported.

use bevy_ecs::prelude::*;
use rsf_proto::Message as _;
use rsf_proto::generated::protobuf::ServersideMountedWeaponSnapshot;

use crate::base::flags::{RESERVED5, RESERVED8, RESERVED15};
use crate::children::SpawnedBy;
use crate::entity::held::{Held, entity_flags};
use crate::entity::invoke::Invoke;
use crate::entity::{NetId, NetIndex, Networkable, NetworkDirty};
use crate::item::Item;
use crate::math::unity as u;
use crate::truth::{ItemDefinitions, StringPool};
use crate::weapons::world_object::Parented;

/// `ServerInit`'s `Invoke(…, 0.5f)`.
const ATTACH_DELAY: f32 = 0.5;
/// That invoke's closure (det-invokereg's name).
pub const ATTACH: &str = "MountedWeapon.<ServerInit>b__124_0";
/// `ServerInit`'s second `Invoke(…, 1f)`: `UpdateClient(force: true)`.
const UPDATE_CLIENT_DELAY: f32 = 1.0;
pub const UPDATE_CLIENT: &str = "MountedWeapon.<ServerInit>b__124_1";
/// `Snapshot`'s weaver id.
const SNAPSHOT_VAR: u8 = 0;

/// `_startTime` (realtime), `_worldYaw`, `_worldPitch`, `Snapshot.time` once there is one, and the
/// last client aim taken (`_lastAimRpcTime`, `_lastAimYaw`, `_lastAimPitch`).
#[derive(Component, Debug, Clone, Copy)]
pub struct Aim {
    pub(super) start: f32,
    pub(super) yaw: f32,
    pub(super) pitch: f32,
    pub(super) sent: Option<f32>,
    pub(super) last_rpc: f32,
    pub(super) last_yaw: f32,
    pub(super) last_pitch: f32,
}

/// The guns' items (`_attachedEntity`, `_attachedEntity2` hold their held entities).
#[derive(Component, Debug, Clone, Default)]
pub struct MountedGuns(pub Vec<Item>);

fn weapons(world: &World, e: Entity) -> Vec<(String, String)> {
    super::prefab(world, e).map(|i| i.fields.base.mounted_weapons.clone()).unwrap_or_default()
}

/// port: MountedWeapon.ServerInit's weapon `Invoke`. A loaded turret in a replayed window had
/// its guns made before the window (`uid_base`): none here.
#[crate::probe::hit]
pub fn server_init(world: &mut World, e: Entity) {
    if weapons(world, e).is_empty() {
        return;
    }
    let window = world.get_resource::<crate::gather::pins::SpawnPins>().is_some_and(|p| p.uid_base.is_some());
    if window && world.get::<crate::persist::load::SavedRecord>(e).is_some() {
        return;
    }
    crate::entity::invoke_lockstep::invoke(world, e, Invoke::AttachWeapons, ATTACH_DELAY);
    let start = crate::sim::realtime(world);
    let (yaw, pitch) = zero_in_world_angles(world, e);
    world.entity_mut(e).insert(Aim { start, yaw, pitch, sent: None, last_rpc: start, last_yaw: yaw, last_pitch: pitch });
    crate::entity::invoke_lockstep::invoke(world, e, Invoke::MountedWeaponUpdateClient, UPDATE_CLIENT_DELAY);
}

pub(super) fn flip_pitch(world: &World, e: Entity) -> Option<bool> {
    super::prefab(world, e)?.io.as_ref()?.get("_flipPitch")?.as_bool()
}

crate::probe::inventory::submit! {
    crate::watch::Field {
        path: "_flipPitch",
        read: |w, e| flip_pitch(w, e).map(crate::probe::V::Bool),
        set: Some(|w, e, v| match (v.as_bool(), flip_pitch(w, e)) {
            (Some(b), Some(p)) if b == p => Ok(()),
            _ => Err(format!("_flipPitch {v}: a prefab constant")),
        }),
    }
}

/// port: MountedWeapon.GetZeroInWorldAngles
#[crate::probe::hit]
fn zero_in_world_angles(world: &World, e: Entity) -> (f32, f32) {
    turret_angle_to_world_angle(world, e, 0.0, 0.0)
}

/// port: MountedWeapon.TurretAngleToWorldAngle — the turret-space aim (`_flipPitch` negates
/// pitch) through `transform`, as world yaw/pitch degrees.
#[crate::probe::hit]
pub(super) fn turret_angle_to_world_angle(world: &World, e: Entity, turret_yaw: f32, turret_pitch: f32) -> (f32, f32) {
    let num = if flip_pitch(world, e).unwrap_or(false) { -1.0 } else { 1.0 };
    let dir = u::rotate(u::euler(rsf_physics::v3(-turret_pitch * num, turret_yaw, 0.0)), u::FORWARD);
    let rot = crate::children::parenting::world_pose(world, e).map_or_else(|| crate::entity::bounds::transform_rotation(world, e), |(_, r)| r);
    let f = u::normalized_v(u::rotate(rot, dir));
    // Mathf.Atan2/Asin are Math's double fns cast to float
    let yaw = (f.x as f64).atan2(f.z as f64) as f32;
    let pitch = -((f.y as f64).asin() as f32);
    (yaw * 57.29578, pitch * 57.29578)
}

/// port: MountedWeapon.UpdateClient — `Snapshot` = {time since `_startTime`, `_worldYaw`,
/// `_worldPitch`, force}, sent at once (`SV_SyncVarSend`).
#[crate::probe::hit]
pub fn update_client(world: &mut World, e: Entity, force: bool) {
    let now = crate::sim::realtime(world);
    let Some(mut a) = world.get_mut::<Aim>(e) else { return };
    let time = now - a.start;
    a.sent = Some(time);
    let a = *a;
    let snap = ServersideMountedWeaponSnapshot { time, pitch: a.pitch, yaw: a.yaw, force };
    let Ok(value) = snap.to_bytes() else { return };
    crate::entity::sync_vars::send_value(world, e, SNAPSHOT_VAR, value);
}

/// port: MountedWeapon.UpdateAttachedWeapon for `_weapon` and, with `HasSecondWeapon`,
/// `_weapon2`: `ItemManager.Create(def, 1)` and `TryAddWeaponToTurret` each, then the turret's
/// `Reserved15` and network update.
#[crate::probe::hit]
pub fn attach_weapons(world: &mut World, e: Entity) {
    let mut guns = Vec::new();
    for (name, attach) in weapons(world, e) {
        let Some(itemid) = world.resource::<ItemDefinitions>().by_name(&name).map(|d| d.itemid) else { continue };
        let Some(item) = crate::item_create::create(world, itemid, 1) else { continue };
        if let Some(&held) = world.resource::<NetIndex>().0.get(&NetId(item.held_entity)) {
            world.entity_mut(held).insert(SpawnedBy(e));
            add_to_turret(world, held, e, &attach);
        }
        guns.push(item);
    }
    let attached = !guns.is_empty();
    world.entity_mut(e).insert(MountedGuns(guns));
    crate::base::flags::set_local(world, e, RESERVED15, attached);
    world.entity_mut(e).insert(NetworkDirty);
}

/// port: AutoTurret.TryAddWeaponToTurret (+ UpdateAttachedWeapon's zeroed local position): out
/// of Limbo, `Disabled` off, parented to the turret's attach bone, `SetGenericVisible(true)`
/// (Reserved8) and `SetLightsOn(true)` (Reserved5). Gotcha: the twin guns' local rotation
/// (`Inverse(attach.rotation) * LookRotation(…)`) is ~1e-5° off identity in vanilla; ours is identity.
#[crate::probe::hit]
fn add_to_turret(world: &mut World, gun: Entity, turret: Entity, attach: &str) {
    let Some((id, group)) = world.get::<Networkable>(turret).map(|n| (n.id, n.group)) else { return };
    let bone = world.resource::<StringPool>().get(attach);
    let Some(mut h) = world.get_mut::<Held>(gun) else { return };
    let was = h.owner.replace(id);
    h.bone = bone;
    h.flags = (h.flags & !entity_flags::DISABLED) | RESERVED5 | RESERVED8;
    crate::children::links::relink_ids(world, gun, was, Some(id));
    let local = Parented { parent: turret, bone, local_pos: rsf_physics::v3(0.0, 0.0, 0.0), local_rot: rsf_physics::quat(0.0, 0.0, 0.0, 1.0) };
    world.entity_mut(gun).insert(local);
    if let Some(g) = group {
        crate::entity::groups::switch_group(world, gun, g);
    }
    crate::entity::held::set_limit_networking(world, gun, false);
    world.entity_mut(gun).insert(NetworkDirty);
}
