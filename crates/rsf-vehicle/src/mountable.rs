//! `BaseMountable`, `BaseVehicle` and `GroundVehicle` methods every family inherits. Seats, bodies
//! and effects are the engine's ([`MountEnv`]).


use crate::entity::{EntityEnv, damage};
use crate::math::{V3, add, inverse_lerp, lerp};
use crate::{Vehicle, flags};

/// One `allMountPoints` entry: its `mountable`'s net id and `isDriver`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MountPoint {
    pub mountable: Option<u64>,
    pub is_driver: bool,
}

pub trait MountEnv: EntityEnv {
    /// `_mounted` when it `IsValid()`: its net id.
    fn mounted_valid(&mut self, ent: u64) -> Option<u64>;
    /// The base class's `DoServerDestroy()` / `Spawn()` (the next one up the chain).
    fn base_do_server_destroy(&mut self, ent: u64);
    fn base_spawn(&mut self, ent: u64);
    /// `BaseVehicle.SpawnSubEntities()`
    fn spawn_sub_entities(&mut self, ent: u64);
    /// `BaseVehicle.IsMoving()`
    fn is_moving(&mut self, ent: u64) -> bool;
    /// `aiInputProvider != null`
    fn has_ai_input(&mut self, ent: u64) -> bool;
    /// `BaseVehicle.HasMountPoints()`
    fn has_mount_points(&mut self, ent: u64) -> bool;
    /// `allMountPoints`
    fn mount_points(&mut self, ent: u64) -> Vec<MountPoint>;
    /// `BaseMountable.AnyMounted()` on `ent` itself (not the vehicle's override).
    fn mountable_any_mounted(&mut self, ent: u64) -> bool;
    /// The rigid body: `Some(isKinematic)`; `None`: no body.
    fn body_kinematic(&mut self, ent: u64) -> Option<bool>;
    /// `rigidBody.AddExplosionForce(force, position, radius, upwardsModifier)`
    fn add_explosion_force(&mut self, ent: u64, force: f32, pos: V3, radius: f32, upwards: f32);
    /// `transform.up`
    fn up(&mut self, ent: u64) -> V3;
    /// `Effect.server.Run(path, pos, normal)`
    fn run_effect(&mut self, path: &str, pos: V3, normal: V3);
    /// `GroundVehicle.ProcessCollision(collision, rigidBody)` for the engine's collision.
    fn process_collision(&mut self, ent: u64, collision: u64);
}

/// port: BaseMountable.Save(SaveInfo) — `baseMountable.mounted` for a network save.
pub fn mountable_save(env: &mut dyn MountEnv, ent: u64, for_disk: bool) -> Option<u64> {
    if for_disk { None } else { env.mounted_valid(ent) }
}

/// port: BaseVehicle.get_IsMovingOrOn()
pub fn is_moving_or_on(env: &mut dyn MountEnv, v: &Vehicle) -> bool {
    env.is_moving(v.id) || v.flags & flags::ON != 0
}

/// port: BaseVehicle.HasDriverSlow()
pub fn has_driver_slow(env: &mut dyn MountEnv, ent: u64) -> bool {
    if env.has_ai_input(ent) {
        return true;
    }
    if env.has_mount_points(ent) {
        if !env.any_mounted(ent) {
            return false;
        }
        for mp in env.mount_points(ent) {
            if let Some(m) = mp.mountable
                && mp.is_driver
                && env.mountable_any_mounted(m)
            {
                return true;
            }
        }
        return false;
    }
    env.mountable_any_mounted(ent)
}

/// port: BaseVehicle.MaxMounted()
pub fn max_mounted(env: &mut dyn MountEnv, ent: u64) -> i32 {
    if !env.has_mount_points(ent) {
        return 1;
    }
    env.mount_points(ent).iter().filter(|m| m.mountable.is_some()).count() as i32
}

