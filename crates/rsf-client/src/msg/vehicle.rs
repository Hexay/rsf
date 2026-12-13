//! RPCs a driven vehicle sends its group every network tick, and its one-off failures. Packed
//! input bytes are kept as sent; the unpacking is each writer's (`UpdateClients`).

use super::RpcDef;

#[derive(Debug, Clone, PartialEq)]
pub enum VehicleEvent {
    /// `inputs`: throttle (low nibble, 0..14 around 7) and brake (high nibble); `fuel`: 0..255.
    ModularCar { steer_angle: f32, inputs: u8, wheel_velocity: f32, fuel: u8, handbrake: bool },
    /// `extra`: the sidecar angle (`BikeUpdateSC`) or the sprint left (`BikeUpdateSP`).
    Bike { time: f32, steer_angle: f32, inputs: u8, wheel_velocity: f32, fuel: f32, extra: Option<f32> },
    Snowmobile { steer: f32, inputs: u8, wheel_velocity: f32, fuel: f32 },
    /// `inputs`: throttle (low nibble) and up/down (high nibble); `fuel`: whole units.
    Submarine { rudder: f32, inputs: u8, fuel: i32, oxygen: f32 },
    /// `inputs`: throttle, steer and avoidance steer in 2 bits each.
    Horse { stamina: f32, max_stamina: f32, gait: u8, inputs: u8, variation: u8 },
    Train { time: f32, front_bogie_yaw: f32, rear_bogie_yaw: f32 },
    BatteringRam { time: f32, steer: f32, inputs: u8, wheel_velocity: f32, fuel: u8, door_angle: f32 },
    /// A train engine's `EngineSpeeds`.
    Throttle(i8),
    TrackSelection(i8),
    /// A diver propulsion vehicle: fuel units and a 0..12 gauge.
    DpvFuel { amount: u16, gauge: u8 },
    TugboatFuel(i32),
    /// `no_engine`: a modular car without a working engine, or waterlogged.
    EngineStartFailed { no_engine: bool },
    MountingBlocked,
    TooShallowToMount,
    /// `seat`: a kayak's paddler.
    Paddled { direction: i32, seat: Option<i32> },
    Horn,
}

pub(super) const RPCS: &[RpcDef] = &[
    rpc!("ModularCarUpdate", "ModularCar.UpdateClients", |r| VehicleEvent::ModularCar {
        steer_angle: r.f32()?,
        inputs: r.u8()?,
        wheel_velocity: r.f32()?,
        fuel: r.u8()?,
        handbrake: r.bool()?,
    }),
    rpc!("BikeUpdate", "Bike.SendClientRPC", |r| VehicleEvent::Bike {
        time: r.f32()?,
        steer_angle: r.f32()?,
        inputs: r.u8()?,
        wheel_velocity: r.f32()?,
        fuel: r.f32()?,
        extra: None,
    }),
    rpc!("BikeUpdateSC", "Bike.SendClientRPC", |r| VehicleEvent::Bike {
        time: r.f32()?,
        steer_angle: r.f32()?,
        inputs: r.u8()?,
        wheel_velocity: r.f32()?,
        fuel: r.f32()?,
        extra: Some(r.f32()?),
    }),
    rpc!("BikeUpdateSP", "Bike.SendClientRPC", |r| VehicleEvent::Bike {
        time: r.f32()?,
        steer_angle: r.f32()?,
        inputs: r.u8()?,
        wheel_velocity: r.f32()?,
        fuel: r.f32()?,
        extra: Some(r.f32()?),
    }),
    rpc!("SnowmobileUpdate", "Snowmobile.UpdateClients", |r| VehicleEvent::Snowmobile {
        steer: r.f32()?,
        inputs: r.u8()?,
        wheel_velocity: r.f32()?,
        fuel: r.f32()?,
    }),
    rpc!("SubmarineUpdate", "BaseSubmarine.UpdateClients", |r| VehicleEvent::Submarine {
        rudder: r.f32()?,
        inputs: r.u8()?,
        fuel: r.i32()?,
        oxygen: r.f32()?,
    }),
    rpc!("CLIENT_HorseUpdate", "RidableHorse.UpdateClients", |r| VehicleEvent::Horse {
        stamina: r.f32()?,
        max_stamina: r.f32()?,
        gait: r.u8()?,
        inputs: r.u8()?,
        variation: r.u8()?,
    }),
    rpc!("BaseTrainUpdate", "TrainCar.UpdateClients", |r| VehicleEvent::Train {
        time: r.f32()?,
        front_bogie_yaw: r.f32()?,
        rear_bogie_yaw: r.f32()?,
    }),
    rpc!("CLIENT_BatteringRamUpdate", "BatteringRam.UpdateClients", |r| VehicleEvent::BatteringRam {
        time: r.f32()?,
        steer: r.f32()?,
        inputs: r.u8()?,
        wheel_velocity: r.f32()?,
        fuel: r.u8()?,
        door_angle: r.f32()?,
    }),
    rpc!("SetThrottle", "TrainEngine.SetThrottle", |r| VehicleEvent::Throttle(r.i8()?)),
    rpc!("SetTrackSelection", "TrainCar.SetTrackSelection", |r| VehicleEvent::TrackSelection(r.i8()?)),
    rpc!("CL_SetFuel", "DiverPropulsionVehicle.SendClientFuelInfo", |r| VehicleEvent::DpvFuel { amount: r.u16()?, gauge: r.u8()? }),
    rpc!("SetFuelAmount", "Tugboat.VehicleFixedUpdate", |r| VehicleEvent::TugboatFuel(r.i32()?)),
    rpc!("EngineStartFailed", "ModularCar.OnEngineStartFailed", |r| VehicleEvent::EngineStartFailed {
        no_engine: r.remaining() != 0 && r.bool()?,
    }),
    rpc!("CL_EngineStartFailed", "DiverPropulsionVehicle.OnEngineStartFailed", VehicleEvent::EngineStartFailed { no_engine: false }),
    rpc!("CL_MountingBlocked", "DiverPropulsionVehicle.AttemptMount", VehicleEvent::MountingBlocked),
    rpc!("CL_TooShallowToMount", "DiverPropulsionVehicle.AttemptMount", VehicleEvent::TooShallowToMount),
    rpc!("OnPaddled", "Kayak.DriverInput", |r| VehicleEvent::Paddled {
        direction: r.i32()?,
        seat: if r.remaining() == 0 { None } else { Some(r.i32()?) },
    }),
    rpc!("DoHornSound", "CargoShip.PlayHorn", VehicleEvent::Horn),
];
