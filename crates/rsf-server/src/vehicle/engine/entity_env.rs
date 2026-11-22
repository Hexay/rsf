//! The server side of `rsf_vehicle::entity::EntityEnv`. Leaves with no server counterpart yet
//! panic with the vanilla member they stand for: no wired port reaches them
//! (research/vehicles-handover.md § Exact pass). Max health stays the systems' stores until
//! they are one (the handover's SetMaxHealth item), so its leaves panic too.

use rsf_unity::arr::{arr, arr4, quat4, vec3};
use rsf_vehicle::entity::EntityEnv;
use rsf_vehicle::math::{Quat, V3};

use super::env::WorldEnv;
use crate::base::flags;
use crate::entity::bounds;

impl EntityEnv for WorldEnv<'_> {
    fn world_bounds_position(&mut self, ent: u64) -> V3 {
        let e = self.ent(ent).unwrap_or(self.e);
        arr(bounds::world_bounds(self.world, e).map_or_else(|| bounds::world_frame(self.world, e).0, |o| o.position))
    }

    fn is_outside_at(&mut self, ent: u64, pos: V3) -> bool {
        let e = self.ent(ent).unwrap_or(self.e);
        crate::privilege::outside::is_outside_at_point(self.world, e, vec3(pos))
    }

    fn entity_ref(&mut self, uid: u64, ty: &'static str) -> Option<u64> {
        let e = self.ent(uid)?;
        crate::vehicle::prefab(self.world, e).filter(|i| i.is(ty)).map(|_| uid)
    }

    fn save_list(&mut self, _ent: u64, _add: bool) {
        unimplemented!("BaseEntity.saveList: no server save list")
    }

    fn string_pool_get(&mut self, _s: &str) -> u32 {
        unimplemented!("StringPool.Get")
    }

    fn set_parent_bone(&mut self, _ent: u64, _parent: Option<u64>, _bone: u32, _world_position_stays: bool, _send_immediate: bool) {
        unimplemented!("BaseEntity.SetParent")
    }

    fn pivot_point(&mut self, _ent: u64) -> V3 {
        unimplemented!("BaseEntity.PivotPoint")
    }

    fn explode_at(&mut self, _ent: u64, _pos: V3) {
        unimplemented!("TimedExplosive.Explode")
    }

    fn hurt(&mut self, _ent: u64, _amount: f32, _ty: usize, _attacker: Option<u64>, _use_protection: bool) {
        unimplemented!("BaseCombatEntity.Hurt(Single,DamageType,BaseEntity,Boolean)")
    }

    fn is_destroyed(&mut self, ent: u64) -> bool {
        self.ent(ent).is_none()
    }

    fn is_dead(&mut self, ent: u64) -> bool {
        self.ent(ent).is_none_or(|e| crate::combat::state::is_dead(self.world, e))
    }

    fn health(&mut self, ent: u64) -> f32 {
        self.ent(ent).map_or(0.0, |e| crate::combat::state::health(self.world, e))
    }

    fn set_health(&mut self, _ent: u64, _value: f32) {
        unimplemented!("BaseCombatEntity.set_health: max health has 4 stores")
    }

    fn max_health(&mut self, _ent: u64) -> f32 {
        unimplemented!("BaseCombatEntity.MaxHealth: max health has 4 stores")
    }

    fn store_health(&mut self, _ent: u64, _health: Option<f32>, _max_health: Option<f32>, _max_health_override: Option<f32>) {
        unimplemented!("BaseCombatEntity._health/_maxHealth: max health has 4 stores")
    }

    fn has_close_connections(&mut self, _pos: V3, _max_dist: f32) -> bool {
        unimplemented!("BaseNetworkable.HasCloseConnections")
    }

    fn position(&mut self, ent: u64) -> V3 {
        let e = self.ent(ent).unwrap_or(self.e);
        arr(bounds::world_frame(self.world, e).0)
    }

    fn rotation(&mut self, ent: u64) -> Quat {
        let e = self.ent(ent).unwrap_or(self.e);
        arr4(bounds::world_frame(self.world, e).1)
    }

    fn create_entity(&mut self, _path: &str, _pos: V3, _rot: Quat) -> Option<u64> {
        unimplemented!("GameManager.CreateEntity")
    }

    fn spawn(&mut self, _ent: u64) {
        unimplemented!("BaseNetworkable.Spawn")
    }

    fn is_transfer_protected(&mut self, ent: u64) -> bool {
        self.ent(ent).is_some_and(|e| crate::entity::flags_port::is_transfer_protected(self.world, e))
    }

    fn is_loading_save(&self) -> bool {
        unimplemented!("Rust.Application.isLoadingSave")
    }

    fn flags_of(&mut self, ent: u64) -> i32 {
        self.ent(ent).map_or(0, |e| flags::get(self.world, e))
    }

    fn is_a(&mut self, ent: u64, ty: &'static str) -> bool {
        self.ent(ent).and_then(|e| crate::vehicle::prefab(self.world, e)).is_some_and(|i| i.is(ty))
    }

    fn set_flag_scoped(&mut self, _ent: u64, _flag: i32, _on: bool) {
        unimplemented!("BaseEntity.StartSetFlags")
    }

    fn base_entity_save(&mut self, _ent: u64, _for_disk: bool) {
        unimplemented!("BaseEntity.Save")
    }

    fn update_network_group(&mut self, _ent: u64) {
        unimplemented!("BaseNetworkable.UpdateNetworkGroup")
    }

    fn max_health_override(&mut self, _ent: u64) -> f32 {
        unimplemented!("BaseCombatEntity.maxHealthOverride: max health has 4 stores")
    }

    fn base_max_health(&mut self, _ent: u64) -> f32 {
        unimplemented!("BaseCombatEntity.MaxHealth: max health has 4 stores")
    }

    fn start_max_health(&mut self, _ent: u64) -> f32 {
        unimplemented!("BaseCombatEntity.StartMaxHealth: max health has 4 stores")
    }

    fn look_rotation(&mut self, forward: V3, up: V3) -> Quat {
        arr4(rsf_unity::unity::native::look_rotation(vec3(forward), vec3(up)))
    }

    fn slerp(&mut self, a: Quat, b: Quat, t: f32) -> Quat {
        arr4(rsf_unity::unity::native::slerp(quat4(a), quat4(b), t))
    }

    fn forward(&mut self, ent: u64) -> V3 {
        let e = self.ent(ent).unwrap_or(self.e);
        arr(bounds::world_frame(self.world, e).1.rotate(rsf_physics::v3(0.0, 0.0, 1.0)))
    }

    fn v_distance(&self, a: V3, b: V3) -> f32 {
        rsf_unity::arr::distance(a, b)
    }

    fn v_project_on_plane(&self, _v: V3, _normal: V3) -> V3 {
        unimplemented!("Vector3.ProjectOnPlane: no rsf-unity port")
    }
}
