//! `NpcShootingComponent`: the scientist's held weapon — bursts at the target's LKP, spread,
//! deliberate misses, reloads. The weapon entity and the shot itself are the host's ([`ShootEnv`]).

use crate::agent::rotation::look_rotation_native;
use crate::math::{self, V3};
use crate::vision::Status;
use rsf_unity::arr::{angle, arr, arr4, cross, dot, mul, normalized, quat4, rotate, vec3};
use rsf_unity::unity::transform::Local;

/// The held `AttackEntity` as the component reads it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Ammo {
    /// `BaseProjectile`: `primaryMagazine.contents`, `.definition.builtInSize`.
    Projectile { contents: i32, built_in_size: i32 },
    /// `FlameThrower`: `ammo`, `maxAmmo`.
    FlameThrower { ammo: i32, max_ammo: i32 },
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Weapon {
    pub ammo: Ammo,
    pub effective_range: f32,
    pub repeat_delay: f32,
}

/// A non-NPC player target's motion (`ToNonNpcPlayer`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TargetPlayer {
    pub running: bool,
    pub estimated_velocity: V3,
    pub estimated_speed: f32,
}

pub trait ShootEnv {
    fn now(&self) -> f64;
    fn is_server(&self) -> bool;
    /// `weapon.GetParentEntity() == baseEntity`.
    fn weapon_parented(&self) -> bool;
    fn log_issues(&self) -> bool;
    fn log_error(&mut self, msg: String);
    fn dead(&self) -> bool;
    fn weapon(&self) -> Option<Weapon>;
    fn server_is_reloading(&self) -> bool;
    fn has_attack_cooldown(&self) -> bool;
    fn lights_on(&self) -> bool;
    fn set_lights_on(&mut self, on: bool);
    fn is_night(&self) -> bool;
    fn is_day(&self) -> bool;
    /// `Senses.FindTarget`, `GetVisibilityStatus`, `FindLKP(target, heightOffset, predict, ignoreCrouch)`.
    fn find_target(&mut self) -> Option<u64>;
    fn visibility_status(&mut self, target: u64) -> Option<Status>;
    fn find_lkp(&mut self, target: u64, height_offset: bool, predict: bool, ignore_crouch: bool) -> Option<V3>;
    fn agent_sprinting(&self) -> bool;
    /// Our transform: position, rotation, lossyScale; `Senses.EyePosition`.
    fn position(&self) -> V3;
    fn rotation(&self) -> [f32; 4];
    fn scale(&self) -> V3;
    fn eye_position(&self) -> V3;
    fn bounds_extents(&self, target: u64) -> V3;
    fn target_player(&self, target: u64) -> Option<TargetPlayer>;
    /// `Senses.IsLineOccluded(a, b, 1218519297)`.
    fn line_occluded(&mut self, a: V3, b: V3) -> bool;
    fn range_int(&mut self, site: &'static str, min: i32, max: i32) -> i32;
    fn range(&mut self, site: &'static str, min: f32, max: f32) -> f32;
    fn value(&mut self, site: &'static str) -> f32;
    /// `weapon.ServerUse(new HeldEntityServerUseParams(damageModifier, 1, TRS(pos, rot, one), false, true))`:
    /// what BaseProjectile.ServerUse reads off the matrix, `GetPosition()` and `MultiplyVector(forward)`.
    fn server_use(&mut self, damage_modifier: f32, origin: V3, forward: V3);
    fn server_reload(&mut self);
    /// `ClientRPC(RpcTarget.NetworkGroup(name))`.
    fn client_rpc(&mut self, name: &'static str);
    /// `NpcNoiseManager.OnNpcWeaponShot(baseEntity, target, aim)`.
    fn on_npc_weapon_shot(&mut self, target: u64, aim: V3);
}

#[derive(Debug, Clone, PartialEq)]
pub struct Shooting {
    pub offset: V3,
    pub damage_modifier: f32,
    pub burst_end_time: f64,
    pub next_burst_begin_time: f64,
    pub toggle_light_at_night: bool,
    /// port: Rust.Ai.Gen2.NpcShootingComponent.get_AllowShooting
    /// port: Rust.Ai.Gen2.NpcShootingComponent.set_AllowShooting
    pub allow_shooting: bool,
    /// port: Rust.Ai.Gen2.NpcShootingComponent.get_AllowBeingAccurate
    /// port: Rust.Ai.Gen2.NpcShootingComponent.set_AllowBeingAccurate
    pub allow_being_accurate: bool,
    /// port: Rust.Ai.Gen2.NpcShootingComponent.get_OnlyShootIfTargetIsVisible
    /// port: Rust.Ai.Gen2.NpcShootingComponent.set_OnlyShootIfTargetIsVisible
    pub only_shoot_if_target_is_visible: bool,
}

impl Default for Shooting {
    fn default() -> Self {
        Self { offset: [0.25, 1.4, 0.71], damage_modifier: 1.0, burst_end_time: 0.0, next_burst_begin_time: 0.0, toggle_light_at_night: false, allow_shooting: true, allow_being_accurate: true, only_shoot_if_target_is_visible: true }
    }
}

fn w(x: f32) -> f64 {
    f64::from(x)
}

/// `Mathf.Approximately`.
fn approximately(a: f32, b: f32) -> bool {
    (b - a).abs() < (1e-6 * a.abs().max(b.abs())).max(f32::EPSILON * 8.0)
}

/// port: Rust.Ai.Gen2.NpcShootingComponent.GetAmmoCount
pub fn get_ammo_count(weapon: Option<&Weapon>) -> i32 {
    match weapon.map(|w| w.ammo) {
        Some(Ammo::Projectile { contents, .. }) => contents,
        Some(Ammo::FlameThrower { ammo, .. }) => ammo,
        _ => 0,
    }
}

/// port: Rust.Ai.Gen2.NpcShootingComponent.GetMagazineSize
pub fn get_magazine_size(weapon: Option<&Weapon>) -> i32 {
    match weapon.map(|w| w.ammo) {
        Some(Ammo::Projectile { built_in_size, .. }) => built_in_size,
        Some(Ammo::FlameThrower { max_ammo, .. }) => max_ammo,
        _ => 0,
    }
}

/// port: Rust.Ai.Gen2.NpcShootingComponent.ShouldReload
pub fn should_reload(weapon: Option<&Weapon>, threshold: f32) -> bool {
    if weapon.is_none() {
        return false;
    }
    let ammo = get_ammo_count(weapon);
    if approximately(threshold, 0.0) {
        return ammo <= 0;
    }
    ammo <= rsf_unity::mathf::floor_to_int(get_magazine_size(weapon) as f32 * threshold)
}

/// port: Rust.Ai.Gen2.NpcShootingComponent.GetEntityPointToShootAt
pub fn get_entity_point_to_shoot_at(extents: V3, ground: V3) -> V3 {
    [ground[0], ground[1] + extents[1], ground[2]]
}

impl Shooting {
    /// port: Rust.Ai.Gen2.NpcShootingComponent.Reset
    pub fn reset(&mut self) {
        self.burst_end_time = 0.0;
        self.next_burst_begin_time = 0.0;
    }

    /// port: Rust.Ai.Gen2.NpcShootingComponent.IsReloading
    pub fn is_reloading(&self, env: &impl ShootEnv) -> bool {
        env.weapon().is_some() && env.server_is_reloading()
    }

    /// port: Rust.Ai.Gen2.NpcShootingComponent.Reload
    pub fn reload(&self, env: &mut impl ShootEnv) {
        env.server_reload();
        env.client_rpc("CL_Reload");
    }

    /// port: Rust.Ai.Gen2.NpcShootingComponent.CanShootFromAt
    pub fn can_shoot_from_at(&self, env: &mut impl ShootEnv, from: V3, to: V3) -> bool {
        !env.line_occluded(from, to)
    }

    /// port: Rust.Ai.Gen2.NpcShootingComponent.CheckIfShouldMiss
    pub fn check_if_should_miss(&self, env: &mut impl ShootEnv, target: u64, distance_ratio: f32, ground_lkp: V3) -> bool {
        if !self.allow_being_accurate {
            return false;
        }
        let p = env.target_player(target);
        let toward_us = |pl: &TargetPlayer| angle(pl.estimated_velocity, math::sub(env.position(), ground_lkp)) < 30.0;
        let hit_chance = match p {
            Some(pl) if (pl.running && toward_us(&pl)) || pl.estimated_speed < 1.0 => 1.0,
            Some(pl) if pl.running => 0.5,
            _ if distance_ratio < 0.5 => 1.0,
            _ if distance_ratio < 1.0 => 0.75,
            _ => 0.5,
        };
        env.value("Rust.Ai.Gen2.NpcShootingComponent.CheckIfShouldMiss") > hit_chance
    }

    /// port: Rust.Ai.Gen2.NpcShootingComponent.CalculateSpreadOffset
    pub fn calculate_spread_offset(&self, env: &mut impl ShootEnv, target_pos: V3, spread_x: f32, spread_y: f32) -> V3 {
        let n = normalized(math::sub(target_pos, env.eye_position()));
        let up = [0.0, 1.0, 0.0];
        let rhs = if dot(n, up).abs() > 0.99 { [1.0, 0.0, 0.0] } else { up };
        let n2 = normalized(cross(n, rhs));
        let n3 = normalized(cross(n2, n));
        let f = env.range("Rust.Ai.Gen2.NpcShootingComponent.CalculateSpreadOffset", 0.0, std::f32::consts::PI * 2.0);
        let (c, s) = (w(f).cos() as f32, w(f).sin() as f32);
        math::add(n2.map(|x| x * c * spread_x), n3.map(|x| x * s * spread_y))
    }

    /// port: Rust.Ai.Gen2.NpcShootingComponent.GetMuzzleEstimatedPositionOnServer
    pub fn get_muzzle_estimated_position_on_server(&self, env: &impl ShootEnv, target_ground: V3, no_z: bool) -> V3 {
        let (pos, rot) = (env.position(), env.rotation());
        let local = if no_z {
            [self.offset[0], self.offset[1], 0.0]
        } else {
            let q = look_rotation_native(math::sub(target_ground, pos));
            let inv = arr4(rsf_unity::unity::inverse(quat4(rot)));
            let r = rotate(mul(inv, q), [0.0, 0.0, self.offset[2]]);
            math::add(r, [self.offset[0], self.offset[1], 0.0])
        };
        transform_point(pos, rot, env.scale(), local)
    }
}

/// `Transform.TransformPoint` on the (root) NPC.
fn transform_point(pos: V3, rot: [f32; 4], scale: V3, p: V3) -> V3 {
    let node = Local { position: vec3(pos), rotation: quat4(rot), scale: vec3(scale) };
    arr(rsf_unity::unity::transform::transform_point(&[node], vec3(p)))
}

pub use super::shoot_update::update;
