//! Player and monument IO devices ported after the core graph: each a [`Device`] under
//! `Kind::Device`, dispatched from `virt`'s default arms through [`virt`] (then the base).
//! Engine state they read (fuel, ammo, targets, a parent oven) is the host's, mirrored in.

pub mod cable;
pub mod fuel;
pub mod media;
pub mod reactive;
pub mod sam;
pub mod sensors;
pub mod virt;

#[derive(Debug, Clone, PartialEq)]
pub enum Device {
    FuelGenerator(fuel::FuelGenerator),
    /// SmartAlarm: IOStateChanged only (On follows the input; `Value` is the app's, whose push is
    /// not ported).
    SmartAlarm { value: bool },
    Seismic(sensors::Seismic),
    Reactive(reactive::Reactive),
    /// ElectricFurnaceIO: `PowerConsumption`; `parent_on` = the parent oven's `IsOn` (None: no
    /// parent), mirrored by the host.
    FurnaceIo { consumption: i32, parent_on: Option<bool> },
    SamSite(sam::Sam),
    /// CableTunnel: four straight passthroughs (`inputAmounts`).
    CableTunnel([i32; 4]),
    /// CommandBlock: `currentPower` (the console command is the host's).
    CommandBlock { current_power: i32 },
    /// DeployableBoomBox: `PowerUsageWhilePlaying`.
    BoomBox { power_usage: i32 },
    /// Telephone: a call rings or runs (the host's `PhoneController`).
    Telephone { in_call: bool },
    /// ModularCarGarage: On while powered (`needsElectricity`); the lift is the host's.
    CarGarage { needs_electricity: bool },
}

impl Device {
    /// `ConsumptionAmount()`.
    pub fn consumption(&self) -> i32 {
        match self {
            Device::FuelGenerator(_) | Device::CommandBlock { .. } => 0,
            Device::FurnaceIo { consumption, .. } => *consumption,
            Device::SamSite(_) => sam::CONSUMPTION,
            Device::BoomBox { .. } => 10,
            Device::CarGarage { .. } => 5,
            Device::SmartAlarm { .. } | Device::Seismic(_) | Device::Reactive(_) | Device::CableTunnel(_) | Device::Telephone { .. } => 1,
        }
    }

    /// `IsRootEntity()`.
    pub fn is_root(&self) -> bool {
        matches!(self, Device::FuelGenerator(_) | Device::Reactive(_))
    }
}

/// The default `Device` of a vanilla type.
pub fn of_type(ty: &str) -> Option<Device> {
    Some(match ty {
        "FuelGenerator" => Device::FuelGenerator(Default::default()),
        "SmartAlarm" => Device::SmartAlarm { value: false },
        "SeismicSensor" => Device::Seismic(Default::default()),
        "ReactiveTarget" => Device::Reactive(Default::default()),
        "ElectricFurnaceIO" => Device::FurnaceIo { consumption: 3, parent_on: None },
        "SamSite" => Device::SamSite(Default::default()),
        "CableTunnel" => Device::CableTunnel([0; 4]),
        "CommandBlock" => Device::CommandBlock { current_power: 0 },
        "DeployableBoomBox" => Device::BoomBox { power_usage: 10 },
        "Telephone" => Device::Telephone { in_call: false },
        "ModularCarGarage" => Device::CarGarage { needs_electricity: true },
        _ => return None,
    })
}