/// port: BaseVehicle.Spawn()
pub fn vehicle_spawn(env: &mut dyn MountEnv, ent: u64) {
    env.base_spawn(ent);
    if !env.is_loading_save() {
        env.spawn_sub_entities(ent);
    }
}

/// `explosionForceMultiplier`, `explosionForceMax` (prefab fields).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ExplosionForce {
    pub multiplier: f32,
    pub max: f32,
}

impl Default for ExplosionForce {
    fn default() -> Self {
        Self { multiplier: 100.0, max: 10000.0 }
    }
}

/// port: BaseVehicle.DoExplosionForce(HitInfo) — `damage_types`: `info.damageTypes`, `hit_pos`:
/// `info.HitPositionWorld`.
pub fn do_explosion_force(env: &mut dyn MountEnv, ent: u64, cfg: ExplosionForce, damage_types: &[f32], hit_pos: V3) {
    if env.is_dead(ent) || env.is_transfer_protected(ent) || env.body_kinematic(ent) != Some(false) {
        return;
    }
    let get = |i: usize| damage_types.get(i).copied().unwrap_or(0.0);
    let num = (get(damage::EXPLOSION) as f64 + get(damage::ANTI_VEHICLE) as f64 * 0.5) as f32;
    if num > 3.0 {
        let force = ((num as f64 * cfg.multiplier as f64) as f32).min(cfg.max);
        env.add_explosion_force(ent, force, hit_pos, 1.0, 2.5);
    }
}

/// port: BaseVehicle.Hurt(HitInfo) — the explosion push, then the base hurt (`base_hurt`: the
/// engine's `BaseCombatEntity.Hurt(info)`).
pub fn vehicle_hurt(env: &mut dyn MountEnv, ent: u64, cfg: ExplosionForce, damage_types: &[f32], hit_pos: V3, base_hurt: impl FnOnce(&mut dyn MountEnv)) {
    do_explosion_force(env, ent, cfg, damage_types, hit_pos);
    base_hurt(env);
}

/// port: BaseVehicle.Load(LoadInfo) — a disk load's `baseVehicle` moves into `pendingLoad` (the
/// old one dropped: `Dispose`).
pub fn vehicle_load<T>(pending_load: &mut Option<T>, msg_base_vehicle: &mut Option<T>, from_disk: bool) {
    if from_disk && msg_base_vehicle.is_some() {
        *pending_load = msg_base_vehicle.take();
    }
}

/// port: BaseVehicle.TryShowCollisionFX(Vector3,GameObjectRef) — `effect`: the ref's
/// `resourcePath` when `isValid`.
pub fn try_show_collision_fx(env: &mut dyn MountEnv, ent: u64, next_fx_time: &mut f32, contact: V3, effect: Option<&str>) {
    let now = env.time();
    if now < *next_fx_time {
        return;
    }
    *next_fx_time = now + 0.25;
    if let Some(path) = effect {
        let p = env.position(ent);
        let d = [(p[0] - contact[0]) * 0.25, (p[1] - contact[1]) * 0.25, (p[2] - contact[2]) * 0.25];
        let up = env.up(ent);
        env.run_effect(path, add(contact, d), up);
    }
}

/// port: BaseVehicle.TryShowCollisionFX(Collision,GameObjectRef) — `first_contact`:
/// `collision.GetContact(0).point`.
pub fn try_show_collision_fx_at_contact(env: &mut dyn MountEnv, ent: u64, next_fx_time: &mut f32, first_contact: V3, effect: Option<&str>) {
    try_show_collision_fx(env, ent, next_fx_time, first_contact, effect);
}

/// port: BaseVehicle.TryShowCollisionFX(Collision) — `collision_fx`: `GetCollisionFX()`'s path
/// when valid (virtual).
pub fn try_show_collision_fx_default(env: &mut dyn MountEnv, ent: u64, next_fx_time: &mut f32, first_contact: V3, collision_fx: Option<&str>) {
    try_show_collision_fx_at_contact(env, ent, next_fx_time, first_contact, collision_fx);
}

