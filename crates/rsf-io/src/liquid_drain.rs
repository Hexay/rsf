//! LiquidContainer's drain: the On fluid consumers downhill drink their `DesiredPower` a second.

use crate::base;
use crate::graph::{Io, IoType, ON};
use crate::liquid::{DEDUCT_FUEL, get_liquid_item, has_liquid_item, is_liquid, l, lm, remove_item};
use crate::trace::traced;
use crate::{fluid, virt};

/// port: LiquidContainer.UpdateDrainAmount — the On consumers down the fluid outputs drink
/// their `DesiredPower` a second (`DeductFuel`).
pub fn update_drain_amount(io: &mut Io, id: u64) {
    traced(io, "LiquidContainer.UpdateDrainAmount", Some(id), Vec::new, |io| {
        let mut amount = 0;
        if let Some(short) = get_liquid_item(io, id).map(|i| i.short.clone()) {
            let mut checked = Vec::new();
            for k in 0..io.n(id).outputs.len() {
                let s = io.n(id).outputs[k].clone();
                if s.ty != IoType::Fluidic {
                    continue;
                }
                let Some(to) = io.connected(id, k, false) else { continue };
                if fluid::input_type(io, to, s.connected_to_slot) == Some(IoType::Fluidic) {
                    let from = fluid::transform_point(io, id, s.handle);
                    let depth = io.conv.backtracking * 2;
                    calculate_drain(io, id, to, from, depth, &mut amount, id, &short, &mut checked);
                }
            }
        }
        let drain = base::clamp(amount, 0, l(io, id).max_output_flow);
        lm(io, id).current_drain_amount = drain;
        let invoking = io.is_invoking(id, DEDUCT_FUEL);
        if drain <= 0 && invoking {
            io.cancel_invoke(id, DEDUCT_FUEL);
        } else if drain > 0 && !invoking {
            io.invoke_repeating(id, DEDUCT_FUEL, 0.0, 1.0);
        }
    })
}

#[allow(clippy::too_many_arguments)]
fn calculate_drain(io: &mut Io, me: u64, ent: u64, from: [f32; 3], depth: i32, amount: &mut i32, last: u64, short: &str, checked: &mut Vec<u64>) {
    if ent == me || depth <= 0 || is_liquid(io, ent) || checked.contains(&ent) {
        return;
    }
    checked.push(ent);
    if !fluid::block_fluid_draining(io, ent) && io.n(ent).has(ON) {
        *amount += virt::desired_power(io, ent, 0);
        virt::set_fuel_type(io, ent, Some(short), Some(me));
        let list = &mut lm(io, me).connected_list;
        if !list.contains(&ent) {
            list.push(ent);
        }
    }
    if !fluid::allow_liquid_passthrough(io, ent, last, from) {
        return;
    }
    for k in 0..io.n(ent).outputs.len() {
        let s = io.n(ent).outputs[k].clone();
        if s.ty != IoType::Fluidic {
            continue;
        }
        let Some(to) = io.connected(ent, k, false).filter(|&t| t != ent) else { continue };
        if fluid::input_type(io, to, s.connected_to_slot) == Some(IoType::Fluidic) {
            let p = fluid::transform_point(io, ent, s.handle);
            calculate_drain(io, me, to, p, depth - 1, amount, ent, short, checked);
        }
    }
}

/// port: LiquidContainer.DeductFuel
pub fn deduct_fuel(io: &mut Io, id: u64) {
    traced(io, "LiquidContainer.DeductFuel", Some(id), Vec::new, |io| {
        if !has_liquid_item(io, id) {
            return;
        }
        let x = lm(io, id);
        let drain = x.current_drain_amount;
        let Some(i) = x.item.as_mut() else { return };
        i.amount -= drain;
        x.dirty = true;
        if i.amount <= 0 {
            remove_item(io, id);
        }
    })
}
