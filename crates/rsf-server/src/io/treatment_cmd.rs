//! The Water Treatment Plant's console commands (`[ServerVar]` methods, admin only: `admin::find`)
//! and its field ServerVars forwarded live into the graph (`conn::convars::apply`).

use bevy_ecs::prelude::*;

use super::with_io;
use crate::console::Arg;

/// port: WaterTreatmentFlowRateBroadcast.force_flow_rate — `GetFloat(0, -1)` as the override, Refresh.
#[crate::probe::hit]
pub fn force_flow_rate(world: &mut World, arg: &Arg) -> String {
    let rate = arg.args.float(0, -1.0);
    with_io(world, |io| rsf_io::treatment::force_flow_rate(io, &arg.full, rate))
}

/// port: WaterTreatmentFlowRateBroadcast.get_num_listeners
#[crate::probe::hit]
pub fn get_num_listeners(world: &mut World, _arg: &Arg) -> String {
    with_io(world, rsf_io::treatment::get_num_listeners)
}

/// port: WaterTreatmentFlowRateBroadcast.get_num_broadcasters
#[crate::probe::hit]
pub fn get_num_broadcasters(world: &mut World, _arg: &Arg) -> String {
    with_io(world, rsf_io::treatment::get_num_broadcasters)
}

/// port: WaterTreatmentWaterTank.force_pressure — `GetInt(0, 200)` into every tank.
#[crate::probe::hit]
pub fn force_pressure(world: &mut World, arg: &Arg) -> String {
    let v = arg.args.int(0, 200);
    with_io(world, |io| rsf_io::tank::force_pressure(io, &arg.full, v))
}

/// port: WaterTreatmentWaterTank.debug_wtp_pressure
#[crate::probe::hit]
pub fn debug_wtp_pressure(world: &mut World, _arg: &Arg) -> String {
    with_io(world, rsf_io::tank::debug_pressure)
}

/// A set of one of the plant's field ServerVars into the graph's statics; false for other names.
pub fn set_convar(world: &mut World, name: &str, value: &str) -> bool {
    let field: fn(&mut rsf_io::graph::World) -> &mut f32 = match name {
        "watertreatmentwatertank.maxflowrateperminute" => |w| &mut w.tank_max_flow_rate_per_minute,
        "watertreatmentwatertank.maximumpressure" => |w| &mut w.tank_maximum_pressure,
        "watertreatmentwatertank.pressuredecayperminute" => |w| &mut w.tank_pressure_decay_per_minute,
        "watertreatmentwatercatcher.evaporationperminute" => |w| &mut w.evaporation_per_minute,
        _ => return false,
    };
    if let Ok(v) = value.parse() {
        with_io(world, |io| *field(&mut io.world) = v);
    }
    true
}
