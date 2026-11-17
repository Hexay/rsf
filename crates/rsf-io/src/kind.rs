//! Per-class state of the ported IOEntity subclasses, and which class a vanilla type name is.

#[derive(Debug, Clone, PartialEq)]
pub enum Kind {
    /// IOEntity with none of the logic overrides: `ConsumptionAmount` only.
    Plain { consumption: i32 },
    Generator(Generator),
    Battery(Battery),
    Switch,
    Branch { branch_amount: i32 },
    Splitter,
    And(Pair),
    Or(Pair),
    Xor(Xor),
    Combiner([i32; 3]),
    Blocker(Pair),
    Timer(Timer),
    DoorManipulator(DoorManipulator),
    CustomDoor(CustomDoor),
    /// SimpleLight: `powerConsumption` (OrientableLight: 5).
    Light { consumption: i32 },
    CardReader,
    PressButton(PressButton),
    DummySwitch { duration: f32 },
    /// ItemBasedFlowRestrictor: `HasPassthroughItem()` as the host's inventory answers it;
    /// `gear`: the ItemRestrictedWheelSwitch subclass.
    FlowRestrictor { has_item: bool, gear: Option<Box<crate::gearbox::GearBox>> },
    PowergridAccess { current_powergrid_stage: i32 },
    RfBroadcaster { frequency: i32 },
    RfReceiver { frequency: i32 },
    OilSwitch,
    Microphone { power_cost: i32, is_static: bool },
    AutoTurret(Turret),
    Solar(crate::solar::Solar),
    Wheel(crate::wheel::Wheel),
    FlipFlop(crate::logic::FlipFlop),
    Counter(crate::logic::Counter),
    Rand(crate::logic::RandSwitch),
    Windmill(crate::windmill::Windmill),
    Hbhf(crate::detector::Hbhf),
    /// CeilingLight: `consumptionAmount`, `shouldAffectGrowables`.
    CeilingLight { consumption: i32, affects_growables: bool },
    /// ProgressDoor / SlidingProgressDoor, WheelSwitch: the kinetic path (`kinetic`).
    ProgressDoor(crate::kinetic::ProgressDoor),
    WheelSwitch(crate::kinetic::WheelSwitch),
    /// LiquidContainer and its WaterCatcher / WaterPump subclasses (`liquid`).
    Liquid(Box<crate::liquid::Liquid>),
    Sprinkler(Box<crate::sprinkler::Sprinkler>),
    /// A class whose logic isn't ported: present as a graph node; any virtual call into it panics
    /// with [`UNPORTED`] (the vector harness skips those vectors).
    /// CCTV_RC (PoweredRemoteControlEntity): power is the host's RC registry ([`UPDATE_RC_ACCESS`]).
    Cctv,
    Biofuel(Box<crate::biofuel::Biofuel>),
    Igniter(crate::igniter::Igniter),
    Elevator(crate::elevator::Elevator),
    Unported(String),
}

/// `PoweredRemoteControlEntity.UpdateRCAccess(IsPowered())` after UpdateHasPower: a host request.
pub const UPDATE_RC_ACCESS: &str = "PoweredRemoteControlEntity.UpdateRCAccess";

/// Panic payload prefix for state the port doesn't model (a call into an `Unported` class, …).
pub const UNPORTED: &str = "unported: ";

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

