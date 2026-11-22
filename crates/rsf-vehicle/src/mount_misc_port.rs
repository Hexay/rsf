//! `BaseMountable` / `BaseVehicle` / `GroundVehicle` leftovers (modules: vehicle_module_port;
//! fuel refs: fuel_misc_port). Breadth pass: unwired.
//! Float expressions evaluate in double and round at the store (Mono).

use rsf_unity::arr::{dot, normalized, scale, sub};
use rsf_unity::mathf::{max, min};

use crate::math::V3;

/// The `vehicle.*` convars `BaseMountable.VehicleFixedUpdate` reads.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BoundaryConvars {
    pub world_boundary_force_start_distance: f32,
    pub world_boundary_force_offset: f32,
    pub deepseaportal_boundary_force_start_distance: f32,
}

/// A `DeepSeaPortal` the position is inside, as `VehicleFixedUpdate` reads it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PortalHit {
    /// `WorldSpaceBounds().extents.z`
    pub extents_z: f32,
    pub position: V3,
    pub forward: V3,
    /// `PortalDirection == DeepSeaManager.GetEntrancePortalDirection()`
    pub is_entrance_direction: bool,
}

pub trait RepelEnv {
    /// `rigidBody`: `Some((IsSleeping(), isKinematic))`; `None`: no body.
    fn repel_body(&mut self, ent: u64) -> Option<(bool, bool)>;
    fn position(&mut self, ent: u64) -> V3;
    /// `PointEntity<DeepSeaManager>.ServerInstance != null`
    fn deep_sea_exists(&mut self) -> bool;
    fn is_inside_deep_sea(&mut self, pos: V3) -> bool;
    /// `DeepSeaManager.DeepSeaBounds.center`
    fn deep_sea_bounds_center(&mut self) -> V3;
    /// `ValidBounds.TestDist(ent, pos)`
    fn valid_bounds_test_dist(&mut self, ent: u64, pos: V3) -> f32;
    /// `DeepSeaManager.IsInsideAnyPortal(pos, exit ? Exit : Entrance, out portal)`
    fn inside_any_portal(&mut self, pos: V3, exit: bool) -> Option<PortalHit>;
    /// `DeepSeaManager.CanTeleportToMainIsland(ent).Item1` / `CanTeleportToDeepSea(ent).Item1`
    fn can_teleport(&mut self, ent: u64, to_main_island: bool) -> bool;
    fn linear_velocity(&mut self, ent: u64) -> V3;
    fn set_linear_velocity(&mut self, ent: u64, v: V3);
    /// `rigidBody.AddForce(force, ForceMode.Acceleration)`
    fn add_force_acceleration(&mut self, ent: u64, force: V3);
}

/// port: BaseMountable.VehicleFixedUpdate
pub fn mountable_vehicle_fixed_update(env: &mut dyn RepelEnv, ent: u64, wants_boundary_repel_check: bool, cv: BoundaryConvars) {
    if !wants_boundary_repel_check {
        return;
    }
    match env.repel_body(ent) {
        Some((false, false)) => {}
        _ => return,
    }
    let start = cv.world_boundary_force_start_distance;
    let offset = cv.world_boundary_force_offset;
    let pos = env.position(ent);
    let num = env.deep_sea_exists();
    let flag = num && env.is_inside_deep_sea(pos);
    let center = if flag {
        let c = env.deep_sea_bounds_center();
        [c[0], 0.0, c[2]]
    } else {
        [0.0; 3]
    };
    let mut num2 = if flag { f32::MAX } else { max(0.0, (env.valid_bounds_test_dist(ent, pos) as f64 - offset as f64) as f32) };
    if num && let Some(portal) = env.inside_any_portal(pos, flag) {
        let num3 = dot(sub(pos, portal.position), portal.forward);
        let num4 = portal.extents_z - num3;
        if num4 < cv.deepseaportal_boundary_force_start_distance {
            let num5 = portal.is_entrance_direction;
            let flag2 = env.can_teleport(ent, flag);
            if !num5 || !flag2 {
                num2 = if flag { num4 } else { min(num2, num4) };
            }
        }
    }
    if num2 < start {
        apply_repel_force(env, ent, num2, start, center);
    }
}

