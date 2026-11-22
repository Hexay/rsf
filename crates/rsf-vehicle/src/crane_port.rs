//! `MagnetCrane.VehicleFixedUpdate` and small answers, and `BaseMagnet.MagnetThink`
//! (MagnetCrane.cs, BaseMagnet.cs). Breadth pass: unwired. Float expressions evaluate in double and
//! round at the store (Mono).

use rsf_unity::arr::{distance, dot, normalized, scale, sub};
use rsf_unity::mathf::{clamp, lerp_exact as lerp, max, min, move_towards};

use crate::math::V3;

const RESERVED8: i32 = 0x1_0000;
const RESERVED10: i32 = 0x4_0000;

/// `Vector3Ex.Distance2D`: `new Vector3(a.x - b.x, 0, a.z - b.z).Magnitude2D()` (MagnitudeXZ).
fn distance_2d(a: V3, b: V3) -> f32 {
    let x = (a[0] as f64 - b[0] as f64) as f32;
    let z = (a[2] as f64 - b[2] as f64) as f32;
    let sq = (x as f64 * x as f64 + z as f64 * z as f64) as f32;
    // TODO(exact): Mathf.Sqrt is not in rsf-unity; (float)Math.Sqrt(f) here.
    (sq as f64).sqrt() as f32
}

/// port: MagnetCrane.GetMaxForwardSpeed
pub fn crane_max_forward_speed() -> f32 {
    13.0
}

/// port: MagnetCrane.GetSteerInput
pub fn crane_steer_input(c: &Crane) -> f32 {
    c.steer_input
}

/// port: MagnetCrane.GetWheelsMidPos
pub fn crane_wheels_mid_pos() -> f32 {
    0.0
}

/// port: MagnetCrane.GetWheels — the inspector's `wheels` array as is (its length).
pub fn crane_wheels(wheel_count: usize) -> std::ops::Range<usize> {
    0..wheel_count
}

/// `MagnetCrane`'s server state and tuning.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Crane {
    pub steer_input: f32,
    pub throttle_input: f32,
    pub yaw_input: f32,
    pub extension_input: f32,
    pub raise_arm_input: f32,
    pub extension_move: f32,
    pub yaw_move: f32,
    pub raise_arm_move: f32,
    pub next_toggle_time: f32,
    pub spawn_origin: V3,
    pub handbrake_on: bool,
    pub next_self_heal_time: f32,
    pub last_damage_pos: V3,
    pub last_driven_time: f32,
    pub last_fixed_update_time: f32,
    pub extension_arm_state: f32,
    pub raise_arm_state: f32,
    pub yaw_state: f32,
    pub arm1_speed: f32,
    pub arm2_speed: f32,
    pub turn_yaw_speed: f32,
    pub max_distance_from_origin: f32,
    pub idle_fuel_per_sec: f32,
    pub max_fuel_per_sec: f32,
    pub custom_inertia_tensor: V3,
    /// `magnetDamage.damageEnabled`
    pub magnet_damage_enabled: bool,
}

impl Default for Crane {
    fn default() -> Self {
        Self {
            steer_input: 0.0,
            throttle_input: 0.0,
            yaw_input: 0.0,
            extension_input: 0.0,
            raise_arm_input: 0.0,
            extension_move: 0.0,
            yaw_move: 0.0,
            raise_arm_move: 0.0,
            next_toggle_time: 0.0,
            spawn_origin: [0.0; 3],
            handbrake_on: true,
            next_self_heal_time: 0.0,
            last_damage_pos: [0.0; 3],
            last_driven_time: 0.0,
            last_fixed_update_time: 0.0,
            extension_arm_state: 0.0,
            raise_arm_state: 0.0,
            yaw_state: 1.0,
            arm1_speed: 0.01,
            arm2_speed: 0.01,
            turn_yaw_speed: 0.01,
            max_distance_from_origin: 0.0,
            idle_fuel_per_sec: 0.0,
            max_fuel_per_sec: 0.0,
            custom_inertia_tensor: [25000.0, 11000.0, 19000.0],
            magnet_damage_enabled: false,
        }
    }
}

