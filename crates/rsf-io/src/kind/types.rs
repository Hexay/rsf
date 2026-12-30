//! Which `Kind` a vanilla type name is.

use super::*;

/// The default `Kind` of a vanilla type, `None` when its logic isn't ported.
pub fn of_type(ty: &str) -> Option<Kind> {
    Some(match ty {
        // FlasherLight / AudioAlarm override nothing server-side
        "IOEntity" | "SirenLight" | "FlasherLight" | "AudioAlarm" => Kind::Plain { consumption: 1 },
        "ElectricalHeater" => Kind::Plain { consumption: 3 },
        // ConsumptionAmount overrides only (the lights' power logic is IOEntity's); the
        // AudioVisualisationEntity family's speaker link: audio.rs
        "Chandelier" => Kind::Plain { consumption: 4 },
        // `PowerConsumption` (classes.rs); its IFoodSpoilModifier is the spoil clock's
        "Fridge" | "RespawnableLootFridge" | "VendingMachine" | "NPCVendingMachine" => Kind::Plain { consumption: 5 },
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
        "OilSwitchBroadcast" => Kind::OilSwitch { multiplier: 1.0 },
        "MicrophoneStandIOEntity" => Kind::Microphone { power_cost: 5, is_static: false },
        "AutoTurret" => Kind::AutoTurret(Turret { target_visible: true, ..Turret::default() }),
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
        "PaddlingPool" => Kind::Liquid(Box::new(crate::liquid::Liquid { pool: true, ..Default::default() })),
        "LiquidContainerCrude" => Kind::Liquid(Box::new(crate::liquid::Liquid { crude: Some(Default::default()), ..Default::default() })),
        "WaterCatcher" => Kind::Liquid(Box::new(crate::liquid::Liquid { catcher: Some(Default::default()), ..Default::default() })),
        "WaterTreatmentWaterCatcher" => {
            let catcher = crate::catcher::Catcher { treatment: true, ..Default::default() };
            Kind::Liquid(Box::new(crate::liquid::Liquid { catcher: Some(catcher), ..Default::default() }))
        }
        "WaterPump" => Kind::Liquid(Box::new(crate::liquid::Liquid { pump: Some(Default::default()), ..Default::default() })),
        "WaterWell" => Kind::Liquid(Box::new(crate::liquid::Liquid { well: Some(Default::default()), ..Default::default() })),
        "WaterPurifier" => Kind::Liquid(Box::new(crate::liquid::Liquid { purifier: Some(Default::default()), ..Default::default() })),
        "PoweredWaterPurifier" => {
            let purifier = crate::purifier::Purifier { powered: Some((5.0, 5)), ..Default::default() };
            Kind::Liquid(Box::new(crate::liquid::Liquid { purifier: Some(purifier), ..Default::default() }))
        }
        "Sprinkler" => Kind::Sprinkler(Default::default()),
        // every tank prefab has its broadcaster
        "WaterTreatmentWaterTank" => Kind::Tank(Box::new(crate::tank::Tank { broadcaster: true, ..Default::default() })),
        "CCTV_RC" => Kind::Cctv,
        "BiofuelGenerator" => Kind::Biofuel(Default::default()),
        "Igniter" => Kind::Igniter(Default::default()),
        "Elevator" => Kind::Elevator(Default::default()),
        "ElevatorStatic" => Kind::Elevator(crate::elevator::Elevator { is_static: true, ..Default::default() }),
        "SpookySpeaker" => Kind::Spooky(Default::default()),
        "PressurePad" => Kind::PressurePad(Default::default()),
        "StrobeLight" => Kind::Strobe(Default::default()),
        "LaserDetector" => Kind::Laser,
        "FluidSwitch" => Kind::FluidSwitch(Default::default()),
        "TeslaCoil" => Kind::Tesla(Default::default()),
        "DigitalClock" => Kind::Clock { is_ringing: false },
        "StorageMonitor" => Kind::StorageMonitor,
        "IndustrialCrafter" => Kind::Crafter,
        "IndustrialStorageAdaptor" => Kind::StorageAdaptor { cached_passthrough_power: 0 },
        "IndustrialConveyor" => Kind::Conveyor(Default::default()),
        "Hopper" => Kind::Hopper,
        "FogMachine" | "SnowMachine" => Kind::Fog(Default::default()),
        "NeonSign" => Kind::Neon(Default::default()),
        // ConsumptionAmount 0; the rest of Signage is the sign's
        "Signage" => Kind::Plain { consumption: 0 },
        _ => return crate::device::of_type(ty).map(Kind::Device),
    })
}

/// Unported subclasses whose own overrides touch no server IO (checked in the 26139947
/// decompile): they run their nearest ported ancestor's port. ContainerIOEntity: inventory only;
/// PressButton_TrainTunnel: none; Invisible/RentableShopVendingMachine: vending; SpinnerWheel,
/// BigWheelGame: the wheel; GasStationCarGarage: lift state.
pub const INHERITS: &[&str] = &[
    "ContainerIOEntity",
    "PressButton_TrainTunnel",
    "InvisibleVendingMachine",
    "RentableShopVendingMachine",
    "SpinnerWheel",
    "BigWheelGame",
    "GasStationCarGarage",
];

/// The ported class a truth `typeChain` (most-derived first) runs: its own type when ported,
/// else the nearest ported ancestor past [`INHERITS`] classes only.
pub fn ported_class<S: AsRef<str>>(chain: &[S]) -> Option<&str> {
    for c in chain.iter().map(AsRef::as_ref) {
        if of_type(c).is_some() {
            return Some(c);
        }
        if !INHERITS.contains(&c) {
            return None;
        }
    }
    None
}

/// [`of_type`] over a truth `typeChain`, with the [`INHERITS`] fallback.
pub fn of_chain<S: AsRef<str>>(chain: &[S]) -> Option<Kind> {
    ported_class(chain).and_then(of_type)
}