/// The default `Kind` of a vanilla type, `None` when its logic isn't ported.
pub fn of_type(ty: &str) -> Option<Kind> {
    Some(match ty {
        // FlasherLight / AudioAlarm override nothing server-side
        "IOEntity" | "SirenLight" | "FlasherLight" | "AudioAlarm" => Kind::Plain { consumption: 1 },
        "ElectricalHeater" => Kind::Plain { consumption: 3 },
        // ConsumptionAmount overrides only (the lights' power logic is IOEntity's); the
        // AudioVisualisationEntity family's OnFlagsChanged speaker link is client-facing
        "Chandelier" => Kind::Plain { consumption: 4 },
        // `PowerConsumption` (classes.rs); its IFoodSpoilModifier is the spoil clock's
        "Fridge" => Kind::Plain { consumption: 5 },
        "StringLights" | "ChristmasLights" => Kind::Plain { consumption: 5 },
        "AudioVisualisationEntityLight" | "DiscoFloor" | "LaserLight" => Kind::Plain { consumption: 1 },
        // On follows power as a SimpleLight's; ShouldDrainBattery: battery.rs `should_drain`
        "ComputerStationIO" => Kind::Light { consumption: 1 },
        "ElectricGenerator" => Kind::Generator(Generator { electric_amount: 8.0, required_powergrid_stage: 0, if_powergrid_disabled: 0, current_powergrid_stage: 0 }),
        "ElectricBattery" => Kind::Battery(Battery {
            max_output: 0,
            max_capactiy_seconds: 0.0,
            rust_watt_seconds: 0.0,
            maximum_inbound_energy_ratio: 4.0,
            rechargable: false,
            charge_ratio: 0.25,
            active_drain: 0,
            last_charge_in: 0.0,
            was_loaded: false,
            last_discharge_check: 0.0,
            input_history: Vec::new(),
        }),
        // SmartSwitch's power overrides are ElectricSwitch's (BroadcastValueChange: the app's)
        "ElectricSwitch" | "SmartSwitch" => Kind::Switch,
        "ElectricalBranch" => Kind::Branch { branch_amount: 2 },
        "Splitter" => Kind::Splitter,
        "ANDSwitch" => Kind::And(Pair::default()),
        "ORSwitch" => Kind::Or(Pair::default()),
        "XORSwitch" => Kind::Xor(Xor { input1_amount: 0, input2_amount: 0, input1_set: false, input2_set: false, first_run: true }),
        "ElectricalCombiner" => Kind::Combiner([0; 3]),
        "ElectricalBlocker" => Kind::Blocker(Pair::default()),
        // CustomTimerSwitch only adds the SERVER_SetTime RPC
        "TimerSwitch" | "CustomTimerSwitch" => Kind::Timer(Timer { timer_length: 10.0, time_passed: 0.0, input1_amount: 0.0, server_start_time: -1.0 }),
        "DoorManipulator" => Kind::DoorManipulator(DoorManipulator { target_door: None, entity_ref: 0, power_action: 0, toggle: true }),
        "CustomDoorManipulator" => Kind::CustomDoor(CustomDoor::default()),
        "SimpleLight" | "PanelLight" => Kind::Light { consumption: 1 },
        // IOEntity's power logic; OnFlagsChanged: lights.rs
        "SearchLight" => Kind::Plain { consumption: 10 },
        "OrientableLight" => Kind::Light { consumption: 5 },
        // OnFlagsChanged's audio-source link is the host's
        "ConnectedSpeaker" => Kind::Plain { consumption: 1 },
        "CardReader" => Kind::CardReader,
        "PressButton" => Kind::PressButton(PressButton { press_duration: 5.0, press_power_time: 0.5, press_power_amount: 2, small_burst: false }),
        "DummySwitch" => Kind::DummySwitch { duration: -1.0 },
        "ItemBasedFlowRestrictor" => Kind::FlowRestrictor { has_item: false, gear: None },
        "ItemRestrictedWheelSwitch" => Kind::FlowRestrictor { has_item: false, gear: Some(Default::default()) },
        "PowergridIOAccessPoint" => Kind::PowergridAccess { current_powergrid_stage: 0 },
        "RFBroadcaster" => Kind::RfBroadcaster { frequency: 0 },
        "RFReceiver" => Kind::RfReceiver { frequency: 0 },
        "OilSwitchBroadcast" => Kind::OilSwitch,
        "MicrophoneStandIOEntity" => Kind::Microphone { power_cost: 5, is_static: false },
        "AutoTurret" => Kind::AutoTurret(Turret::default()),
        "SolarPanel" => Kind::Solar(Default::default()),
        "ElectricWaterWheel" => Kind::Wheel(Default::default()),
        "ElectricalDFlipFlop" => Kind::FlipFlop(Default::default()),
        "PowerCounter" => Kind::Counter(Default::default()),
        "RANDSwitch" => Kind::Rand(Default::default()),
        "ElectricWindmill" => Kind::Windmill(Default::default()),
        "HBHFSensor" => Kind::Hbhf(Default::default()),
        "CeilingLight" => Kind::CeilingLight { consumption: 2, affects_growables: true },
        "ProgressDoor" => Kind::ProgressDoor(Default::default()),
        "SlidingProgressDoor" => Kind::ProgressDoor(crate::kinetic::ProgressDoor { sliding: Some(Default::default()), ..Default::default() }),
        "WheelSwitch" => Kind::WheelSwitch(Default::default()),
        "LiquidContainer" => Kind::Liquid(Default::default()),
        "WaterCatcher" => Kind::Liquid(Box::new(crate::liquid::Liquid { catcher: Some(Default::default()), ..Default::default() })),
        "WaterPump" => Kind::Liquid(Box::new(crate::liquid::Liquid { pump: Some(Default::default()), ..Default::default() })),
        "Sprinkler" => Kind::Sprinkler(Default::default()),
        "CCTV_RC" => Kind::Cctv,
        "BiofuelGenerator" => Kind::Biofuel(Default::default()),
        "Igniter" => Kind::Igniter(Default::default()),
        "Elevator" => Kind::Elevator(Default::default()),
        _ => return None,
    })
}