pub trait CraneTickEnv {
    /// `base.VehicleFixedUpdate()` (GroundVehicle's).
    fn base_vehicle_fixed_update(&mut self, ent: u64);
    /// `rigidBody.ResetInertiaTensor(); inertiaTensor = Vector3.Lerp(inertiaTensor, custom, 0.5)`
    fn blend_inertia_tensor(&mut self, ent: u64, custom: V3);
    /// `Time.realtimeSinceStartup`
    fn realtime(&mut self) -> f32;
    fn fixed_dt(&mut self) -> f32;
    /// `GetSpeed()` then `carPhysics.FixedUpdate(fixedDeltaTime, speed)`
    fn car_physics_fixed_update(&mut self, ent: u64);
    /// `sleepingCollider.SetActive(rigidBody.IsSleeping())` when there is one.
    fn sync_sleeping_collider(&mut self, ent: u64);
    /// `serverTerrainHandler.FixedUpdate()`
    fn terrain_handler_fixed_update(&mut self, ent: u64);
    fn is_on(&mut self, ent: u64) -> bool;
    fn magnet_has_connected_object(&mut self, ent: u64) -> bool;
    fn magnet_is_on(&mut self, ent: u64) -> bool;
    /// `engineController.TickFuel(perSec)`
    fn tick_fuel(&mut self, ent: u64, per_sec: f32);
    /// `engineController.CheckEngineState()`
    fn check_engine_state(&mut self, ent: u64);
    /// Each of `OnTriggers`: `SetActive(on)`.
    fn set_on_triggers(&mut self, ent: u64, on: bool);
    fn up(&mut self, ent: u64) -> V3;
    fn position(&mut self, ent: u64) -> V3;
    /// `Kill(DestroyMode.Gib)`
    fn kill_gib(&mut self, ent: u64);
    fn driver(&mut self, ent: u64) -> Option<u64>;
    /// `driver.ShowToast(Red_Normal, MagnetCrane.ReturnMessage, false)`
    fn show_return_toast(&mut self, player: u64);
    fn max_health(&mut self, ent: u64) -> f32;
    fn health_fraction(&mut self, ent: u64) -> f32;
    fn seconds_since_attacked(&mut self, ent: u64) -> f32;
    /// `Hurt(amount, Generic, this, useProtection: false)`
    fn hurt_self(&mut self, ent: u64, amount: f32);
    fn heal(&mut self, ent: u64, amount: f32);
    /// `Effect.server.Run(selfDamageEffect.resourcePath, pos, up)`
    fn run_self_damage_effect(&mut self, pos: V3);
    /// `Magnet.transform.position`
    fn magnet_position(&mut self, ent: u64) -> V3;
    /// `Magnet.SetMagnetEnabled(false, null)`
    fn magnet_disable(&mut self, ent: u64);
    /// `GamePhysics.CheckOBB(Magnet.GetConnectedOBB(0.75f), 1084293121, Ignore)`
    fn magnet_connected_obb_blocked(&mut self, ent: u64) -> bool;
    /// One `FlagsUpdateScope.Set` (the scope sends one network update at its end).
    fn scope_set_flag(&mut self, ent: u64, flag: i32, on: bool);
    /// `UpdateAnimator(dt)` (ported: `MagnetCrane.UpdateAnimator`).
    fn update_animator(&mut self, ent: u64, dt: f32);
    /// `Magnet.MagnetThink(dt)` ([`magnet_think`]).
    fn magnet_think(&mut self, ent: u64, dt: f32);
}

fn update_move_input(input: f32, mv: f32, slow_rate: f32, dt: f32) -> f32 {
    if input != 0.0 { input } else { move_towards(mv, 0.0, (dt as f64 * slow_rate as f64) as f32) }
}

