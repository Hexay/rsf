//! IOEntity's own logic (decomp `IOEntity.cs`). Virtual calls go through `virt`.

use crate::graph::{Io, IoType, QueueType, Send};
use crate::trace::{flag, int, traced};
use crate::{fluid, virt};

/// port: IOEntity.GetFrameBudgetForQueue
pub fn get_frame_budget_for_queue(io: &mut Io, q: QueueType) -> f32 {
    traced(io, "IOEntity.GetFrameBudgetForQueue", None, || vec![("type", int(q as i32))], |io| io.conv.budgets[q as usize])
}

/// port: IOEntity.IsFlickering
pub fn is_flickering(io: &mut Io, id: u64) -> bool {
    traced(io, "IOEntity.IsFlickering", Some(id), Vec::new, |io| {
        let n = io.n(id);
        n.changed_count > 5 && io.clock.realtime - n.last_change_time < 1.0
    })
}

/// port: IOEntity.UpdateUsedOutputs
pub fn update_used_outputs(io: &mut Io, id: u64) {
    traced(io, "IOEntity.UpdateUsedOutputs", Some(id), Vec::new, |io| {
        let used = (0..io.n(id).outputs.len()).filter(|&i| io.connected(id, i, false).is_some_and(|c| !io.n(c).destroyed)).count();
        io.m(id).cached_outputs_used = used as i32;
    })
}

/// port: IOEntity.MarkDirty
pub fn mark_dirty(io: &mut Io, id: u64) {
    traced(io, "IOEntity.MarkDirty", Some(id), Vec::new, |io| {
        update_used_outputs(io, id);
        touch_io_state(io, id);
    })
}

/// port: IOEntity.TouchIOState (server side; no class overrides it)
pub fn touch_io_state(io: &mut Io, id: u64) {
    touch_internal(io, id);
}

/// port: IOEntity.MarkDirtyForceUpdateOutputs
pub fn mark_dirty_force_update_outputs(io: &mut Io, id: u64) {
    traced(io, "IOEntity.MarkDirtyForceUpdateOutputs", Some(id), Vec::new, |io| {
        io.m(id).ensure_outputs_updated = true;
        mark_dirty(io, id);
    })
}

/// The passthrough `UpdateFromInput`/`TouchInternal` compare: 999 under `infiniteIoPower` for
/// player-placed electrics.
fn passthrough_now(io: &mut Io, id: u64) -> i32 {
    let p = virt::get_passthrough_amount(io, id, 0);
    if io.conv.infinite_power && io.n(id).queue_type() == QueueType::ElectricLowPriority { 999 } else { p }
}

/// port: IOEntity.TouchInternal (no IO class here sets `PreventDuplicatesInQueue`)
pub fn touch_internal(io: &mut Io, id: u64) {
    traced(io, "IOEntity.TouchInternal", Some(id), Vec::new, |io| {
        let num = passthrough_now(io, id);
        let changed = io.n(id).last_passthrough_energy != num;
        io.m(id).last_passthrough_energy = num;
        if changed {
            let e = io.n(id).current_energy;
            virt::io_state_changed(io, id, e, 0);
            io.m(id).ensure_outputs_updated = true;
        }
        io.enqueue(id);
    })
}

/// port: IOEntity.DesiredPower
pub fn desired_power(io: &mut Io, id: u64, input: i32) -> i32 {
    traced(io, "IOEntity.DesiredPower", Some(id), || vec![("inputIndex", int(input))], |io| {
        if !io.n(id).inputs[input as usize].main_power_slot {
            return 0;
        }
        let num = io.n(id).consumption();
        if is_flickering(io, id) {
            return num;
        }
        if io.n(id).current_energy < num { 0 } else { num }
    })
}

/// port: IOEntity.CalculateCurrentEnergy
pub fn calculate_current_energy(io: &mut Io, id: u64, amount: i32, slot: i32) -> i32 {
    traced(io, "IOEntity.CalculateCurrentEnergy", Some(id), || vec![("inputAmount", int(amount)), ("inputSlot", int(slot))], |_| amount)
}

