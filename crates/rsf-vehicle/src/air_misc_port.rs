//! `MLRS` aim/ammo properties, `HotAirBalloon`, `BaseHelicopter`, `CH47HelicopterAIController`,
//! `PatrolHelicopter` and `AIHelicopterAnimation` leftovers. Breadth pass: unwired.

use rsf_unity::mathf::clamp;

use crate::math::V3;

const LOCKED: i32 = 0x10;
const BROKEN: i32 = 0x1000;
const RESERVED8: i32 = 0x1_0000;

/// `MLRS`'s auto-properties and rotator angles (`hRotator.eulerAngles.y`, `vRotator.localEulerAngles`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct MlrsAim {
    pub h_rotator_euler: V3,
    pub v_rotator_local_euler: V3,
    pub v_rot_max: f32,
    pub user_target_hit_pos: V3,
    pub true_hit_pos: V3,
    pub cur_gravity_multiplier: f32,
    pub rocket_ammo_count: i32,
    pub rocket_damage_radius: f32,
}

impl MlrsAim {
    /// port: MLRS.get_HRotation
    pub fn get_h_rotation(&self) -> f32 {
        self.h_rotator_euler[1]
    }

    /// port: MLRS.set_HRotation — the engine stores `eulerAngles` back through a quaternion.
    pub fn set_h_rotation(&mut self, value: f32) {
        // TODO(exact): Transform.eulerAngles round-trips through a rotation; the stored angle can differ.
        self.h_rotator_euler[1] = value;
    }

    /// port: MLRS.get_VRotation
    pub fn get_v_rotation(&self) -> f32 {
        self.v_rotator_local_euler[0]
    }

    /// port: MLRS.set_VRotation — 0 keeps the old x.
    pub fn set_v_rotation(&mut self, value: f32) {
        let mut e = self.v_rotator_local_euler;
        if value < 0.0 {
            e[0] = clamp(value, -self.v_rot_max, 0.0);
        } else if value > 0.0 {
            e[0] = clamp(value, (360.0 - self.v_rot_max as f64) as f32, 360.0);
        }
        // TODO(exact): Transform.localEulerAngles round-trips through a rotation.
        self.v_rotator_local_euler = e;
    }

    /// port: MLRS.get_UserTargetHitPos
    pub fn get_user_target_hit_pos(&self) -> V3 {
        self.user_target_hit_pos
    }

    /// port: MLRS.get_TrueHitPos
    pub fn get_true_hit_pos(&self) -> V3 {
        self.true_hit_pos
    }

    /// port: MLRS.set_TrueHitPos
    pub fn set_true_hit_pos(&mut self, v: V3) {
        self.true_hit_pos = v;
    }

    /// port: MLRS.set_CurGravityMultiplier
    pub fn set_cur_gravity_multiplier(&mut self, v: f32) {
        self.cur_gravity_multiplier = v;
    }

    /// port: MLRS.set_RocketAmmoCount
    pub fn set_rocket_ammo_count(&mut self, v: i32) {
        self.rocket_ammo_count = v;
    }

    /// port: MLRS.set_RocketDamageRadius
    pub fn set_rocket_damage_radius(&mut self, v: f32) {
        self.rocket_damage_radius = v;
    }
}

/// port: MLRS.get_CanBeUsed — an aiming module (Reserved8) and not broken.
pub fn mlrs_can_be_used(flags: i32) -> bool {
    if flags & RESERVED8 != 0 { flags & BROKEN == 0 } else { false }
}

/// port: HotAirBalloon.OnlyOwnerAccessible
pub fn balloon_only_owner_accessible(flags: i32) -> bool {
    flags & LOCKED != 0
}

/// port: HotAirBalloon.GetNetworkTime — `Time.fixedTime`.
pub fn balloon_get_network_time(fixed_time: f32) -> f32 {
    fixed_time
}

/// port: HotAirBalloon.InitShared — only a fresh `EntityFuelSystem` (no `base.InitShared()`).
pub fn balloon_init_shared(new_fuel_system: &mut dyn FnMut()) {
    new_fuel_system();
}

/// A child `HotAirBalloon.OnChildAdded` sees.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BalloonChild {
    pub prefab_id: u32,
    pub is_equipment: bool,
}

/// What `HotAirBalloon.OnChildAdded` does after `base.OnChildAdded(child)`, in order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct BalloonChildAdded {
    pub check_fuel_child: bool,
    pub set_storage_unit: bool,
    /// `equipment.Added(this, isLoadingSave)`
    pub equipment_added: bool,
    /// `UpdateEquipmentHealthToggles()`
    pub update_health_toggles: bool,
}

/// port: HotAirBalloon.OnChildAdded
pub fn balloon_on_child_added(is_spawned: bool, storage_prefab_id: u32, child: BalloonChild, loading_save: bool) -> BalloonChildAdded {
    BalloonChildAdded {
        check_fuel_child: is_spawned,
        set_storage_unit: child.prefab_id == storage_prefab_id,
        equipment_added: child.is_equipment,
        update_health_toggles: child.is_equipment && !loading_save,
    }
}

/// port: BaseHelicopter.GetServiceCeiling — the base answers 1000.
pub fn heli_service_ceiling() -> f32 {
    1000.0
}

/// port: BaseHelicopter.GetMinimumAltitudeTerrain — the base answers 0.
pub fn heli_minimum_altitude_terrain() -> f32 {
    0.0
}

/// port: CH47HelicopterAIController.GetMoveTarget — `_moveTarget`.
pub fn ch47_move_target(move_target: V3) -> V3 {
    move_target
}

/// port: CH47HelicopterAIController.GetAimDirectionOverride — `_aimDirection`.
pub fn ch47_aim_direction_override(aim_direction: V3) -> V3 {
    aim_direction
}

