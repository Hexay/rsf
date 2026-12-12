//! SamSite targeting: ServerInit's target-type statics and TargetScan invoke, the scan, FixedUpdate's
//! aim, WeaponTick's volleys, Save's aimDir. Power and outputs: rsf-io `device::sam`. Targets and
//! what ours can't yet evaluate: `targets`. Plan and gaps: research/io-handover.md (fix-io15b notes: git history).

pub mod aim;
pub mod heal;
pub mod rig;
pub mod scan;
mod schedule;
pub mod targets;
mod vector_fields;
pub mod velocity;
mod weapon;

use bevy_ecs::prelude::*;
use rsf_physics::Vec3;
use rsf_proto::generated::protobuf::{Entity as ProtoEntity, SAMSite};
use rsf_proto::generated::unityengine::Vector3;

pub use aim::fixed_update;
pub use schedule::{run_invoke, update};
use targets::TargetKind;

/// `SamSite.SamTargetType`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TargetType {
    pub scan_radius: f32,
    pub speed_multiplier: f32,
    pub time_between_bursts: f32,
    pub apply_aim_error: bool,
}

/// `targetTypeUnknown/Vehicle/Missile/Drone`: statics every ServerInit replaces (the last wins).
#[derive(Resource, Debug, Clone, Copy)]
pub struct TargetTypes {
    pub unknown: TargetType,
    pub vehicle: TargetType,
    pub missile: TargetType,
    pub drone: TargetType,
}

impl TargetTypes {
    pub fn of(&self, k: TargetKind) -> TargetType {
        match k {
            TargetKind::Unknown => self.unknown,
            TargetKind::Vehicle => self.vehicle,
            TargetKind::Missile => self.missile,
            TargetKind::Drone => self.drone,
        }
    }
}

/// One SAM's targeting state (vanilla's fields; times on [`time`]).
#[derive(Component, Debug, Clone)]
pub struct Sam {
    pub static_respawn: bool,
    pub current_target: Option<Entity>,
    /// `mostRecentTargetType`: the object it held (a later ServerInit's statics don't reach it).
    most_recent: Option<TargetType>,
    pub current_aim_dir: Vec3,
    last_target_visible: f32,
    lock_on_time: f32,
    last_ammo_count: i32,
    current_tube: i32,
    fired_count: i32,
    reload_volley_finish: f32,
    /// `sinceLastRocketFired`'s start (a default TimeSince: 0).
    last_rocket: f32,
}

/// `Time.time`.
pub fn time(world: &World) -> f32 {
    crate::determinism::start::time(world)
}

/// A `samsite.*` float ServerVar (GetFloat of its text), `def` when unset.
fn convar(world: &World, name: &str, def: f32) -> f32 {
    let v = world.get_resource::<crate::conn::convars::ConsoleVars>().and_then(|v| v.get(name));
    v.and_then(rsf_vectors::cs_parse::single).unwrap_or(def)
}

fn field_f32(world: &World, e: Entity, name: &str) -> Option<f32> {
    crate::deployable::ctx::prefab(world, e)?.io.as_ref()?.get(name)?.as_f64().map(|v| v as f32)
}

fn field_str(world: &World, e: Entity, name: &str) -> Option<String> {
    crate::deployable::ctx::prefab(world, e)?.io.as_ref()?.get(name)?.as_str().map(str::to_owned)
}

/// `tubes`' transform names ("Transform:Tube 1" → "Tube 1").
fn tube_names(world: &World, e: Entity) -> Vec<String> {
    let Some(list) = crate::deployable::ctx::prefab(world, e).and_then(|p| p.io.as_ref()?.get("tubes")?.as_array().cloned()) else { return Vec::new() };
    list.iter().filter_map(|v| v.as_str()).map(|s| s.strip_prefix("Transform:").unwrap_or(s).to_owned()).collect()
}

fn field_bool(world: &World, e: Entity, name: &str) -> bool {
    crate::deployable::ctx::prefab(world, e).and_then(|p| p.io.as_ref()?.get(name)?.as_bool()).unwrap_or(false)
}

/// Every entity's ServerInit part: the target lists, and a SAM's own.
pub fn server_init(world: &mut World, e: Entity) {
    targets::server_init(world, e);
    if crate::deployable::ctx::is(world, e, "SamSite") {
        server_init_sam(world, e);
    }
}

/// port: SamSite.ServerInit — the statics from this SAM's radii, `ClearTarget`, the TargetScan
/// invoke, `currentAimDir = forward` (Load reads no aimDir). The inventory callback is rsf-io's
/// ammo mirror (`io::device::poll`).
#[crate::probe::hit]
fn server_init_sam(world: &mut World, e: Entity) {
    let vehicle = field_f32(world, e, "vehicleScanRadius").unwrap_or(150.0);
    let missile = field_f32(world, e, "missileScanRadius").unwrap_or(225.0);
    let t = |scan_radius, speed_multiplier, time_between_bursts, apply_aim_error| TargetType { scan_radius, speed_multiplier, time_between_bursts, apply_aim_error };
    let types = TargetTypes { unknown: t(vehicle, 1.0, 5.0, true), vehicle: t(vehicle, 1.0, 5.0, true), missile: t(missile, 2.25, 3.5, true), drone: t(vehicle, 2.25, 5.0, false) };
    world.insert_resource(types);
    let (_, rot) = crate::entity::bounds::world_frame(world, e);
    let mut forward = crate::math::unity::rotate(rot, crate::math::unity::FORWARD);
    // Gotcha: a live save (window, vector pre) holds the running currentAimDir; a disk load restarts at forward
    if world.get_resource::<crate::gather::pins::SpawnPins>().is_some_and(|p| p.live_save)
        && let Some(a) = world.get::<crate::persist::load::SavedRecord>(e).and_then(|r| r.0.sam_site.as_ref().map(|s| rsf_physics::v3(s.aim_dir.x, s.aim_dir.y, s.aim_dir.z)))
    {
        forward = a;
    }
    let sam = Sam {
        static_respawn: field_bool(world, e, "staticRespawn"),
        current_target: None,
        most_recent: Some(types.unknown),
        current_aim_dir: forward,
        last_target_visible: 0.0,
        lock_on_time: 0.0,
        last_ammo_count: 0,
        current_tube: 0,
        fired_count: 0,
        reload_volley_finish: 0.0,
        last_rocket: 0.0,
    };
    world.entity_mut(e).insert(sam);
    let prefab = world.get::<crate::entity::Networkable>(e).map(|n| n.prefab_id);
    let tubes = tube_names(world, e);
    if let Some(r) = prefab.and_then(|p| rig::build(world, p, &tubes)) {
        world.entity_mut(e).insert(r);
    }
    scan::clear_target(world, e);
    schedule::server_init(world, e);
}

/// DoServerDestroy: off the target lists and the own schedule.
pub fn on_kill(world: &mut World, e: Entity) {
    targets::on_kill(world, e);
    schedule::forget(world, e);
}

/// port: SamSite.Save — `samSite.aimDir` (every save).
#[crate::probe::hit]
pub fn save(world: &World, e: Entity, msg: &mut ProtoEntity) {
    if let Some(s) = world.get::<Sam>(e) {
        let a = s.current_aim_dir;
        msg.sam_site = Some(Box::new(SAMSite { aim_dir: Vector3 { x: a.x, y: a.y, z: a.z } }));
    }
}

/// `currentTarget` set (rsf-io's `has_target`).
pub fn has_target(world: &World, e: Entity) -> bool {
    world.get::<Sam>(e).is_some_and(|s| s.current_target.is_some())
}
