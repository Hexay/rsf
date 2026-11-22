//! `RidableHorse` state getters and `OnLanded`, `BradleyAPC` hurt-trigger answers, `ElevatorLift` /
//! `ElevatorLiftStatic` / `Lift`, `Drone`, `DiverPropulsionVehicle` and `SeaTurtle` leftovers.
//! Breadth pass: unwired. Float expressions evaluate in double and round at the store (Mono).

use std::collections::HashSet;

use rsf_unity::arr::dot;

use crate::math::V3;

const OPEN: i32 = 0x8;
const RESERVED3: i32 = 0x200;
const RESERVED4: i32 = 0x400;
const BUSY: i32 = 0x2000;
const RESERVED13: i32 = 0x40_0000;
const RESERVED18: i32 = 0x4000_0000;

/// port: RidableHorse.get_IsSwimming
pub fn horse_is_swimming(flags: i32) -> bool {
    flags & RESERVED13 != 0
}

/// port: RidableHorse.get_IsSliding
pub fn horse_is_sliding(flags: i32) -> bool {
    flags & RESERVED18 != 0
}

/// `RidableHorse`'s ground auto-properties.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct HorseGround {
    pub is_grounded: bool,
    pub is_standing: bool,
    pub is_skidding: bool,
}

impl HorseGround {
    /// port: RidableHorse.get_isGrounded
    pub fn get_is_grounded(&self) -> bool {
        self.is_grounded
    }

    /// port: RidableHorse.set_isGrounded
    pub fn set_is_grounded(&mut self, v: bool) {
        self.is_grounded = v;
    }

    /// port: RidableHorse.get_isStanding
    pub fn get_is_standing(&self) -> bool {
        self.is_standing
    }

    /// port: RidableHorse.get_isSkidding
    pub fn get_is_skidding(&self) -> bool {
        self.is_skidding
    }
}

/// port: RidableHorse.PreInitShared — `base.PreInitShared()`, then `modifiers = GetComponent<HorseModifiers>()`.
pub fn horse_pre_init_shared(base: &mut dyn FnMut(), find_modifiers: &mut dyn FnMut()) {
    base();
    find_modifiers();
}

pub trait HorseLandEnv {
    /// `DamageFromFalling(impactSpeed, checkAirtime: true)` (ported).
    fn damage_from_falling(&mut self, horse: u64, impact_speed: f32) -> f32;
    /// `Hurt(amount, Fall, this, useProtection: false)`
    fn hurt_fall(&mut self, horse: u64, amount: f32);
    /// `TryShowCollisionFX(transform.position)`
    fn show_collision_fx(&mut self, horse: u64);
    fn damage_all_riders(&mut self, horse: u64, damage: f32);
    fn ragdoll_all_riders(&mut self, horse: u64);
}

/// port: RidableHorse.OnLanded — `player_damage_threshold` is 40 on the prefab.
pub fn horse_on_landed(env: &mut dyn HorseLandEnv, horse: u64, impact_speed: f32, player_damage_threshold: f32) {
    let num = env.damage_from_falling(horse, impact_speed);
    if num == 0.0 {
        return;
    }
    env.hurt_fall(horse, num);
    env.show_collision_fx(horse);
    if num > player_damage_threshold {
        let damage = ((num as f64 - player_damage_threshold as f64) / 4.0) as f32;
        env.damage_all_riders(horse, damage);
    }
    if num > 100.0 {
        env.ragdoll_all_riders(horse);
    }
}

/// port: BradleyAPC.OnHurtTriggerOccupant — empty.
pub fn bradley_on_hurt_trigger_occupant(_hurt: u64, _damage_type: usize, _damage_total: f32) {}

/// port: BradleyAPC.GetPlayerDamageInitiator — none.
pub fn bradley_player_damage_initiator() -> Option<u64> {
    None
}

/// port: BradleyAPC.GetDamageMultiplier — `velocity` is `myRigidBody.linearVelocity`.
pub fn bradley_damage_multiplier(throttle: f32, velocity: V3, forward: V3, ent_is_vehicle: bool) -> f32 {
    let mut num = if throttle > 0.0 { 10.0f32 } else { 0.0 };
    let num2 = dot(velocity, forward);
    if num2 > 0.0 {
        num = (num as f64 + num2 as f64 * 0.5) as f32;
    }
    if ent_is_vehicle {
        num = (num as f64 * 10.0) as f32;
    }
    num
}

