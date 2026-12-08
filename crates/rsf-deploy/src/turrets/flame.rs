//! `FlameTurret`: a 0.1 s sweep (45°/s idle, 180°/s triggered) between ±`arc`, a think from its
//! work queue that triggers on a seen player (with fuel) for `triggeredDuration`, and the flame:
//! a sphere cast along the aim, radius damage at the hit and at the nozzle, fireballs 1–2 s apart.

use super::{CachedPrivilege, TRIGGERED, TurretEnv, add, occupants, scale, sees_player, set_flag_scoped, sub};
use crate::env::traced;

/// `Physics.SphereCast` mask of the flame, the hit's radius-damage mask, the nozzle's.
pub const FLAME_MASK: i32 = 1218652417;
pub const HIT_DAMAGE_MASK: i32 = 2230272;
pub const NOZZLE_DAMAGE_MASK: i32 = 133120;

/// A flame turret prefab's fields.
#[derive(Debug, Clone, PartialEq)]
pub struct FlameDef {
    pub arc: f32,
    pub triggered_duration: f32,
    pub flame_range: f32,
    pub flame_radius: f32,
    pub fuel_per_sec: f32,
    /// `damagePerSec`: (DamageType, amount).
    pub damage_per_sec: Vec<(i32, f32)>,
    pub triggered_effect: String,
    pub fireball_prefab: String,
}

impl Default for FlameDef {
    fn default() -> Self {
        Self {
            arc: 45.0,
            triggered_duration: 5.0,
            flame_range: 7.0,
            flame_radius: 4.0,
            fuel_per_sec: 1.0,
            damage_per_sec: Vec::new(),
            triggered_effect: String::new(),
            fireball_prefab: String::new(),
        }
    }
}

/// A flame turret's server state.
#[derive(Debug, Clone, PartialEq)]
pub struct FlameTurret {
    pub id: u64,
    pub def: FlameDef,
    pub flags: i32,
    pub turn_dir: i32,
    pub aim_dir: [f32; 3],
    pub last_movement_update: f32,
    pub next_fireball_time: f32,
    pub triggered_time: f32,
    pub last_server_think: f32,
    /// `triggerCheckRate`
    pub trigger_check_rate: f32,
    pub next_trigger_check_time: f32,
    pub privilege: CachedPrivilege,
    pub pending_fuel: f32,
}

impl FlameTurret {
    pub fn new(id: u64, def: FlameDef) -> Self {
        Self {
            id,
            def,
            flags: 0,
            turn_dir: 1,
            aim_dir: [0.0; 3],
            last_movement_update: 0.0,
            next_fireball_time: 0.0,
            triggered_time: 0.0,
            last_server_think: 0.0,
            trigger_check_rate: 2.0,
            next_trigger_check_time: 0.0,
            privilege: CachedPrivilege::default(),
            pending_fuel: 0.0,
        }
    }

    /// `FlameTurret.IsTriggered`
    pub fn is_triggered(&self) -> bool {
        self.flags & TRIGGERED != 0
    }
}

/// What the flame ports ask besides [`TurretEnv`].
pub trait FlameEnv: TurretEnv {
    /// `inventory.GetSlot(0).amount` (none: empty).
    fn fuel_slot(&mut self, turret: u64) -> Option<i32>;
    /// `slot.UseItem(n)` + `Analytics.Azure.AddPendingItems(…, "flame_turret")`.
    fn use_fuel_item(&mut self, turret: u64, n: i32);
    /// `updateFlameTurretQueueServer.Add(turret)`
    fn queue_add(&mut self, turret: u64);
    /// `StorageContainer.ServerInit` (the base chain).
    fn base_server_init(&mut self, turret: u64);
    /// `InvokeRepeating(MovementUpdate, delay, repeat)`
    fn invoke_repeating_movement(&mut self, turret: u64, delay: f32, repeat: f32);
    /// `transform.TransformDirection(Quaternion.Euler(aim) * Vector3.forward)`
    fn aim_direction(&mut self, turret: u64, aim: [f32; 3]) -> [f32; 3];
    /// `Physics.SphereCast(ray, radius, out hit, max, mask)`: (point, distance).
    fn sphere_cast(&mut self, origin: [f32; 3], dir: [f32; 3], radius: f32, max: f32, mask: i32) -> Option<([f32; 3], f32)>;
    /// `DamageUtil.RadiusDamage(turret, LookupPrefab(), pos, min, max, damage, mask, los)`;
    /// `radii` = (min, max).
    fn radius_damage(&mut self, turret: u64, pos: [f32; 3], radii: (f32, f32), damage: &[(i32, f32)], mask: i32, los: bool);
    /// `GameManager.server.CreateEntity(path, pos)`; `creatorEntity = turret`; `Spawn()`.
    fn spawn_fireball(&mut self, turret: u64, path: &str, pos: [f32; 3]);
}