/// `GroundVehicle`'s collision damage state and prefab fields.
#[derive(Debug, Clone, PartialEq)]
pub struct GroundCollision {
    pub min_force: f32,
    pub max_force: f32,
    pub multiplier: f32,
    /// `Dictionary` in insertion order (it is only ever cleared, so that is its enumeration order).
    pub damage_since_last_tick: Vec<(u64, f32)>,
    /// `timeSinceDragModSet`'s origin.
    pub drag_mod_set: f32,
    pub drag_mod: f32,
    pub drag_mod_duration: f32,
    pub next_damage_time: f32,
    /// `Velocity`, VehicleFixedUpdate's.
    pub velocity: V3,
    /// This tick deals `damage_since_last_tick`.
    pub due: bool,
}

impl Default for GroundCollision {
    fn default() -> Self {
        Self {
            min_force: 20000.0,
            max_force: 2_500_000.0,
            multiplier: 1.0,
            damage_since_last_tick: Vec::new(),
            drag_mod_set: 0.0,
            drag_mod: 0.0,
            drag_mod_duration: 0.0,
            next_damage_time: 0.0,
            velocity: [0.0; 3],
            due: false,
        }
    }
}

/// port: GroundVehicle.SetTempDrag
pub fn set_temp_drag(g: &mut GroundCollision, now: f32, drag: f32, duration: f32) {
    (g.drag_mod, g.drag_mod_set, g.drag_mod_duration) = (drag.clamp(0.0, 1000.0), now, duration);
}

/// port: GroundVehicle.ServerInit() — past `base.ServerInit`: `timeSinceDragModSet = float.MaxValue`.
pub fn ground_server_init(now: f32, g: &mut GroundCollision) {
    g.drag_mod_set = now - f32::MAX;
}

/// port: GroundVehicle.GetFuelSystem() — `engineController?.FuelSystem`.
pub fn ground_fuel_system(v: &Vehicle) -> Option<&crate::fuel::FuelSystem> {
    v.kind.has_controller().then_some(&v.fuel)
}

/// port: GroundVehicle.OnCollisionEnter(Collision)
pub fn ground_on_collision_enter(env: &mut dyn MountEnv, ent: u64, collision: u64) {
    env.process_collision(ent, collision);
}

/// port: GroundVehicle.QueueCollisionDamage(BaseEntity,Single)
pub fn queue_collision_damage(g: &mut GroundCollision, hit: u64, force_magnitude: f32) -> f32 {
    let num = inverse_lerp(g.min_force, g.max_force, force_magnitude);
    if num > 0.0 {
        let num2 = (lerp(1.0, 200.0, num) as f64 * g.multiplier as f64) as f32;
        match g.damage_since_last_tick.iter_mut().find(|(e, _)| *e == hit) {
            Some((_, d)) if *d < num2 => *d = num2,
            Some(_) => {}
            None => g.damage_since_last_tick.push((hit, num2)),
        }
    }
    num
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn collision_damage_keeps_the_largest() {
        let mut g = GroundCollision::default();
        assert_eq!(queue_collision_damage(&mut g, 7, 10.0), 0.0);
        assert!(g.damage_since_last_tick.is_empty());
        queue_collision_damage(&mut g, 7, 2_500_000.0);
        queue_collision_damage(&mut g, 7, 100_000.0);
        assert_eq!(g.damage_since_last_tick, vec![(7, 200.0)]);
    }

    #[test]
    fn load_takes_a_disk_message_only() {
        let (mut pending, mut msg) = (Some(1), Some(2));
        vehicle_load(&mut pending, &mut msg, false);
        assert_eq!((pending, msg), (Some(1), Some(2)));
        vehicle_load(&mut pending, &mut msg, true);
        assert_eq!((pending, msg), (Some(2), None));
    }
}