/// port: BradleyAPC.CreateExplosionMarker — `spawn_marker(pos)`: `CreateEntity(debrisFieldMarker,
/// pos, identity)` + `Spawn()`; then `SendMessage("SetDuration", minutes)` on it (`set_duration`).
pub fn bradley_create_explosion_marker(position: V3, duration_minutes: f32, spawn_marker: &mut dyn FnMut(V3) -> u64, set_duration: &mut dyn FnMut(u64, f32)) {
    let marker = spawn_marker(position);
    set_duration(marker, duration_minutes);
}

/// port: ElevatorLift.get_owner — `ownerElevator.Get(true)`: `resolve` the ref.
pub fn lift_owner(owner_uid: u64, resolve: &mut dyn FnMut(u64) -> Option<u64>) -> Option<u64> {
    resolve(owner_uid)
}

/// port: ElevatorLift.ToggleMovementCollider — `Some(state)`: `MovementCollider.SetActive(state)`.
pub fn lift_toggle_movement_collider(has_movement_collider: bool, state: bool) -> Option<bool> {
    has_movement_collider.then_some(state)
}

/// port: ElevatorLift.OnFlagsChanged — after `base.OnFlagsChanged`: the collider is on unless busy.
pub fn lift_on_flags_changed(has_movement_collider: bool, next: i32) -> Option<bool> {
    lift_toggle_movement_collider(has_movement_collider, next & BUSY != BUSY)
}

/// port: ElevatorLift.FillVehicleWhitelist
pub fn lift_fill_vehicle_whitelist(whitelist_prefab_ids: &[u32], set: &mut HashSet<u32>) {
    for id in whitelist_prefab_ids {
        set.insert(*id);
    }
}

/// port: ElevatorLift.ServerInit — after `base.ServerInit()`: the whitelist, then
/// `ToggleHurtTrigger(false)` (`toggle_hurt_trigger`).
pub fn lift_server_init(whitelist_prefab_ids: &[u32], set: &mut HashSet<u32>, toggle_hurt_trigger: &mut dyn FnMut(bool)) {
    lift_fill_vehicle_whitelist(whitelist_prefab_ids, set);
    toggle_hurt_trigger(false);
}

/// What `ElevatorLiftStatic.ServerInit` does after `base.ServerInit()`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StaticLiftInit {
    /// Create the `ElevatorDoorRef` door at `ElevatorDoorLocation` (local), parent and spawn it.
    pub spawn_door: bool,
    /// The one flag scope: `(Reserved3, false)`, `(Reserved4, true)`.
    pub flags: [(i32, bool); 2],
}

/// port: ElevatorLiftStatic.ServerInit — a child `Door` returns before the flags.
pub fn static_lift_server_init(door_ref_valid: bool, has_door_location: bool, loading_save: bool, children_have_door: bool) -> Option<StaticLiftInit> {
    let mut spawn_door = false;
    if door_ref_valid && has_door_location && !loading_save {
        if children_have_door {
            return None;
        }
        spawn_door = true;
    }
    Some(StaticLiftInit { spawn_door, flags: [(RESERVED3, false), (RESERVED4, true)] })
}

/// port: Lift.OnAnimatorDisabled — `true`: `Invoke(MoveDown, resetDelay)` (server, open).
pub fn lift_on_animator_disabled(flags: i32) -> bool {
    flags & OPEN != 0
}

/// port: Lift.Spawn — after `base.Spawn()`: `true` spawns `triggerPrefab` and parents it to `triggerBone`.
pub fn lift_spawn(loading_save: bool) -> bool {
    !loading_save
}

/// port: Drone.get_PositionTickFixedTime
pub fn drone_position_tick_fixed_time() -> bool {
    true
}

/// port: DiverPropulsionVehicle.get_PositionTickFixedTime
pub fn dpv_position_tick_fixed_time() -> bool {
    true
}

/// port: Drone.ShouldInheritNetworkGroup
pub fn drone_should_inherit_network_group() -> bool {
    false
}