/// port: BaseMountable.ApplyRepelForce
pub fn apply_repel_force(env: &mut dyn RepelEnv, ent: u64, dist_to_world_edge: f32, force_start_distance: f32, center: V3) {
    if dist_to_world_edge > force_start_distance {
        return;
    }
    let normal = normalized(sub(env.position(ent), center));
    let vel = env.linear_velocity(ent);
    let num = dot(vel, normal);
    if num > 0.0 {
        let num2 = (1.0 - dist_to_world_edge as f64 / force_start_distance as f64) as f32;
        let sq = (num2 as f64 * num2 as f64) as f32;
        env.set_linear_velocity(ent, sub(vel, scale(scale(normal, num), sq)));
        let quarter = force_start_distance as f64 * 0.25;
        if (dist_to_world_edge as f64) < quarter {
            let num3 = (1.0 - dist_to_world_edge as f64 / quarter) as f32;
            env.add_force_acceleration(ent, scale(scale(scale(normal, -1.0), 20.0), num3));
        }
    }
}

/// port: BaseMountable.PlayerServerInput — the base is empty.
pub fn mountable_player_server_input(_ent: u64, _player: u64) {}

/// port: BaseMountable.LightToggle — the base is empty.
pub fn mountable_light_toggle(_ent: u64, _player: u64) {}

/// port: BaseMountable.ResetState — only `base.ResetState()` (BaseEntity's), `base_reset`.
pub fn mountable_reset_state(base_reset: &mut dyn FnMut()) {
    base_reset();
}

/// port: BaseVehicle.ResetState — only `base.ResetState()` (BaseMountable's).
pub fn vehicle_reset_state(base_reset: &mut dyn FnMut()) {
    mountable_reset_state(base_reset);
}

/// port: BaseMountable.RPC_WantsMount — `WantsMount(msg.player)`.
pub fn rpc_wants_mount(player: u64, wants_mount: &mut dyn FnMut(u64)) {
    wants_mount(player);
}

/// `BaseMountable`'s server RPCs.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum MountableRpc {
    WantsDismount,
    /// Behind `RPC_Server.IsVisible(3f)`: a failed test still consumes the message.
    WantsMount { visible_max_distance: f32 },
}

pub const RPC_WANTS_DISMOUNT: u32 = 1_735_799_362;
pub const RPC_WANTS_MOUNT: u32 = 4_014_300_952;

/// port: BaseMountable.OnRpcMessage — `None`: falls to `base.OnRpcMessage` (also when no player).
pub fn mountable_rpc(rpc: u32, has_player: bool) -> Option<MountableRpc> {
    if !has_player {
        return None;
    }
    match rpc {
        RPC_WANTS_DISMOUNT => Some(MountableRpc::WantsDismount),
        RPC_WANTS_MOUNT => Some(MountableRpc::WantsMount { visible_max_distance: 3.0 }),
        _ => None,
    }
}

/// port: BaseVehicle.get_TimeSinceLastAIUpdate — `TimeSince` read: `Time.time - stamp`.
pub fn time_since_last_ai_update(now: f32, last_ai_update: f32) -> f32 {
    now - last_ai_update
}

/// port: BaseVehicle.OnServerSleep — the base is empty.
pub fn vehicle_on_server_sleep(_ent: u64) {}

/// port: BaseVehicle.OnServerWake — the base is empty.
pub fn vehicle_on_server_wake(_ent: u64) {}

/// `BaseVehicle`'s `BeenAttacked` / `OnDismountAll` / `Died` events: subscriber handles in add order.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct VehicleEvents {
    pub been_attacked: Vec<u64>,
    pub on_dismount_all: Vec<u64>,
    pub died: Vec<u64>,
}

impl VehicleEvents {
    /// port: BaseVehicle.add_BeenAttacked
    pub fn add_been_attacked(&mut self, handler: u64) {
        self.been_attacked.push(handler);
    }

    /// port: BaseVehicle.add_OnDismountAll
    pub fn add_on_dismount_all(&mut self, handler: u64) {
        self.on_dismount_all.push(handler);
    }

