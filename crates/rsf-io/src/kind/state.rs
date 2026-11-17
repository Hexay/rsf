//! The per-class state structs of `Kind` variants.

/// AutoTurret (player-deployed; NPCAutoTurret stays unported): see `turret`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Turret {
    pub booting: bool,
    /// `HasTarget()` / `totalAmmo`: the host's targeting and inventory.
    pub has_target: bool,
    pub total_ammo: i32,
    /// `PowerOrder`.
    pub power_order: i32,
    /// `nearbyTurrets` / `interferringTurrets` (HashSets; insertion order here).
    pub nearby: Vec<u64>,
    pub interfering: Vec<u64>,
    /// `isLootable` / `authDirty`: flags the host's looting and scan read.
    pub is_lootable: bool,
    pub auth_dirty: bool,
    /// `targetVisible` (SetTarget(null) clears it).
    pub target_visible: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PressButton {
    pub press_duration: f32,
    pub press_power_time: f32,
    pub press_power_amount: i32,
    pub small_burst: bool,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Pair {
    pub input1_amount: i32,
    pub input2_amount: i32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Xor {
    pub input1_amount: i32,
    pub input2_amount: i32,
    pub input1_set: bool,
    pub input2_set: bool,
    pub first_run: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Generator {
    pub electric_amount: f32,
    pub required_powergrid_stage: i32,
    /// `PowergridDisabledOption`: 0 PoweredOff, 1 UseElectricAmount.
    pub if_powergrid_disabled: i32,
    pub current_powergrid_stage: i32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Battery {
    pub max_output: i32,
    pub max_capactiy_seconds: f32,
    pub rust_watt_seconds: f32,
    pub maximum_inbound_energy_ratio: f32,
    pub rechargable: bool,
    pub charge_ratio: f32,
    pub active_drain: i32,
    pub last_charge_in: f32,
    pub was_loaded: bool,
    /// `TimeSince lastDischargeCheck`'s stored `Time.time`.
    pub last_discharge_check: f32,
    pub input_history: Vec<i32>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Timer {
    pub timer_length: f32,
    pub time_passed: f32,
    pub input1_amount: f32,
    pub server_start_time: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct DoorManipulator {
    pub target_door: Option<u64>,
    /// `entityRef.uid` (saved; 0 = none).
    pub entity_ref: u64,
    /// `DoorEffect`: 0 Close, 1 Open, 2 Toggle.
    pub power_action: i32,
    pub toggle: bool,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct CustomDoor {
    pub target_door: Option<u64>,
    pub input_open_amount: i32,
    pub input_close_amount: i32,
    pub delayed_action: i32,
}
