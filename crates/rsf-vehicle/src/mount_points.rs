//! `BaseVehicle`'s mount points: spawning and restoring seats, counting riders, mounting, and
//! transfer protection; `BaseHelicopter`'s seeker registration; the families' `OnFlagsChanged`
//! forwarders. Seat entities and transforms are the engine's ([`SeatEnv`]).

use crate::entity::enable_saving;
use crate::math::{Quat, V3};
use crate::mountable::{MountEnv, MountPoint};

/// One `MountPointInfo` (prefab fields; `mountable` is live).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct MountPointInfo {
    pub is_driver: bool,
    pub pos: V3,
    pub rot: V3,
    pub bone: String,
    pub prefab: String,
    pub mountable: Option<u64>,
}

/// `pendingLoad.mountPoints` entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SavedMountPoint {
    pub index: i32,
    pub mountable_id: u64,
}

pub trait SeatEnv: MountEnv {
    /// `mountable.GetMounted()`: the rider's net id.
    fn get_mounted(&mut self, mountable: u64) -> Option<u64>;
    /// `BaseEntity.DisableTransferProtection()` (the base class's, on `ent` only).
    fn base_disable_transfer_protection(&mut self, ent: u64);
    /// `mountable.DisableTransferProtection()` (virtual: a seat's is [`mountable_disable_transfer_protection`]).
    fn disable_transfer_protection(&mut self, ent: u64);
    /// `MountEligable(player)` (virtual).
    fn mount_eligable(&mut self, ent: u64, player: u64) -> bool;
    /// `GetIdealMountPointFor(player)`
    fn ideal_mount_point_for(&mut self, ent: u64, player: u64) -> Option<u64>;
    /// `BaseMountable.AttemptMount(player, doMountChecks)` on `mountable` (the base class's when it
    /// is the vehicle itself).
    fn mountable_attempt_mount(&mut self, mountable: u64, player: u64, do_mount_checks: bool);
    /// `player.GetMountedVehicle()`
    fn mounted_vehicle(&mut self, player: u64) -> Option<u64>;
    /// `PlayerMounted(player, seat)` (virtual).
    fn player_mounted(&mut self, ent: u64, player: u64, seat: u64);
    /// `Quaternion.Euler(rot) * Vector3.forward`
    fn euler_forward(&mut self, rot: V3) -> V3;
    /// `model.FindBone(bone).transform.position`
    fn bone_position(&mut self, ent: u64, bone: &str) -> V3;
    /// `transform.TransformDirection(v)`
    fn transform_direction(&mut self, ent: u64, v: V3) -> V3;
    /// `Quaternion.LookRotation(forward, up)`
    fn look_rotation(&mut self, forward: V3, up: V3) -> Quat;
    /// An entity's `enableSaving`.
    fn saving_enabled(&mut self, ent: u64) -> bool;
    /// `entity.Kill()`
    fn kill_entity(&mut self, ent: u64);
    /// `UpdateMountFlags()`
    fn update_vehicle_mount_flags(&mut self, ent: u64);
    /// `base.ServerInit()`, then `rigidBody.centerOfMass = com.localPosition`.
    fn heli_base_init(&mut self, ent: u64);
    /// `SeekerTarget.SetSeekerTarget(ent, strength)` (`None`: OFF).
    fn set_seeker_target(&mut self, ent: u64, strength: Option<&'static str>);
}

/// port: BaseVehicle.NumMounted()
pub fn num_mounted(env: &mut dyn SeatEnv, ent: u64) -> i32 {
    if !env.has_mount_points(ent) {
        return i32::from(env.any_mounted(ent));
    }
    let mps: Vec<MountPoint> = env.mount_points(ent);
    mps.iter().filter_map(|m| m.mountable).filter(|&m| env.get_mounted(m).is_some()).count() as i32
}

/// port: BaseVehicle.GetMountedPlayers
pub fn get_mounted_players(env: &mut dyn SeatEnv, ent: u64, players: &mut Vec<u64>) {
    if env.has_mount_points(ent) {
        for m in env.mount_points(ent).into_iter().filter_map(|m| m.mountable) {
            if let Some(p) = env.get_mounted(m) {
                players.push(p);
            }
        }
        return;
    }
    if let Some(p) = env.get_mounted(ent) {
        players.push(p);
    }
}

/// port: BaseVehicle.DisableTransferProtectionIfEmpty()
pub fn disable_transfer_protection_if_empty(env: &mut dyn SeatEnv, ent: u64) {
    if !env.has_driver(ent) {
        env.disable_transfer_protection(ent);
    }
}

/// port: BaseMountable.DisableTransferProtection()
pub fn mountable_disable_transfer_protection(env: &mut dyn SeatEnv, ent: u64) {
    env.base_disable_transfer_protection(ent);
    if let Some(p) = env.get_mounted(ent)
        && env.is_transfer_protected(p)
    {
        env.disable_transfer_protection(p);
    }
}

/// port: BaseVehicle.DisableTransferProtection()
pub fn vehicle_disable_transfer_protection(env: &mut dyn SeatEnv, ent: u64) {
    mountable_disable_transfer_protection(env, ent);
    for m in env.mount_points(ent).into_iter().filter_map(|m| m.mountable) {
        if env.is_transfer_protected(m) {
            env.disable_transfer_protection(m);
        }
    }
}

/// port: BaseVehicle.AttemptMount(BasePlayer,Boolean)
pub fn attempt_mount(env: &mut dyn SeatEnv, ent: u64, player: u64, do_mount_checks: bool) {
    if env.get_mounted(ent).is_some() || !env.mount_eligable(ent, player) {
        return;
    }
    let Some(seat) = env.ideal_mount_point_for(ent, player) else {
        return;
    };
    env.mountable_attempt_mount(seat, player, do_mount_checks);
    if env.mounted_vehicle(player) == Some(ent) {
        env.player_mounted(ent, player, seat);
    }
}

/// port: BaseVehicle.SpawnMountPoint(MountPointInfo,Model) — the not-a-mountable error log is
/// not ported.
pub fn spawn_mount_point(env: &mut dyn SeatEnv, ent: u64, enable_saving_flag: bool, mp: &mut MountPointInfo) -> Option<u64> {
    if mp.mountable.is_some() {
        return mp.mountable;
    }
    let mut forward = env.euler_forward(mp.rot);
    let mut pos = mp.pos;
    let mut up = [0.0, 1.0, 0.0];
    if !mp.bone.is_empty() {
        let b = env.bone_position(ent, &mp.bone);
        pos = crate::math::add(b, env.transform_direction(ent, mp.pos));
        forward = env.transform_direction(ent, forward);
        up = env.up(ent);
    }
    let rot = env.look_rotation(forward, up);
    let e = env.create_entity(&mp.prefab, pos, rot);
    let Some(m) = e.filter(|&e| env.is_a(e, "BaseMountable")) else {
        if let Some(e) = e {
            env.kill_entity(e);
        }
        return None;
    };
    let mut saving = env.saving_enabled(m);
    if enable_saving_flag != saving {
        enable_saving(env, m, &mut saving, enable_saving_flag);
    }
    if mp.bone.is_empty() {
        env.set_parent_bone(m, Some(ent), 0, false, false);
    } else {
        crate::entity::set_parent(env, m, Some(ent), &mp.bone, true, true);
    }
    env.spawn(m);
    mp.mountable = Some(m);
    Some(m)
}

/// port: BaseVehicle.CheckAndSpawnMountPoints() — `pending`: `pendingLoad?.mountPoints` (taken:
/// `pendingLoad` is disposed); the loaded-seat error logs are not ported.
pub fn check_and_spawn_mount_points(env: &mut dyn SeatEnv, ent: u64, enable_saving_flag: bool, mount_points: &mut [MountPointInfo], pending: Option<Vec<SavedMountPoint>>) {
    for p in pending.unwrap_or_default() {
        let Some(m) = env.entity_ref(p.mountable_id, "BaseMountable") else {
            continue;
        };
        let Some(info) = usize::try_from(p.index).ok().and_then(|i| mount_points.get_mut(i)) else {
            env.kill_entity(m);
            continue;
        };
        if let Some(old) = info.mountable {
            env.kill_entity(old);
        }
        info.mountable = Some(m);
        let mut saving = env.saving_enabled(m);
        if !saving {
            enable_saving(env, m, &mut saving, true);
        }
    }
    for mp in mount_points.iter_mut() {
        spawn_mount_point(env, ent, enable_saving_flag, mp);
    }
    env.update_vehicle_mount_flags(ent);
}

/// port: BaseHelicopter.ServerInit() — then a MEDIUM seeker target.
pub fn heli_server_init(env: &mut dyn SeatEnv, ent: u64) {
    env.heli_base_init(ent);
    env.set_seeker_target(ent, Some("MEDIUM"));
}

/// port: BaseHelicopter.DoServerDestroy() — the seeker target off, then `base.DoServerDestroy`.
pub fn heli_do_server_destroy(env: &mut dyn SeatEnv, ent: u64) {
    env.set_seeker_target(ent, None);
    crate::mountable::mountable_do_server_destroy(env, ent);
}