/// port: FlameTurret.GetSpinSpeed
pub fn get_spin_speed(env: &mut dyn FlameEnv, t: &FlameTurret) -> f32 {
    traced(env, "FlameTurret.GetSpinSpeed", t.id, &[], |_| if t.is_triggered() { 180.0 } else { 45.0 })
}

/// port: FlameTurret.GetFuelAmount
pub fn get_fuel_amount(env: &mut dyn FlameEnv, t: &FlameTurret) -> i32 {
    traced(env, "FlameTurret.GetFuelAmount", t.id, &[], |env| match env.fuel_slot(t.id) {
        Some(n) if n >= 1 => n,
        _ => 0,
    })
}

/// port: FlameTurret.HasFuel
pub fn has_fuel(env: &mut dyn FlameEnv, t: &FlameTurret) -> bool {
    traced(env, "FlameTurret.HasFuel", t.id, &[], |env| get_fuel_amount(env, t) > 0)
}

/// port: FlameTurret.MovementUpdate — the sweep turns at ±arc (clamped there).
pub fn movement_update(env: &mut dyn FlameEnv, t: &mut FlameTurret) {
    traced(env, "FlameTurret.MovementUpdate", t.id, &[], |env| {
        let now = env.realtime();
        let dt = now - t.last_movement_update;
        t.last_movement_update = env.realtime();
        let td = t.turn_dir as f32;
        let speed = get_spin_speed(env, t);
        t.aim_dir = add(t.aim_dir, [0.0 * td, dt * speed * td, 0.0 * td]);
        let arc = t.def.arc;
        if t.aim_dir[1] >= arc || t.aim_dir[1] <= -arc {
            t.turn_dir *= -1;
            t.aim_dir[1] = rsf_unity::mathf::clamp(t.aim_dir[1], -arc, arc);
        }
        env.queue_add(t.id);
    })
}

/// port: FlameTurret.ServerInit
pub fn server_init(env: &mut dyn FlameEnv, t: &FlameTurret) {
    traced(env, "FlameTurret.ServerInit", t.id, &[], |env| {
        env.base_server_init(t.id);
        env.invoke_repeating_movement(t.id, 0.0, 0.1);
    })
}

/// port: FlameTurret.UpdateFlameTurretWorkQueue.RunJob
pub fn run_job(env: &mut dyn FlameEnv, t: &mut FlameTurret) {
    traced(env, "FlameTurret.UpdateFlameTurretWorkQueue.RunJob", t.id, &[], |env| {
        if env.queue_should_add(t.id) {
            server_think(env, t);
        }
    })
}

/// port: FlameTurret.SetTriggered — Reserved4 only with fuel (the time too).
pub fn set_triggered(env: &mut dyn FlameEnv, t: &mut FlameTurret, triggered: bool) {
    traced(env, "FlameTurret.SetTriggered", t.id, &[("triggered", triggered.into())], |env| {
        if triggered && has_fuel(env, t) {
            t.triggered_time = env.realtime();
        }
        let on = triggered && has_fuel(env, t);
        set_flag_scoped(env, t.id, &mut t.flags, TRIGGERED, on);
    })
}

/// port: FlameTurret.CheckTrigger — at most `triggerCheckRate` times a second.
pub fn flame_check_trigger(env: &mut dyn FlameEnv, t: &mut FlameTurret) -> bool {
    traced(env, "FlameTurret.CheckTrigger", t.id, &[], |env| {
        let now = env.realtime();
        if now < t.next_trigger_check_time {
            return false;
        }
        t.next_trigger_check_time = env.realtime() + 1.0 / t.trigger_check_rate;
        let Some(contents) = occupants(env, t.id) else { return false };
        sees_player(env, t.id, &mut t.privilege, contents, Some(0.5))
    })
}

