//! LiquidContainer's autofill: the containers downhill it pushes into (`UpdatePushLiquidTargets`)
//! and the transfer tick (`PushLiquidThroughOutputs`).

use crate::graph::{Io, IoType};
use crate::liquid::{PUSH_LIQUID, UPDATE_PUSH_TARGETS, accepts, add_item, get_liquid_item, has_liquid_item, is_liquid, l, lm, remove_item};
use crate::trace::traced;
use crate::{conn, fluid};

/// port: LiquidContainer.UpdatePushLiquidTargets
pub fn update_push_liquid_targets(io: &mut Io, id: u64) {
    traced(io, "LiquidContainer.UpdatePushLiquidTargets", Some(id), Vec::new, |io| {
        lm(io, id).push_targets.clear();
        let depth = io.conv.backtracking * 2;
        if !has_liquid_item(io, id) || conn::is_connected_to(io, id, id, None, depth, false) {
            return;
        }
        let (short, amount) = get_liquid_item(io, id).map(|i| (i.short.clone(), i.amount)).unwrap_or_default();
        let mut checked = Vec::new();
        for k in 0..io.n(id).outputs.len() {
            let s = io.n(id).outputs[k].clone();
            if s.ty != IoType::Fluidic {
                continue;
            }
            let Some(to) = io.connected(id, k, false) else { continue };
            if fluid::input_type(io, to, s.connected_to_slot) == Some(IoType::Fluidic) {
                let depth = io.conv.backtracking * 4;
                check_push_liquid(io, id, to, &short, amount, id, depth, &mut checked);
            }
        }
        if !l(io, id).push_targets.is_empty() {
            let rate = l(io, id).autofill_tick_rate;
            io.invoke_randomized(id, PUSH_LIQUID, 0.0, rate, rate * 0.2);
        }
    })
}

#[allow(clippy::too_many_arguments)]
fn check_push_liquid(io: &mut Io, me: u64, connected: u64, short: &str, amount: i32, from: u64, depth: i32, checked: &mut Vec<u64>) {
    if depth <= 0 || amount <= 0 {
        return;
    }
    let backtracking = io.conv.backtracking;
    let src = fluid::find_gravity_source(io, connected, backtracking * 2, true);
    if src.is_some_and(|(g, p)| !fluid::allow_liquid_passthrough(io, connected, g, p)) || connected == me || crate::liquid::consider_connected_to(io, me, connected) {
        return;
    }
    // `connected is ContainerIOEntity`: the ported ones are the liquid containers
    if is_liquid(io, connected) && !l(io, me).push_targets.contains(&connected) && accepts(io, connected, short, amount) {
        lm(io, me).push_targets.push(connected);
        return;
    }
    for k in 0..io.n(connected).outputs.len() {
        let s = io.n(connected).outputs[k].clone();
        let Some(to) = io.connected(connected, k, false) else { continue };
        if to == from || fluid::input_type(io, to, s.connected_to_slot) != Some(IoType::Fluidic) || checked.contains(&to) {
            continue;
        }
        checked.push(to);
        let p = fluid::transform_point(io, connected, s.handle);
        if fluid::allow_liquid_passthrough(io, to, from, p) {
            check_push_liquid(io, me, to, short, amount, from, depth - 1, checked);
            if l(io, me).push_targets.len() >= 12 {
                break;
            }
        }
    }
}

/// port: LiquidContainer.PushLiquidThroughOutputs — `autofillTickAmount` shared between the
/// targets that take this liquid, 10 s after an item arrived at the earliest.
pub fn push_liquid_through_outputs(io: &mut Io, id: u64) {
    let leave_water_behind = io.conv.water_leave_behind;
    traced(io, "LiquidContainer.PushLiquidThroughOutputs", Some(id), Vec::new, |io| {
        if l(io, id).water_transfer_start_time - io.clock.time > 0.0 {
            return;
        }
        if !has_liquid_item(io, id) {
            io.cancel_invoke(id, PUSH_LIQUID);
            return;
        }
        let Some((short, mut left)) = get_liquid_item(io, id).map(|i| (i.short.clone(), i.amount)) else { return };
        let targets = l(io, id).push_targets.clone();
        let mut moved = 0;
        if !targets.is_empty() {
            let mut num2 = crate::base::clamp(l(io, id).autofill_tick_amount, 0, left) / targets.len() as i32;
            if num2 == 0 && left > 0 {
                num2 = left;
            }
            if leave_water_behind && num2 == left {
                num2 -= 1;
            }
            if num2 == 0 {
                return;
            }
            for t in targets {
                if !io.nodes.get(&t).is_some_and(|n| !n.destroyed) {
                    // `pushTarget.inventory == null`: a destroyed target
                    if !io.is_invoking(id, UPDATE_PUSH_TARGETS) {
                        io.invoke_in(id, UPDATE_PUSH_TARGETS, 0.1);
                    }
                    continue;
                }
                if !accepts(io, t, &short, left) || l(io, t).item.as_ref().is_some_and(|i| i.short != short) {
                    continue;
                }
                let tl = l(io, t);
                let have = tl.item.as_ref().map_or(0, |i| i.amount);
                let n = crate::base::clamp(num2, 0, (tl.max_stack - have).max(0));
                add_item(io, t, &short, n);
                moved += n;
                left -= n;
                let x = lm(io, id);
                x.dirty = true;
                if let Some(i) = x.item.as_mut() {
                    i.amount = left;
                }
                if left <= 0 {
                    break;
                }
            }
        }
        if moved > 0 {
            crate::oil::on_water_moved(io, id, moved);
        }
        if left <= 0 || l(io, id).push_targets.is_empty() {
            if left <= 0 {
                remove_item(io, id);
            }
            io.cancel_invoke(id, PUSH_LIQUID);
        }
    })
}