/// port: MagnetCrane.VehicleFixedUpdate — `has_driver` is `HasDriver()`.
pub fn crane_vehicle_fixed_update(env: &mut dyn CraneTickEnv, ent: u64, c: &mut Crane) {
    env.base_vehicle_fixed_update(ent);
    env.blend_inertia_tensor(ent, c.custom_inertia_tensor);
    let now = env.realtime();
    let num = clamp((now as f64 - c.last_fixed_update_time as f64) as f32, 0.0, 0.5);
    c.last_fixed_update_time = now;
    env.car_physics_fixed_update(ent);
    env.sync_sleeping_collider(ent);
    env.terrain_handler_fixed_update(ent);
    let flag = env.is_on(ent);
    if env.is_on(ent) {
        let t = max(c.throttle_input.abs(), c.steer_input.abs());
        let mut num2 = lerp(c.idle_fuel_per_sec, c.max_fuel_per_sec, t);
        if !env.magnet_has_connected_object(ent) {
            num2 = min(num2, (c.max_fuel_per_sec as f64 * 0.75) as f32);
        }
        env.tick_fuel(ent, num2);
    }
    env.check_engine_state(ent);
    if env.is_on(ent) != flag {
        let on = env.is_on(ent);
        env.set_on_triggers(ent, on);
    }
    if dot(env.up(ent), [0.0, -1.0, 0.0]) >= 0.4 {
        env.kill_gib(ent);
        return;
    }
    if now as f64 > c.last_driven_time as f64 + 14400.0 {
        env.kill_gib(ent);
        return;
    }
    if c.spawn_origin != [0.0; 3] && c.max_distance_from_origin != 0.0 {
        let pos = env.position(ent);
        if distance_2d(pos, c.spawn_origin) > c.max_distance_from_origin {
            if distance_2d(pos, c.last_damage_pos) > 6.0 {
                if let Some(d) = env.driver(ent) {
                    env.show_return_toast(d);
                }
                let amount = (env.max_health(ent) as f64 * 0.15) as f32;
                env.hurt_self(ent, amount);
                c.last_damage_pos = env.position(ent);
                c.next_self_heal_time = (now as f64 + 3600.0) as f32;
                let p = env.position(ent);
                env.run_self_damage_effect([p[0], (p[1] as f64 + 2.0) as f32, p[2]]);
                return;
            }
        } else if env.health_fraction(ent) < 1.0 && now > c.next_self_heal_time && env.seconds_since_attacked(ent) > 600.0 {
            env.heal(ent, 1000.0);
        }
    }
    if env.driver(ent).is_none() || !env.is_on(ent) {
        c.handbrake_on = true;
        c.throttle_input = 0.0;
        c.steer_input = 0.0;
        env.scope_set_flag(ent, RESERVED10, false);
        env.magnet_disable(ent);
    } else {
        c.last_driven_time = now;
        if env.magnet_is_on(ent) && env.magnet_has_connected_object(ent) && env.magnet_connected_obb_blocked(ent) {
            env.magnet_disable(ent);
            c.next_toggle_time = (now as f64 + 2.0) as f32;
            let p = env.magnet_position(ent);
            env.run_self_damage_effect(p);
        }
    }
    let dt = env.fixed_dt();
    c.extension_move = update_move_input(c.extension_input, c.extension_move, 3.0, dt);
    c.yaw_move = update_move_input(c.yaw_input, c.yaw_move, 3.0, dt);
    c.raise_arm_move = update_move_input(c.raise_arm_input, c.raise_arm_move, 3.0, dt);
    let flag2 = c.extension_input != 0.0 || c.raise_arm_input != 0.0 || c.yaw_input != 0.0;
    env.scope_set_flag(ent, RESERVED8, flag2);
    c.magnet_damage_enabled = env.is_on(ent) && flag2;
    c.extension_arm_state = (c.extension_arm_state as f64 + c.extension_input as f64 * c.arm1_speed as f64 * num as f64) as f32;
    c.raise_arm_state = (c.raise_arm_state as f64 + c.raise_arm_input as f64 * c.arm2_speed as f64 * num as f64) as f32;
    c.yaw_state = (c.yaw_state as f64 + c.yaw_input as f64 * c.turn_yaw_speed as f64 * num as f64) as f32;
    c.yaw_state %= 1.0;
    if c.yaw_state < 0.0 {
        c.yaw_state = (c.yaw_state as f64 + 1.0) as f32;
    }
    c.extension_arm_state = clamp(c.extension_arm_state, -1.0, 1.0);
    c.raise_arm_state = clamp(c.raise_arm_state, -1.0, 1.0);
    env.update_animator(ent, dt);
    env.magnet_think(ent, dt);
    env.scope_set_flag(ent, RESERVED10, c.throttle_input != 0.0 || c.steer_input != 0.0);
}

/// One `magnetTrigger.entityContents` entry as `MagnetThink` reads it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MagnetContent {
    pub ent: u64,
    pub sync_position: bool,
    /// `GetComponent<Rigidbody>()`: `Some(isKinematic)`.
    pub body_kinematic: Option<bool>,
    pub position: V3,
    /// `new OBB(position, rotation, bounds).Contains(attachDepthPoint.position)`
    pub obb_contains_attach_point: bool,
    /// `GetComponent<MagnetLiftable>()`: `Some(requireObjectOff)`.
    pub liftable_require_off: Option<bool>,
    pub is_on: bool,
}