/// port: FlameTurret.ServerThink — untrigger past the duration or out of fuel, trigger on a seen
/// player (its effect), flame while triggered.
pub fn server_think(env: &mut dyn FlameEnv, t: &mut FlameTurret) {
    traced(env, "FlameTurret.ServerThink", t.id, &[], |env| {
        let was = t.is_triggered();
        let now = env.realtime();
        let delta = now - t.last_server_think;
        t.last_server_think = env.realtime();
        if t.is_triggered() && (env.realtime() - t.triggered_time > t.def.triggered_duration || !has_fuel(env, t)) {
            set_triggered(env, t, false);
        }
        if !t.is_triggered() && has_fuel(env, t) && flame_check_trigger(env, t) {
            set_triggered(env, t, true);
            let pos = env.position(t.id);
            let path = t.def.triggered_effect.clone();
            env.run_effect(&path, pos, [0.0, 1.0, 0.0]);
        }
        if was != t.is_triggered() {
            env.send_network_update_immediate(t.id);
        }
        if t.is_triggered() {
            do_flame(env, t, delta);
        }
    })
}

/// port: FlameTurret.UseFuel — `seconds × fuelPerSec` accrues; whole units are used.
pub fn use_fuel(env: &mut dyn FlameEnv, t: &mut FlameTurret, seconds: f32) -> bool {
    traced(env, "FlameTurret.UseFuel", t.id, &[("seconds", rsf_vectors::format::f32_val(seconds))], |env| {
        if !matches!(env.fuel_slot(t.id), Some(n) if n >= 1) {
            return false;
        }
        t.pending_fuel += seconds * t.def.fuel_per_sec;
        if t.pending_fuel >= 1.0 {
            let n = rsf_unity::mathf::floor_to_int(t.pending_fuel);
            env.use_fuel_item(t.id, n);
            t.pending_fuel -= n as f32;
        }
        true
    })
}

/// port: FlameTurret.DoFlame — `damagePerSec[0]` scaled by `delta` for both radius damages.
pub fn do_flame(env: &mut dyn FlameEnv, t: &mut FlameTurret, delta: f32) {
    traced(env, "FlameTurret.DoFlame", t.id, &[("delta", rsf_vectors::format::f32_val(delta))], |env| flame(env, t, delta))
}

fn flame(env: &mut dyn FlameEnv, t: &mut FlameTurret, delta: f32) {
    if !use_fuel(env, t, delta) {
        return;
    }
    let origin = env.eye_position(t.id);
    let dir = env.aim_direction(t.id, t.aim_dir);
    let range = t.def.flame_range;
    let cast = env.sphere_cast(origin, dir, 0.4, range, FLAME_MASK);
    let point = cast.map_or_else(|| add(origin, scale(dir, range)), |c| c.0);
    let mut damage = t.def.damage_per_sec.clone();
    if let Some(d) = damage.first_mut() {
        d.1 *= delta;
    }
    let r = t.def.flame_radius;
    env.radius_damage(t.id, sub(point, scale(dir, 0.1)), (r * 0.5, r), &damage, HIT_DAMAGE_MASK, true);
    let nozzle = add(env.position(t.id), [0.0, 1.25, 0.0]);
    env.radius_damage(t.id, nozzle, (0.25, 0.25), &damage, NOZZLE_DAMAGE_MASK, false);
    let now = env.realtime();
    if now >= t.next_fireball_time {
        t.next_fireball_time = env.realtime() + env.random_range(1.0, 2.0);
        let roll = env.random_range_int(0, 10);
        let pos = match cast {
            Some((p, _)) if roll <= 7 => p,
            _ => {
                let dist = cast.map_or(range, |c| c.1);
                add(origin, scale(scale(dir, dist), env.random_range(0.4, 1.0)))
            }
        };
        let path = t.def.fireball_prefab.clone();
        env.spawn_fireball(t.id, &path, sub(pos, scale(dir, 0.25)));
    }
}
