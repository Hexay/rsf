//! Oil pumps (WaterCatcher with `requireOilSwitchActive`, e.g. CrudeOilProducer) and the rig's
//! OilSwitchBroadcast receivers: the multiplier the active switches broadcast, the warm-up
//! before production (`OilProductionStartDelay`), its flag (Reserved6), the pumping flag (Reserved10).

use crate::catcher::{c, cm, toggle_producing};
use crate::graph::{Io, RESERVED6, RESERVED10, Send};
use crate::kind::Kind;
use crate::liquid::l;
use crate::trace::{float, int, traced};

pub const UPDATE_OIL_WARM_UP_FLAG: &str = "UpdateOilWarmUpFlag";
pub const CLEAR_WATER_MOVED_FLAG: &str = "ClearWaterMovedFlag";

fn is_oil_pump(io: &Io, id: u64) -> bool {
    io.nodes.get(&id).is_some_and(|n| matches!(&n.kind, Kind::Liquid(x) if x.catcher.as_ref().is_some_and(|c| c.require_oil_switch_active)))
}

/// Every registered receiver hears the broadcast (vanilla: any `IOilSwitchReceiver`; only catchers are ported).
fn is_receiver_catcher(io: &Io, id: u64) -> bool {
    io.nodes.get(&id).is_some_and(|n| matches!(&n.kind, Kind::Liquid(x) if x.catcher.is_some()))
}

/// port: OilSwitchBroadcast.RegisterReceiver
pub fn register_receiver(io: &mut Io, id: u64) {
    crate::trace::mark("OilSwitchBroadcast.RegisterReceiver");
    if !io.world.oil_receivers.contains(&id) {
        io.world.oil_receivers.push(id);
    }
}

/// port: OilSwitchBroadcast.DeregisterReceiver
pub fn deregister_receiver(io: &mut Io, id: u64) {
    if let Some(i) = io.world.oil_receivers.iter().position(|&x| x == id) {
        io.world.oil_receivers.swap_remove(i);
    }
}

/// port: OilSwitchBroadcast.TotalOutputLevel
fn total_output_level(io: &Io) -> f32 {
    let mut num = 0.0f32;
    for id in &io.world.oil_active {
        if let Some(Kind::OilSwitch { multiplier }) = io.nodes.get(id).map(|n| &n.kind) {
            num += multiplier;
        }
    }
    num
}

/// port: OilSwitchBroadcast.Broadcast
pub fn broadcast(io: &mut Io) {
    let total = total_output_level(io);
    for r in io.world.oil_receivers.clone() {
        if is_receiver_catcher(io, r) {
            on_oil_switch_toggled(io, r, total);
        }
    }
}

/// port: WaterCatcher.OnOilSwitchToggled
pub fn on_oil_switch_toggled(io: &mut Io, id: u64, new_value: f32) {
    traced(io, "WaterCatcher.OnOilSwitchToggled", Some(id), || vec![("newValue", float(new_value))], |io| {
        let was = c(io, id).current_oil_rig_multiplier > 0.0;
        cm(io, id).current_oil_rig_multiplier = new_value;
        if new_value > 0.0 && !was {
            let (t, delay) = (io.clock.time, io.world.oil_production_start_delay);
            let p = cm(io, id);
            p.oil_production_warm_up = t + if p.saved_oil_production_warm_up >= 0.0 { p.saved_oil_production_warm_up } else { delay };
            p.saved_oil_production_warm_up = -1.0;
        }
        toggle_producing(io, id, new_value > 0.0);
        update_oil_warm_up_flag(io, id);
    })
}

/// `(float)oilProductionWarmUp`: seconds left.
fn warm_up_left(io: &Io, id: u64) -> f32 {
    c(io, id).oil_production_warm_up - io.clock.time
}

/// port: WaterCatcher.IsOilWarmingUp
pub fn is_oil_warming_up(io: &Io, id: u64) -> bool {
    crate::trace::mark("WaterCatcher.IsOilWarmingUp");
    let p = c(io, id);
    p.require_oil_switch_active && p.current_oil_rig_multiplier > 0.0 && warm_up_left(io, id) > 0.0
}

/// port: WaterCatcher.UpdateOilWarmUpFlag — Reserved6, re-checked just after the warm-up ends.
pub fn update_oil_warm_up_flag(io: &mut Io, id: u64) {
    traced(io, "WaterCatcher.UpdateOilWarmUpFlag", Some(id), Vec::new, |io| {
        let flag = is_oil_warming_up(io, id);
        io.flags_scope(id, Some(Send::Update), |io| io.m(id).set(RESERVED6, flag));
        io.cancel_invoke(id, UPDATE_OIL_WARM_UP_FLAG);
        if flag {
            let left = warm_up_left(io, id);
            io.invoke_in(id, UPDATE_OIL_WARM_UP_FLAG, left + 0.1);
        }
    })
}

/// port: WaterCatcher.OnWaterMoved — LiquidContainer's is empty: an oil pump's Reserved10 until
/// `autofillTickRate * 2 + 1` s after the last push.
pub fn on_water_moved(io: &mut Io, id: u64, amount: i32) {
    if !is_oil_pump(io, id) {
        return;
    }
    traced(io, "WaterCatcher.OnWaterMoved", Some(id), || vec![("amount", int(amount))], |io| {
        io.flags_scope(id, Some(Send::Flags), |io| io.m(id).set(RESERVED10, true));
        io.cancel_invoke(id, CLEAR_WATER_MOVED_FLAG);
        let rate = l(io, id).autofill_tick_rate;
        io.invoke_in(id, CLEAR_WATER_MOVED_FLAG, rate * 2.0 + 1.0);
    })
}

/// port: WaterCatcher.ClearWaterMovedFlag
pub fn clear_water_moved_flag(io: &mut Io, id: u64) {
    io.flags_scope(id, Some(Send::Flags), |io| io.m(id).set(RESERVED10, false));
}

/// port: WaterCatcher.PostServerLoad — every catcher's Reserved10 off (local), an oil pump's
/// warm-up flag.
pub fn post_server_load(io: &mut Io, id: u64) {
    crate::trace::mark("WaterCatcher.PostServerLoad");
    if io.n(id).has(RESERVED10) {
        io.flags_scope(id, None, |io| io.m(id).set(RESERVED10, false));
    }
    if c(io, id).require_oil_switch_active {
        update_oil_warm_up_flag(io, id);
    }
}

/// [`post_server_load`] for every WaterCatcher, in net id order.
pub fn post_server_load_all(io: &mut Io) {
    let ids: Vec<u64> = io.nodes.of(|k| matches!(k, Kind::Liquid(_))).filter(|n| matches!(&n.kind, Kind::Liquid(x) if x.catcher.is_some())).map(|n| n.id).collect();
    for id in ids {
        post_server_load(io, id);
    }
}

/// port: WaterCatcher.Save — an oil pump's `ioEntity.genericFloat1`: on disk the warm-up left
/// (≥ 0) while the rig runs, else the saved one; on the network the warm-up left while warming.
pub fn save_generic_float1(io: &Io, id: u64, for_disk: bool) -> Option<f32> {
    let p = c(io, id);
    if !p.require_oil_switch_active {
        return None;
    }
    let left = warm_up_left(io, id);
    Some(match (for_disk, p.current_oil_rig_multiplier > 0.0) {
        (true, true) => left.max(0.0),
        (true, false) => p.saved_oil_production_warm_up,
        (false, _) => if is_oil_warming_up(io, id) { left } else { 0.0 },
    })
}