pub trait Ch47CrewEnv {
    /// Each `mountPoints[i].mountable` that is not null: its `GetMounted()`.
    fn mounted_players(&mut self, heli: u64) -> Vec<Option<u64>>;
    fn is_alive(&mut self, ent: u64) -> bool;
    /// `ent.Hurt(10000, Explosion, heli, useProtection: false)`
    fn hurt_explosion(&mut self, ent: u64, heli: u64, amount: f32);
    /// `mounted.transform != null && !IsDestroyed && !IsDead() && IsNpc`
    fn is_live_npc(&mut self, ent: u64) -> bool;
    fn kill(&mut self, ent: u64);
}

/// port: CH47HelicopterAIController.DismountAllPlayers — `parented_npcs` is `parentedNpcs` (cleared).
pub fn ch47_dismount_all_players(env: &mut dyn Ch47CrewEnv, heli: u64, parented_npcs: &mut Vec<u64>) {
    for m in env.mounted_players(heli).into_iter().flatten() {
        if env.is_alive(m) {
            env.hurt_explosion(m, heli, 10000.0);
        }
    }
    for npc in parented_npcs.iter() {
        if env.is_alive(*npc) {
            env.hurt_explosion(*npc, heli, 10000.0);
        }
    }
    parented_npcs.clear();
}

/// port: CH47HelicopterAIController.DestroyShared — `active` is `activeScientistCH47s`; then `base`.
pub fn ch47_destroy_shared(env: &mut dyn Ch47CrewEnv, heli: u64, active: &mut Vec<u64>, base: &mut dyn FnMut()) {
    if let Some(i) = active.iter().position(|h| *h == heli) {
        active.remove(i);
    }
    for m in env.mounted_players(heli).into_iter().flatten() {
        if env.is_live_npc(m) {
            env.kill(m);
        }
    }
    base();
}

/// port: PatrolHelicopter.OnPositionalNetworkUpdate — `SendNetworkUpdate()` then the base.
pub fn patrol_on_positional_network_update(send_network_update: &mut dyn FnMut(), base: &mut dyn FnMut()) {
    send_network_update();
    base();
}

/// port: PatrolHelicopter.InitalizeWeakspots — every weakspot's `body` is the heli.
pub fn patrol_initialize_weakspots(weakspot_bodies: &mut [Option<u64>], heli: u64) {
    for b in weakspot_bodies.iter_mut() {
        *b = Some(heli);
    }
}

/// port: PatrolHelicopter.InitShared — `base.InitShared()`, the weakspots, `Instance = this`.
pub fn patrol_init_shared(base: &mut dyn FnMut(), weakspot_bodies: &mut [Option<u64>], heli: u64, instance: &mut Option<u64>) {
    base();
    patrol_initialize_weakspots(weakspot_bodies, heli);
    *instance = Some(heli);
}

/// port: PatrolHelicopter.ResetSyncVars — the base's, then `FleeMarkerId` cleared.
pub fn patrol_reset_sync_vars(base: &mut dyn FnMut(), flee_marker_id: &mut u64) {
    base();
    *flee_marker_id = 0;
}

/// What `PatrolHelicopter.DestroyShared` does, in order, before `base.DestroyShared()`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PatrolDestroy {
    /// `SeekerTarget.SetSeekerTarget(this, OFF)`
    pub seeker_off: bool,
    /// `DestroyFleeMarker()`
    pub destroy_flee_marker: bool,
}

/// port: PatrolHelicopter.DestroyShared — `Instance = null` too.
pub fn patrol_destroy_shared(has_flee_marker: bool, instance: &mut Option<u64>) -> PatrolDestroy {
    *instance = None;
    PatrolDestroy { seeker_off: true, destroy_flee_marker: has_flee_marker }
}

/// port: AIHelicopterAnimation.Awake — `lastPosition = transform.position`.
pub fn heli_animation_awake(last_position: &mut V3, position: V3) {
    *last_position = position;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct E {
        hurt: Vec<u64>,
        killed: Vec<u64>,
    }

    impl Ch47CrewEnv for E {
        fn mounted_players(&mut self, _: u64) -> Vec<Option<u64>> { vec![Some(1), None, Some(2)] }
        fn is_alive(&mut self, e: u64) -> bool { e != 2 }
        fn hurt_explosion(&mut self, e: u64, _: u64, _: f32) { self.hurt.push(e) }
        fn is_live_npc(&mut self, e: u64) -> bool { e == 2 }
        fn kill(&mut self, e: u64) { self.killed.push(e) }
    }

    #[test]
    fn ch47_kills_crew() {
        let mut e = E::default();
        let mut npcs = vec![5, 2];
        ch47_dismount_all_players(&mut e, 9, &mut npcs);
        assert_eq!(e.hurt, vec![1, 5]);
        assert!(npcs.is_empty());
        let mut active = vec![3, 9];
        let mut based = false;
        ch47_destroy_shared(&mut e, 9, &mut active, &mut || based = true);
        assert_eq!((active, e.killed, based), (vec![3], vec![2], true));
    }

    #[test]
    fn mlrs_vrotation_clamps_by_sign() {
        let mut m = MlrsAim { v_rot_max: 30.0, ..Default::default() };
        m.set_v_rotation(-50.0);
        assert_eq!(m.get_v_rotation(), -30.0);
        m.set_v_rotation(10.0);
        assert_eq!(m.get_v_rotation(), 330.0);
        m.set_v_rotation(0.0);
        assert_eq!(m.get_v_rotation(), 330.0);
        assert!(mlrs_can_be_used(RESERVED8));
        assert!(!mlrs_can_be_used(RESERVED8 | BROKEN));
    }
}