    /// port: BaseVehicle.add_Died
    pub fn add_died(&mut self, handler: u64) {
        self.died.push(handler);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vehicle_module_port::*;

    struct Env {
        flags: i32,
        parts: Vec<V3>,
        vel: V3,
        pos: V3,
        forces: Vec<V3>,
    }

    impl ModuleTickEnv for Env {
        fn is_spawned(&mut self, _: u64) -> bool { true }
        fn base_vehicle_fixed_update(&mut self, _: u64) {}
        fn vehicle_is_editable_now(&mut self, _: u64) -> bool { false }
        fn associated_item(&mut self, _: u64) -> Option<u64> { None }
        fn can_be_moved_now(&mut self, _: u64) -> bool { true }
        fn lock_unlock(&mut self, _: u64, _: bool) {}
        fn flags_of(&mut self, _: u64) -> i32 { self.flags }
        fn set_sliding_part(&mut self, _: u64, _: usize, _: usize, p: V3) { self.parts.push(p) }
    }

    impl RepelEnv for Env {
        fn repel_body(&mut self, _: u64) -> Option<(bool, bool)> { Some((false, false)) }
        fn position(&mut self, _: u64) -> V3 { self.pos }
        fn deep_sea_exists(&mut self) -> bool { false }
        fn is_inside_deep_sea(&mut self, _: V3) -> bool { false }
        fn deep_sea_bounds_center(&mut self) -> V3 { [0.0; 3] }
        fn valid_bounds_test_dist(&mut self, _: u64, _: V3) -> f32 { 10.0 }
        fn inside_any_portal(&mut self, _: V3, _: bool) -> Option<PortalHit> { None }
        fn can_teleport(&mut self, _: u64, _: bool) -> bool { false }
        fn linear_velocity(&mut self, _: u64) -> V3 { self.vel }
        fn set_linear_velocity(&mut self, _: u64, v: V3) { self.vel = v }
        fn add_force_acceleration(&mut self, _: u64, f: V3) { self.forces.push(f) }
    }

    fn env() -> Env {
        Env { flags: 0, parts: vec![], vel: [0.0; 3], pos: [100.0, 0.0, 0.0], forces: vec![] }
    }

    #[test]
    fn slider_opens_and_stops_at_one() {
        let mut e = env();
        e.flags = 0x200;
        let mut c = SlidingComponent { parts: vec![[[0.0; 3], [1.0, 0.0, 0.0]]; 2], ..Default::default() };
        sliding_check_position(&mut e, 1, 0, &mut c, 0.6);
        assert_eq!(c.position_percent, 0.6);
        sliding_check_position(&mut e, 1, 0, &mut c, 0.6);
        assert_eq!(c.position_percent, 1.0);
        sliding_check_position(&mut e, 1, 0, &mut c, 0.6);
        assert_eq!(e.parts.len(), 4);
        assert_eq!(e.parts[3], [1.0, 0.0, 0.0]);
    }

    #[test]
    fn repel_pushes_back_only_when_moving_outward() {
        let mut e = env();
        e.vel = [-1.0, 0.0, 0.0];
        apply_repel_force(&mut e, 1, 1.0, 20.0, [0.0; 3]);
        assert_eq!(e.vel, [-1.0, 0.0, 0.0]);
        e.vel = [2.0, 0.0, 0.0];
        apply_repel_force(&mut e, 1, 1.0, 20.0, [0.0; 3]);
        assert!(e.vel[0] < 2.0 && e.vel[0] > 0.0);
        assert_eq!(e.forces.len(), 1);
        assert!(e.forces[0][0] < 0.0);
    }

    #[test]
    fn fixed_update_applies_inside_start_distance() {
        let mut e = env();
        e.vel = [1.0, 0.0, 0.0];
        let cv = BoundaryConvars { world_boundary_force_start_distance: 50.0, world_boundary_force_offset: 5.0, deepseaportal_boundary_force_start_distance: 10.0 };
        mountable_vehicle_fixed_update(&mut e, 1, true, cv);
        assert!(e.vel[0] < 1.0);
        let v = e.vel;
        mountable_vehicle_fixed_update(&mut e, 1, false, cv);
        assert_eq!(e.vel, v);
    }

    #[test]
    fn rpc_ids() {
        assert_eq!(mountable_rpc(RPC_WANTS_DISMOUNT, true), Some(MountableRpc::WantsDismount));
        assert_eq!(mountable_rpc(RPC_WANTS_MOUNT, false), None);
    }
}