/// port: IOEntity.GetCurrentEnergy
pub fn get_current_energy(io: &mut Io, id: u64) -> i32 {
    traced(io, "IOEntity.GetCurrentEnergy", Some(id), Vec::new, |io| {
        let n = io.n(id);
        clamp(n.current_energy - n.consumption(), 0, n.current_energy)
    })
}

/// port: IOEntity.GetPassthroughAmount
pub fn get_passthrough_amount(io: &mut Io, id: u64, slot: i32) -> i32 {
    traced(io, "IOEntity.GetPassthroughAmount", Some(id), || vec![("outputSlot", int(slot))], |io| {
        if slot < 0 || slot as usize >= io.n(id).outputs.len() {
            return 0;
        }
        let used = io.n(id).cached_outputs_used;
        let div = if used == 0 { 1 } else { used };
        virt::get_current_energy(io, id) / div
    })
}

/// port: IOEntity.UpdateHasPower
pub fn update_has_power(io: &mut Io, id: u64, amount: i32, slot: i32) {
    traced(io, "IOEntity.UpdateHasPower", Some(id), || vec![("inputAmount", int(amount)), ("inputSlot", int(slot))], |io| {
        let p = virt::get_has_power(io, id, amount, slot);
        io.m(id).set(crate::graph::RESERVED8, p);
    })
}

/// port: IOEntity.GetHasPower
pub fn get_has_power(io: &mut Io, id: u64, amount: i32, slot: i32) -> bool {
    traced(io, "IOEntity.GetHasPower", Some(id), || vec![("inputAmount", int(amount)), ("inputSlot", int(slot))], |io| {
        amount >= io.n(id).consumption() && amount > 0
    })
}

/// port: IOEntity.UpdateFromInput
pub fn update_from_input(io: &mut Io, id: u64, amount: i32, slot: i32) {
    traced(io, "IOEntity.UpdateFromInput", Some(id), || vec![("inputAmount", int(amount)), ("inputSlot", int(slot))], |io| {
        if io.hooks.as_mut().is_some_and(|h| h.on_input_update(id, amount, slot)) {
            return;
        }
        let n = io.n(id);
        let ty = n.inputs[slot as usize].ty;
        if ty != n.io_type || ty == IoType::Industrial {
            virt::io_state_changed(io, id, amount, slot);
            return;
        }
        virt::update_has_power(io, id, amount, slot);
        let last = io.n(id).current_energy;
        io.m(id).last_energy = last;
        let cur = virt::calculate_current_energy(io, id, amount, slot);
        io.m(id).current_energy = cur;
        let num = passthrough_now(io, id);
        let changed = io.n(id).last_passthrough_energy != num;
        io.m(id).last_passthrough_energy = num;
        if cur != last || changed {
            virt::io_state_changed(io, id, amount, slot);
            io.m(id).ensure_outputs_updated = true;
        }
        io.enqueue(id);
    })
}

/// port: IOEntity.IOStateChanged — the flicker counter.
pub fn io_state_changed(io: &mut Io, id: u64, amount: i32, slot: i32) {
    traced(io, "IOEntity.IOStateChanged", Some(id), || vec![("inputAmount", int(amount)), ("inputSlot", int(slot))], |io| {
        let now = io.clock.realtime;
        let n = io.m(id);
        n.changed_count = if now - n.last_change_time > 1.0 { 1 } else { n.changed_count + 1 };
        n.last_change_time = now;
    })
}

/// port: IOEntity.OnCircuitChanged
pub fn on_circuit_changed(io: &mut Io, id: u64, force: bool) {
    traced(io, "IOEntity.OnCircuitChanged", Some(id), || vec![("forceUpdate", flag(force))], |io| {
        if force {
            mark_dirty_force_update_outputs(io, id);
        }
    })
}

/// port: IOEntity.SendChangedToRoot
pub fn send_changed_to_root(io: &mut Io, id: u64, force: bool) {
    traced(io, "IOEntity.SendChangedToRoot", Some(id), || vec![("forceUpdate", flag(force))], |io| {
        let mut existing = Vec::new();
        send_changed_to_root_recursive(io, id, force, &mut existing);
    })
}

