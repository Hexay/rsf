//! WaterWell: a LiquidContainer a player pumps by hand.

use crate::graph::{Io, RESERVED3, RESERVED4, Send};
use crate::liquid::{self, l, lm};
use crate::trace::traced;

#[derive(Debug, Clone, PartialEq)]
pub struct Well {
    pub calories_per_pump: f32,
    pub pressure_per_pump: f32,
    pub water_per_pump: i32,
    pub current_pressure: f32,
}

impl Default for Well {
    fn default() -> Self {
        Self { calories_per_pump: 5.0, pressure_per_pump: 0.2, water_per_pump: 50, current_pressure: 0.0 }
    }
}

pub const STOP_PUMP: &str = "StopPump";
pub const PRODUCE: &str = "Produce";
pub const TAP_OFF: &str = "TapOff";

/// `id`'s well state, `None` for any other entity.
pub fn well(io: &Io, id: u64) -> Option<&Well> {
    match &io.nodes.get(&id)?.kind {
        crate::kind::Kind::Liquid(x) => x.well.as_ref(),
        _ => None,
    }
}

/// WaterWell.RPC_Pump's `Pumping` flag, set before the calories go.
pub fn start_pump(io: &mut Io, id: u64) {
    io.set_flag(id, RESERVED4, true);
}

/// WaterWell.RPC_Pump after the calories: pressure, the two invokes, the immediate update.
pub fn build_pressure(io: &mut Io, id: u64) {
    let Some(w) = lm(io, id).well.as_mut() else { return };
    w.current_pressure = (w.current_pressure + w.pressure_per_pump).clamp(0.0, 1.0);
    let pressure = w.current_pressure;
    io.invoke_in(id, STOP_PUMP, 1.8);
    if pressure >= 0.0 {
        io.cancel_invoke(id, PRODUCE);
        io.invoke_in(id, PRODUCE, 1.0);
    }
    io.send(id, Send::Immediate);
}

/// port: WaterWell.StopPump
pub fn stop_pump(io: &mut Io, id: u64) {
    traced(io, "WaterWell.StopPump", Some(id), Vec::new, |io| {
        io.flags_scope(id, None, |io| io.m(id).set(RESERVED4, false));
        io.send(id, Send::Immediate);
    })
}

/// port: WaterWell.Produce
pub fn produce(io: &mut Io, id: u64) {
    traced(io, "WaterWell.Produce", Some(id), Vec::new, |io| {
        let x = l(io, id);
        if let (Some(short), Some(n)) = (x.default_liquid.clone(), x.well.as_ref().map(|w| w.water_per_pump)) {
            liquid::add_item(io, id, &short, n);
        }
        io.flags_scope(id, None, |io| io.m(id).set(RESERVED3, true));
        schedule_tap_off(io, id);
        io.send(id, Send::Immediate);
    })
}

/// port: WaterWell.ScheduleTapOff
pub fn schedule_tap_off(io: &mut Io, id: u64) {
    traced(io, "WaterWell.ScheduleTapOff", Some(id), Vec::new, |io| {
        io.cancel_invoke(id, TAP_OFF);
        io.invoke_in(id, TAP_OFF, 1.0);
    })
}

/// port: WaterWell.TapOff
pub fn tap_off(io: &mut Io, id: u64) {
    traced(io, "WaterWell.TapOff", Some(id), Vec::new, |io| io.set_flag(id, RESERVED3, false))
}

/// port: WaterWell.OnItemAddedOrRemoved
pub fn on_item_added_or_removed(io: &mut Io, id: u64, added: bool) {
    traced(io, "WaterWell.OnItemAddedOrRemoved", Some(id), || vec![("added", crate::trace::flag(added))], |io| {
        liquid::on_item_added_or_removed(io, id, added);
        io.send(id, Send::Update);
    })
}

/// port: WaterWell.GetWaterAmount
pub fn get_water_amount(io: &Io, id: u64) -> f32 {
    l(io, id).item.as_ref().map_or(0.0, |i| i.amount as f32)
}
