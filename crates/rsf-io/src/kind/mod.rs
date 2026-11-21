//! Per-class state of the ported IOEntity subclasses, and which class a vanilla type name is.

mod state;
mod types;

pub use state::*;
pub use types::{INHERITS, of_chain, of_type, ported_class};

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
    /// OilSwitchBroadcast: `OilOutputMultiplier` (prefab; a loaded record's on restore).
    OilSwitch { multiplier: f32 },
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
    /// WaterTreatmentWaterTank (`tank`).
    Tank(Box<crate::tank::Tank>),
    /// A class whose logic isn't ported: present as a graph node; any virtual call into it panics
    /// with [`UNPORTED`] (the vector harness skips those vectors).
    /// CCTV_RC (PoweredRemoteControlEntity): power is the host's RC registry ([`UPDATE_RC_ACCESS`]).
    Cctv,
    Biofuel(Box<crate::biofuel::Biofuel>),
    Igniter(crate::igniter::Igniter),
    Elevator(crate::elevator::Elevator),
    Spooky(crate::spooky::Spooky),
    PressurePad(crate::pad::Pad),
    Strobe(crate::strobe::Strobe),
    Laser,
    FluidSwitch(crate::fluid_switch::FluidSwitch),
    Tesla(crate::tesla::Tesla),
    /// DigitalClock: `isRinging` (`clock`).
    Clock { is_ringing: bool },
    StorageMonitor,
    /// IndustrialCrafter (`crafter`; its inventory and crafting are the host's).
    Crafter,
    /// IndustrialStorageAdaptor (`adaptor`; sorting is the host's).
    StorageAdaptor { cached_passthrough_power: i32 },
    /// IndustrialConveyor (`conveyor`; transfers and filters are the host's).
    Conveyor(crate::conveyor::Conveyor),
    /// Hopper (`hopper`; the item scan and its storage are the host's).
    Hopper,
    /// FogMachine / SnowMachine (`fog`).
    Fog(crate::fog::Fog),
    /// NeonSign (`neon`).
    Neon(crate::neon::Neon),
    /// The later ports (`device`): FuelGenerator, SmartAlarm, SeismicSensor, ReactiveTarget, …
    Device(crate::device::Device),
    Unported(String),
}

/// `PoweredRemoteControlEntity.UpdateRCAccess(IsPowered())` after UpdateHasPower: a host request.
pub const UPDATE_RC_ACCESS: &str = "PoweredRemoteControlEntity.UpdateRCAccess";

/// Panic payload prefix for state the port doesn't model (a call into an `Unported` class, …).
pub const UNPORTED: &str = "unported: ";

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
            | Kind::OilSwitch { .. }
            | Kind::Hbhf(_)
            | Kind::Laser
            | Kind::Clock { .. }
            | Kind::StorageMonitor
            | Kind::Crafter
            | Kind::StorageAdaptor { .. }
            | Kind::Conveyor(_)
            | Kind::ProgressDoor(_)
            | Kind::WheelSwitch(_)
            | Kind::Tank(_)
            | Kind::Wheel(_) => 1,
            // PaddlingPool.ConsumptionAmount
            Kind::Liquid(x) if x.pool => 0,
            Kind::Liquid(x) => match (&x.pump, x.purifier.as_ref().and_then(|p| p.powered)) {
                (Some(p), _) => p.power_consumption,
                (None, Some((_, drain))) => drain,
                _ => 1,
            },
            Kind::Sprinkler(_) => 2,
            Kind::Hopper => crate::hopper::CONSUMPTION,
            Kind::Cctv => 3,
            Kind::Biofuel(x) => x.power_consumption,
            Kind::Igniter(x) => x.consumption,
            Kind::Tesla(x) => crate::tesla::consumption(x),
            Kind::Neon(x) => x.power_consumption,
            Kind::Elevator(_) => crate::elevator::CONSUMPTION,
            Kind::Microphone { power_cost, .. } => *power_cost,
            Kind::AutoTurret(_) => 10,
            Kind::Device(d) => d.consumption(),
            Kind::Unported(_) => self.unported(),
            _ => 0,
        }
    }

    /// `IsRootEntity()`.
    /// port: MicrophoneStandIOEntity.IsRootEntity — IsStatic, else IOEntity's false.
    pub fn is_root(&self) -> bool {
        if let Kind::Unported(_) = self {
            self.unported();
        }
        matches!(
            self,
            Kind::Generator(_) | Kind::Battery(_) | Kind::Splitter | Kind::Combiner(_) | Kind::Microphone { is_static: true, .. } | Kind::Solar(_) | Kind::Wheel(_) | Kind::Windmill(_) | Kind::Liquid(_) | Kind::PressurePad(_)
        ) || matches!(self, Kind::Device(d) if d.is_root())
    }

    /// Panics for an `Unported` class (see [`UNPORTED`]); returns for any other.
    pub fn unported(&self) -> i32 {
        if let Kind::Unported(ty) = self {
            std::panic::panic_any(format!("{UNPORTED}class {ty}"));
        }
        0
    }
}
