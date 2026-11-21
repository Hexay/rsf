//! The shared entity methods vehicle code calls (`BaseEntity`, `BaseCombatEntity`,
//! `ProtectionProperties`, `TimedExplosive`); scene state stays the engine's ([`EntityEnv`]).

use crate::env::Env;
use crate::math::{Quat, V3};

/// `Rust.DamageType` indices the ports use.
pub mod damage {
    pub const EXPLOSION: usize = 16;
    pub const DECAY: usize = 19;
    pub const ANTI_VEHICLE: usize = 22;
}

/// The engine's entity answers beyond [`Env`].
pub trait EntityEnv: Env {
    /// `WorldSpaceBounds().position`
    fn world_bounds_position(&mut self, ent: u64) -> V3;
    /// `BaseEntity.IsOutside(Vector3)`
    fn is_outside_at(&mut self, ent: u64, pos: V3) -> bool;
    /// `EntityRef.Get(serverside)` that `IsValid()` and is a `ty` (`as ty`): its net id.
    fn entity_ref(&mut self, uid: u64, ty: &'static str) -> Option<u64>;
    /// `BaseEntity.saveList.Add(ent)` (`true`) / `.Remove(ent)`.
    fn save_list(&mut self, ent: u64, add: bool);
    /// `StringPool.Get(str)`
    fn string_pool_get(&mut self, s: &str) -> u32;
    /// `SetParent(entity, uint bone, worldPositionStays, sendImmediate)`
    fn set_parent_bone(&mut self, ent: u64, parent: Option<u64>, bone: u32, world_position_stays: bool, send_immediate: bool);
    /// `BaseEntity.PivotPoint()`
    fn pivot_point(&mut self, ent: u64) -> V3;
    /// `TimedExplosive.Explode(Vector3)`
    fn explode_at(&mut self, ent: u64, pos: V3);
    /// `Hurt(amount, type, attacker, useProtection)`
    fn hurt(&mut self, ent: u64, amount: f32, ty: usize, attacker: Option<u64>, use_protection: bool);
    /// `IsDestroyed`
    fn is_destroyed(&mut self, ent: u64) -> bool;
    /// `IsDead()`
    fn is_dead(&mut self, ent: u64) -> bool;
    /// `BaseCombatEntity.health` (`_health`).
    fn health(&mut self, ent: u64) -> f32;
    /// The `health` setter: clamped to `MaxHealth()`, `OnHealthChanged` on a change.
    fn set_health(&mut self, ent: u64, value: f32);
    /// `MaxHealth()` (virtual).
    fn max_health(&mut self, ent: u64) -> f32;
    /// Raw `_health` / `_maxHealth` / `maxHealthOverride` stores (no setter side effects).
    fn store_health(&mut self, ent: u64, health: Option<f32>, max_health: Option<f32>, max_health_override: Option<f32>);
    /// `BaseNetworkable.HasCloseConnections(position, maxDist)`
    fn has_close_connections(&mut self, pos: V3, max_dist: f32) -> bool;
    /// `transform.position`
    fn position(&mut self, ent: u64) -> V3;
    /// `transform.rotation`
    fn rotation(&mut self, ent: u64) -> Quat;
    /// `GameManager.server.CreateEntity(path, position, rotation)` (`None`: null).
    fn create_entity(&mut self, path: &str, pos: V3, rot: Quat) -> Option<u64>;
    /// `entity.Spawn()`
    fn spawn(&mut self, ent: u64);
    /// `IsTransferProtected()`
    fn is_transfer_protected(&mut self, ent: u64) -> bool;
    /// `Rust.Application.isLoadingSave`
    fn is_loading_save(&self) -> bool;
    /// Another entity's `flags`.
    fn flags_of(&mut self, ent: u64) -> i32;
    /// `entity as ty != null`
    fn is_a(&mut self, ent: u64, ty: &'static str) -> bool;
    /// `StartSetFlags(SendNetworkUpdate)` scope setting one flag.
    fn set_flag_scoped(&mut self, ent: u64, flag: i32, on: bool);
    /// `BaseEntity.Save(info)` (the virtual's base call).
    fn base_entity_save(&mut self, ent: u64, for_disk: bool);
    /// `UpdateNetworkGroup()`
    fn update_network_group(&mut self, ent: u64);
    /// `maxHealthOverride`
    fn max_health_override(&mut self, ent: u64) -> f32;
    /// `BaseCombatEntity.MaxHealth()` (the base, not the virtual).
    fn base_max_health(&mut self, ent: u64) -> f32;
    /// `StartMaxHealth()`
    fn start_max_health(&mut self, ent: u64) -> f32;
    /// `Quaternion.LookRotation(forward, up)` (native).
    fn look_rotation(&mut self, forward: V3, up: V3) -> Quat;
    /// `Quaternion.Slerp(a, b, t)` (native).
    fn slerp(&mut self, a: Quat, b: Quat, t: f32) -> Quat;
    /// `transform.forward`
    fn forward(&mut self, ent: u64) -> V3;
    /// `rigidBody.mass`
    fn body_mass(&mut self, ent: u64) -> f32;
    /// `rigidBody.linearVelocity` (`None`: no rigid body).
    fn body_velocity(&mut self, ent: u64) -> Option<V3>;
    /// `rigidBody.rotation`
    fn body_rotation(&mut self, ent: u64) -> Quat;
    /// `rigidBody.AddForce(force, ForceMode.Force)`
    fn add_force(&mut self, ent: u64, force: V3);
    /// `rigidBody.MoveRotation(rot)`
    fn move_rotation(&mut self, ent: u64, rot: Quat);
    /// `rigidBody.IsSleeping()`
    fn body_is_sleeping(&mut self, ent: u64) -> bool;
    // Unity built-ins: never hand-written in this crate (see math.rs).
    // TODO(exact): Env → rsf_server::math::unity::dot_v
    fn v_dot(&self, a: V3, b: V3) -> f32;
    // TODO(exact): Env → rsf_server::math::unity::magnitude (of `a - b`)
    fn v_distance(&self, a: V3, b: V3) -> f32;
    // TODO(exact): Env → rsf_server::math::unity::magnitude
    fn v_magnitude(&self, v: V3) -> f32;
    // TODO(exact): Env → rsf_server::math::unity::normalized_v
    fn v_normalized(&self, v: V3) -> V3;
    // TODO(exact): Env → rsf_server::math::unity::eq_v
    fn v_eq(&self, a: V3, b: V3) -> bool;
    // TODO(exact): Env → Vector3.ProjectOnPlane (rsf_server::math::unity has none yet)
    fn v_project_on_plane(&self, v: V3, normal: V3) -> V3;
    // TODO(exact): Env → rsf_server::math::unity::mul
    fn q_mul(&self, a: Quat, b: Quat) -> Quat;
    // TODO(exact): Env → rsf_server::math::unity::angle
    fn q_angle(&self, a: Quat, b: Quat) -> f32;
    // TODO(exact): Env → rsf_server::math::unity::eq
    fn q_eq(&self, a: Quat, b: Quat) -> bool;
    // TODO(exact): Env → rsf_server::math::unity::rotate
    fn q_rotate(&self, q: Quat, v: V3) -> V3;
}

/// port: BaseEntity.IsOutside()
pub fn is_outside(env: &mut dyn EntityEnv, ent: u64) -> bool {
    let p = env.world_bounds_position(ent);
    env.is_outside_at(ent, p)
}

/// port: BaseEntity.EnableSaving(Boolean)
pub fn enable_saving(env: &mut dyn EntityEnv, ent: u64, enable_saving: &mut bool, wants: bool) {
    if *enable_saving != wants {
        *enable_saving = wants;
        env.save_list(ent, *enable_saving);
    }
}

/// port: BaseEntity.SetParent(BaseEntity,String,Boolean,Boolean)
pub fn set_parent(env: &mut dyn EntityEnv, ent: u64, parent: Option<u64>, bone: &str, world_position_stays: bool, send_immediate: bool) {
    let bone = if bone.is_empty() { 0 } else { env.string_pool_get(bone) };
    env.set_parent_bone(ent, parent, bone, world_position_stays, send_immediate);
}

/// port: BaseCombatEntity.SetMaxHealth(Single)
pub fn set_max_health(env: &mut dyn EntityEnv, ent: u64, new_max: f32) {
    let h = env.health(ent).min(new_max);
    env.store_health(ent, Some(h), Some(new_max), None);
    env.send_network_update(ent);
}

/// port: BaseCombatEntity.OverrideMaxHealth(Single,Boolean,Boolean)
pub fn override_max_health(env: &mut dyn EntityEnv, ent: u64, value: f32, send_network_update: bool, clamp_health: bool) {
    env.store_health(ent, None, None, Some(value));
    if clamp_health && env.health(ent) > env.max_health(ent) {
        let m = env.max_health(ent);
        env.set_health(ent, m);
    }
    if send_network_update {
        env.send_network_update(ent);
    }
}

/// port: BaseCombatEntity.SetHealth(Single)
pub fn set_health(env: &mut dyn EntityEnv, ent: u64, hp: f32) {
    if env.health(ent) != hp {
        env.set_health(ent, hp);
        env.send_network_update(ent);
    }
}

/// port: TimedExplosive.Explode()
pub fn explode(env: &mut dyn EntityEnv, ent: u64) {
    let p = env.pivot_point(ent);
    env.explode_at(ent, p);
}

/// `ProtectionProperties.amounts` (one per `DamageType`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Protection {
    pub amounts: Vec<f32>,
}

impl Protection {
    /// port: ProtectionProperties.Clear()
    pub fn clear(&mut self) {
        self.amounts.iter_mut().for_each(|a| *a = 0.0);
    }

    /// port: ProtectionProperties.Add(ProtectionProperties,Single)
    pub fn add_scaled(&mut self, other: &Protection, scale: f32) {
        for i in 0..other.amounts.len().min(self.amounts.len()) {
            self.amounts[i] = (self.amounts[i] as f64 + other.amounts[i] as f64 * scale as f64) as f32;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn protection_add_scaled_stops_at_shorter() {
        let mut p = Protection { amounts: vec![0.5, 0.25, 1.0] };
        p.add_scaled(&Protection { amounts: vec![1.0, 2.0] }, 0.5);
        assert_eq!(p.amounts, vec![1.0, 1.25, 1.0]);
        p.clear();
        assert_eq!(p.amounts, vec![0.0; 3]);
    }
}