impl crate::graph::Node {
    /// `ConsumptionAmount()`.
    pub fn consumption(&self) -> i32 {
        match &self.kind {
            Kind::FlowRestrictor { gear: Some(g), .. } => crate::gearbox::consumption(g, self.flags),
            k => k.consumption(),
        }
    }
}

impl Kind {
    /// `ConsumptionAmount()` of a class whose answer is its state alone.
    pub fn consumption(&self) -> i32 {
        match self {
            Kind::Plain { consumption } | Kind::Light { consumption } | Kind::CeilingLight { consumption, .. } => *consumption,
            Kind::DoorManipulator(_)
            | Kind::CustomDoor(_)
            | Kind::CardReader
            | Kind::DummySwitch { .. }
            | Kind::FlowRestrictor { .. }
            | Kind::RfBroadcaster { .. }
            | Kind::RfReceiver { .. }
            | Kind::OilSwitch
            | Kind::Hbhf(_)
            | Kind::ProgressDoor(_)
            | Kind::WheelSwitch(_)
            | Kind::Wheel(_) => 1,
            Kind::Liquid(x) => x.pump.as_ref().map_or(1, |p| p.power_consumption),
            Kind::Sprinkler(_) => 2,
            Kind::Cctv => 3,
            Kind::Biofuel(x) => x.power_consumption,
            Kind::Igniter(x) => x.consumption,
            Kind::Elevator(_) => crate::elevator::CONSUMPTION,
            Kind::Microphone { power_cost, .. } => *power_cost,
            Kind::AutoTurret(_) => 10,
            Kind::Unported(_) => self.unported(),
            _ => 0,
        }
    }

    /// `IsRootEntity()`.
    pub fn is_root(&self) -> bool {
        if let Kind::Unported(_) = self {
            self.unported();
        }
        matches!(
            self,
            Kind::Generator(_) | Kind::Battery(_) | Kind::Splitter | Kind::Combiner(_) | Kind::Microphone { is_static: true, .. } | Kind::Solar(_) | Kind::Wheel(_) | Kind::Windmill(_) | Kind::Liquid(_)
        )
    }

    /// Panics for an `Unported` class (see [`UNPORTED`]); returns for any other.
    pub fn unported(&self) -> i32 {
        if let Kind::Unported(ty) = self {
            std::panic::panic_any(format!("{UNPORTED}class {ty}"));
        }
        0
    }
}