/// port: IOEntity.SendChangedToRootRecursive
fn send_changed_to_root_recursive(io: &mut Io, id: u64, force: bool, existing: &mut Vec<u64>) {
    let root = io.n(id).kind.is_root();
    if existing.contains(&id) {
        return;
    }
    existing.push(id);
    let mut upstream = false;
    for i in 0..io.n(id).inputs.len() {
        if !io.n(id).inputs[i].main_power_slot {
            continue;
        }
        let Some(e) = io.connected(id, i, true) else { continue };
        if existing.contains(&e) {
            continue;
        }
        upstream = true;
        if force {
            io.m(e).ensure_outputs_updated = true;
        }
        send_changed_to_root_recursive(io, e, force, existing);
    }
    if root {
        virt::on_circuit_changed(io, id, force && !upstream);
    }
}

/// port: IOEntity.ResetIOState — empty in the base.
pub fn reset_io_state(io: &mut Io, id: u64) {
    traced(io, "IOEntity.ResetIOState", Some(id), Vec::new, |_| {})
}

/// port: IOEntity.ShouldUpdateOutputs
pub fn should_update_outputs(io: &mut Io, id: u64) -> bool {
    traced(io, "IOEntity.ShouldUpdateOutputs", Some(id), Vec::new, |io| {
        if io.clock.realtime - io.n(id).last_update_time < io.conv.responsetime {
            io.m(id).last_update_blocked_frame = io.clock.frame;
            io.enqueue(id);
            return false;
        }
        io.m(id).last_update_time = io.clock.realtime;
        // SendIONetworkUpdate: PowerCounter's override sends a full update
        let s = if matches!(io.n(id).kind, crate::kind::Kind::Counter(_)) { Send::Update } else { Send::Flags };
        io.send(id, s);
        if io.n(id).outputs.is_empty() {
            io.m(id).ensure_outputs_updated = false;
            return false;
        }
        true
    })
}

/// port: IOEntity.UpdateOutputs — a fluid output feeds nothing uphill of its handle.
pub fn update_outputs(io: &mut Io, id: u64) {
    traced(io, "IOEntity.UpdateOutputs", Some(id), Vec::new, |io| {
        if !should_update_outputs(io, id) || !io.n(id).ensure_outputs_updated {
            return;
        }
        io.m(id).ensure_outputs_updated = false;
        for i in 0..io.n(id).outputs.len() {
            let Some(e) = io.connected(id, i, false) else { continue };
            let s = io.n(id).outputs[i].clone();
            let mut flows = true;
            if s.ty == IoType::Fluidic && !fluid::disregard_gravity(io, id) && !fluid::disregard_gravity(io, e) {
                let from = fluid::transform_point(io, id, s.handle);
                flows = fluid::allow_liquid_passthrough(io, e, id, from);
            }
            let amount = virt::get_passthrough_amount(io, id, i as i32);
            virt::update_from_input(io, e, if flows { amount } else { 0 }, s.connected_to_slot);
        }
    })
}

/// port: IOEntity.ProcessQueue — the frame budget is wall time in vanilla; ours drains each queue
/// (what vanilla does on RSF_DETERMINISM's frame clock), stopping at an entity blocked this frame.
pub fn process_queue(io: &mut Io) {
    traced(io, "IOEntity.ProcessQueue", None, Vec::new, |io| {
        for q in crate::graph::QUEUE_ORDER {
            let _budget = get_frame_budget_for_queue(io, q);
            while let Some(&front) = io.queues[q as usize].front() {
                if io.nodes.get(&front).is_some_and(|n| n.has_blocked_updated_outputs_this_frame(io.clock.frame)) {
                    break;
                }
                io.queues[q as usize].pop_front();
                if io.nodes.get(&front).is_some_and(|n| !n.destroyed) {
                    virt::update_outputs(io, front);
                }
            }
        }
    })
}

/// `Mathf.Clamp(float, float, float)`: min wins when min > max (Rust's `clamp` panics).
pub fn clamp_f(v: f32, min: f32, max: f32) -> f32 {
    if v < min {
        min
    } else if v > max {
        max
    } else {
        v
    }
}

/// `Mathf.Clamp(int, int, int)`.
pub fn clamp(v: i32, min: i32, max: i32) -> i32 {
    if v < min {
        min
    } else if v > max {
        max
    } else {
        v
    }
}
