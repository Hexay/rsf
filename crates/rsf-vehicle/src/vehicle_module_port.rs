//! `BaseVehicleModule` attach state and tick, and `VehicleModuleSlidingComponent` (split from
//! mount_misc_port for size). Breadth pass: unwired. Float expressions evaluate in double and
//! round at the store (Mono).

use rsf_unity::mathf::clamp01;

use crate::math::V3;

/// `BaseVehicleModule`'s attach state and inspector values.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ModuleState {
    pub vehicle: Option<u64>,
    pub first_socket_index: i32,
    pub propagate_damage: bool,
    pub mass: f32,
    /// `centreOfMassTransform.localPosition`
    pub centre_of_mass: V3,
    pub time_since_item_lock_refresh: f32,
}

impl Default for ModuleState {
    fn default() -> Self {
        Self { vehicle: None, first_socket_index: -1, propagate_damage: true, mass: 0.0, centre_of_mass: [0.0; 3], time_since_item_lock_refresh: 0.0 }
    }
}

impl ModuleState {
    /// port: BaseVehicleModule.set_Vehicle
    pub fn set_vehicle(&mut self, v: Option<u64>) {
        self.vehicle = v;
    }

    /// port: BaseVehicleModule.set_FirstSocketIndex
    pub fn set_first_socket_index(&mut self, v: i32) {
        self.first_socket_index = v;
    }

    /// port: BaseVehicleModule.set_PropagateDamage
    pub fn set_propagate_damage(&mut self, v: bool) {
        self.propagate_damage = v;
    }

    /// port: BaseVehicleModule.get_Mass
    pub fn get_mass(&self) -> f32 {
        self.mass
    }

    /// port: BaseVehicleModule.get_CentreOfMass
    pub fn get_centre_of_mass(&self) -> V3 {
        self.centre_of_mass
    }
}

/// port: BaseVehicleModule.GetMaxDriveForce — the base answers 0.
pub fn module_max_drive_force() -> f32 {
    0.0
}

/// port: BaseVehicleModule.Die — overridden empty: a module never dies on its own.
pub fn module_die(_module: u64) {}

/// port: BaseVehicleModule.OtherVehicleModulesChanged — `RefreshConditionals(canGib: false)`.
pub fn other_vehicle_modules_changed(refresh_conditionals: &mut dyn FnMut(bool)) {
    refresh_conditionals(false);
}

pub trait ModuleTickEnv {
    fn is_spawned(&mut self, module: u64) -> bool;
    /// `base.VehicleFixedUpdate()` (BaseMountable's).
    fn base_vehicle_fixed_update(&mut self, module: u64);
    /// `Vehicle.IsEditableNow`
    fn vehicle_is_editable_now(&mut self, vehicle: u64) -> bool;
    /// `AssociatedItemInstance` (item uid).
    fn associated_item(&mut self, module: u64) -> Option<u64>;
    /// `CanBeMovedNow()`
    fn can_be_moved_now(&mut self, module: u64) -> bool;
    /// `Item.LockUnlock(locked)`
    fn lock_unlock(&mut self, item: u64, locked: bool);
    fn flags_of(&mut self, ent: u64) -> i32;
    /// `slidingPart.transform.localPosition = local` for part `part` of slider `slider`.
    fn set_sliding_part(&mut self, module: u64, slider: usize, part: usize, local: V3);
}

/// One `VehicleModuleSlidingComponent`: its flag, move time, parts and `positionPercent`.
#[derive(Debug, Clone, PartialEq)]
pub struct SlidingComponent {
    pub flag_slider_open: i32,
    pub move_time: f32,
    /// `slidingParts` with a non-null transform, in order (null ones are skipped): `[closedPosition, openPosition]`.
    pub parts: Vec<[V3; 2]>,
    pub position_percent: f32,
}

impl Default for SlidingComponent {
    fn default() -> Self {
        Self { flag_slider_open: 0x200, move_time: 1.0, parts: vec![], position_percent: 0.0 }
    }
}

/// port: Rust.Modular.VehicleModuleSlidingComponent.ServerUpdateTick
pub fn sliding_server_update_tick(env: &mut dyn ModuleTickEnv, module: u64, slider: usize, c: &mut SlidingComponent, fixed_dt: f32) {
    sliding_check_position(env, module, slider, c, fixed_dt);
}

/// port: Rust.Modular.VehicleModuleSlidingComponent.CheckPosition
pub fn sliding_check_position(env: &mut dyn ModuleTickEnv, ent: u64, slider: usize, c: &mut SlidingComponent, dt: f32) {
    let flag = env.flags_of(ent) & c.flag_slider_open != 0;
    if (flag && c.position_percent == 1.0) || (!flag && c.position_percent == 0.0) {
        return;
    }
    let step = (dt as f64 / c.move_time as f64) as f32;
    let num = if flag { step } else { -step };
    c.position_percent = clamp01((c.position_percent as f64 + num as f64) as f32);
    for (part, [closed, open]) in c.parts.iter().enumerate() {
        env.set_sliding_part(ent, slider, part, rsf_unity::arr::lerp(*closed, *open, c.position_percent));
    }
}

/// port: BaseVehicleModule.VehicleFixedUpdate
pub fn module_vehicle_fixed_update(env: &mut dyn ModuleTickEnv, module: u64, s: &mut ModuleState, sliders: &mut [SlidingComponent], now: f32, fixed_dt: f32) {
    let Some(vehicle) = s.vehicle else { return };
    if !env.is_spawned(module) {
        return;
    }
    env.base_vehicle_fixed_update(module);
    if env.vehicle_is_editable_now(vehicle)
        && let Some(item) = env.associated_item(module)
        && now - s.time_since_item_lock_refresh > 1.0
    {
        let locked = !env.can_be_moved_now(module);
        env.lock_unlock(item, locked);
        s.time_since_item_lock_refresh = now;
    }
    for (i, c) in sliders.iter_mut().enumerate() {
        sliding_server_update_tick(env, module, i, c, fixed_dt);
    }
}