/// port: Drone.Spawn — after `base.Spawn()`: `isGrounded = true`.
pub fn drone_spawn(is_grounded: &mut bool) {
    *is_grounded = true;
}

/// port: Drone.OnChildAdded — a `DroneStorage` child: `storageDrop.Set(it)`, `it.Drone = this`.
pub fn drone_on_child_added(storage_drop: &mut Option<u64>, child: u64, child_is_drone_storage: bool) -> bool {
    if child_is_drone_storage {
        *storage_drop = Some(child);
    }
    child_is_drone_storage
}

/// port: Drone.ServerInit — after `base.ServerInit()`: each `DroneStorage` child, in order.
pub fn drone_server_init(storage_drop: &mut Option<u64>, children: &[(u64, bool)]) -> Vec<u64> {
    let mut linked = Vec::new();
    for (child, is_storage) in children {
        if drone_on_child_added(storage_drop, *child, *is_storage) {
            linked.push(*child);
        }
    }
    linked
}

/// port: Drone.GetLocalVelocityServer — zero without a body.
pub fn drone_local_velocity_server(body_velocity: Option<V3>) -> V3 {
    body_velocity.unwrap_or([0.0; 3])
}

/// port: DiverPropulsionVehicle.OnFlagsChanged — `Some(on)`: `characterWorldCollider.SetActive(busy)`.
pub fn dpv_on_flags_changed(old: i32, next: i32) -> Option<bool> {
    (old != next).then_some(next & BUSY == BUSY)
}

/// The steps `DiverPropulsionVehicle.InitShared` takes after `base.InitShared()`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DpvInit {
    /// `SetFuelUpdateInventoryCallback(fuelContainer)` (a resolved container).
    pub fuel_callback_on: Option<u64>,
}

/// port: DiverPropulsionVehicle.InitShared — then a `VehicleEngineController` over the new fuel system.
pub fn dpv_init_shared(fuel_container: Option<u64>) -> DpvInit {
    DpvInit { fuel_callback_on: fuel_container }
}

/// port: SeaTurtle.get_ForceSurfaceAmount — `forceSurfaceAmount`.
pub fn turtle_force_surface_amount(force_surface_amount: f32) -> f32 {
    force_surface_amount
}

/// port: SeaTurtle.ServerInit — after `base.ServerInit()`: `lastLoudNoise = 100`.
pub fn turtle_server_init(last_loud_noise: &mut f32) {
    *last_loud_noise = 100.0;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct H {
        dmg: f32,
        riders: Vec<f32>,
        ragdoll: bool,
        hurt: Vec<f32>,
    }

    impl HorseLandEnv for H {
        fn damage_from_falling(&mut self, _: u64, _: f32) -> f32 { self.dmg }
        fn hurt_fall(&mut self, _: u64, a: f32) { self.hurt.push(a) }
        fn show_collision_fx(&mut self, _: u64) {}
        fn damage_all_riders(&mut self, _: u64, d: f32) { self.riders.push(d) }
        fn ragdoll_all_riders(&mut self, _: u64) { self.ragdoll = true }
    }

    #[test]
    fn landing_damages_riders_past_threshold() {
        let mut h = H { dmg: 120.0, ..Default::default() };
        horse_on_landed(&mut h, 1, 9.0, 40.0);
        assert_eq!((h.riders.clone(), h.ragdoll), (vec![20.0], true));
        let mut h = H::default();
        horse_on_landed(&mut h, 1, 9.0, 40.0);
        assert!(h.hurt.is_empty());
    }

    #[test]
    fn bradley_and_lifts() {
        assert_eq!(bradley_damage_multiplier(1.0, [0.0, 0.0, 4.0], [0.0, 0.0, 1.0], true), 120.0);
        assert_eq!(bradley_damage_multiplier(0.0, [0.0, 0.0, -4.0], [0.0, 0.0, 1.0], false), 0.0);
        assert_eq!(lift_on_flags_changed(true, BUSY), Some(false));
        assert_eq!(static_lift_server_init(true, true, false, true), None);
        assert_eq!(dpv_on_flags_changed(0, BUSY), Some(true));
        let mut s = None;
        assert_eq!(drone_server_init(&mut s, &[(1, false), (2, true)]), vec![2]);
    }
}