pub trait MagnetEnv {
    /// `magnetTrigger.transform.position`
    fn trigger_position(&mut self, magnet: u64) -> V3;
    /// `magnetTrigger.entityContents` (`None`: null set); nulls dropped.
    fn contents(&mut self, magnet: u64) -> Option<Vec<MagnetContent>>;
    /// `liftable.SetMagnetized(true, this, associatedPlayer)`
    fn set_magnetized(&mut self, magnet: u64, ent: u64);
    /// `fixedJoint.connectedBody`
    fn connected_body(&mut self, magnet: u64) -> Option<u64>;
    /// `Effect.server.Run(attachEffect, attachDepthPoint.position, -attachDepthPoint.up)`,
    /// `fixedJoint.connectedBody = body`, `SetCollisionsEnabled(body, false)`.
    fn attach(&mut self, magnet: u64, ent: u64);
    /// `body.AddForce(force, ForceMode.Acceleration)`
    fn add_force_acceleration(&mut self, ent: u64, force: V3);
}

/// port: BaseMagnet.MagnetThink
pub fn magnet_think(env: &mut dyn MagnetEnv, magnet: u64, is_magnet_on: bool, magnet_force: f32) {
    if !is_magnet_on {
        return;
    }
    let position = env.trigger_position(magnet);
    let Some(contents) = env.contents(magnet) else { return };
    for e in contents {
        if !e.sync_position {
            continue;
        }
        match e.body_kinematic {
            Some(false) => {}
            _ => continue,
        }
        if e.obb_contains_attach_point
            && let Some(require_off) = e.liftable_require_off
        {
            if require_off && e.is_on {
                continue;
            }
            env.set_magnetized(magnet, e.ent);
            if env.connected_body(magnet).is_none() {
                env.attach(magnet, e.ent);
                continue;
            }
        }
        if env.connected_body(magnet).is_none() {
            let position2 = e.position;
            let b = distance(position2, position);
            let vector = normalized(sub(position, position2));
            let num = (1.0 / max(1.0, b) as f64) as f32;
            env.add_force_acceleration(e.ent, scale(scale(vector, magnet_force), num));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct M {
        forces: Vec<(u64, V3)>,
        attached: Option<u64>,
        contents: Vec<MagnetContent>,
    }

    impl MagnetEnv for M {
        fn trigger_position(&mut self, _: u64) -> V3 { [0.0; 3] }
        fn contents(&mut self, _: u64) -> Option<Vec<MagnetContent>> { Some(self.contents.clone()) }
        fn set_magnetized(&mut self, _: u64, _: u64) {}
        fn connected_body(&mut self, _: u64) -> Option<u64> { self.attached }
        fn attach(&mut self, _: u64, e: u64) { self.attached = Some(e) }
        fn add_force_acceleration(&mut self, e: u64, f: V3) { self.forces.push((e, f)) }
    }

    fn content(ent: u64, inside: bool) -> MagnetContent {
        MagnetContent { ent, sync_position: true, body_kinematic: Some(false), position: [0.0, -4.0, 0.0], obb_contains_attach_point: inside, liftable_require_off: Some(false), is_on: false }
    }

    #[test]
    fn magnet_pulls_then_attaches() {
        let mut m = M { contents: vec![content(1, false), content(2, true), content(3, false)], ..Default::default() };
        magnet_think(&mut m, 9, true, 10.0);
        assert_eq!(m.attached, Some(2));
        assert_eq!(m.forces.len(), 1);
        assert_eq!(m.forces[0], (1, [0.0, 2.5, 0.0]));
    }

    #[test]
    fn move_input_decays_and_distance_2d() {
        assert_eq!(update_move_input(0.0, 1.0, 3.0, 0.1), (1.0f32 - (0.1f64 * 3.0) as f32));
        assert_eq!(update_move_input(-1.0, 0.3, 3.0, 0.1), -1.0);
        assert_eq!(distance_2d([3.0, 9.0, 4.0], [0.0; 3]), 5.0);
        assert_eq!(crane_max_forward_speed(), 13.0);
    }
}
