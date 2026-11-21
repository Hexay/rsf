//! IOEntity wiring: Init, ConnectTo, Disconnect, ClearConnections, IsConnectedTo. Network updates
//! and industrial notifications are the host's.

use crate::base::{mark_dirty, mark_dirty_force_update_outputs, send_changed_to_root, update_used_outputs};
use crate::graph::{Io, QueueType, Send};
use crate::trace::{flag, int, traced};
use crate::virt;

/// `IOEntity.MarkDirtyForceUpdateOutputs`'s invoke name (Init's, for roots).
pub const FORCE_UPDATE: &str = "MarkDirtyForceUpdateOutputs";

/// port: IOEntity.Init — inputs re-pointed from our outputs; roots get `MarkDirtyForceUpdateOutputs`
/// in `Random.Range(1f, 1f)` s (one draw).
pub fn init(io: &mut Io, id: u64) {
    traced(io, "IOEntity.Init", Some(id), Vec::new, |io| {
        for i in 0..io.n(id).outputs.len() {
            let Some(e) = io.connected(id, i, false) else { continue };
            let to = io.n(id).outputs[i].connected_to_slot;
            if to < 0 || to as usize >= io.n(e).inputs.len() {
                continue;
            }
            let s = &mut io.m(e).inputs[to as usize];
            s.set(id);
            s.connected_to_slot = i as i32;
        }
        update_used_outputs(io, id);
        if io.n(id).kind.is_root() {
            // gotcha: not the lent stream; vanilla's census has no Init site (see io::force_update)
            let t = io.rng.range(1.0, 1.0);
            io.invoke_in(id, FORCE_UPDATE, t);
        }
        apply_infinite_power(io, id);
    })
}

/// port: IOEntity.ApplyInfinitePower
fn apply_infinite_power(io: &mut Io, id: u64) {
    crate::trace::mark("IOEntity.ApplyInfinitePower");
    let q = io.n(id).queue_type();
    if !io.conv.infinite_power || (q != QueueType::ElectricLowPriority && q != QueueType::Industrial) {
        return;
    }
    for i in 0..io.n(id).inputs.len() {
        if io.n(id).inputs[i].main_power_slot {
            virt::update_from_input(io, id, 999, i as i32);
        }
    }
}

/// port: IOEntity.ConnectTo(IOEntity,int,int) — our output `out` to `to`'s input `inp`.
pub fn connect_to(io: &mut Io, id: u64, to: u64, out: i32, inp: i32) {
    traced(io, "IOEntity.ConnectTo", Some(id), || vec![("outputIndex", int(out)), ("inputIndex", int(inp)), ("entity", serde_json::Value::from(to))], |io| {
        let s = &mut io.m(to).inputs[inp as usize];
        s.set(id);
        s.connected_to_slot = out;
        let s = &mut io.m(id).outputs[out as usize];
        s.set(to);
        s.connected_to_slot = inp;
        mark_dirty_force_update_outputs(io, id);
        io.send(id, Send::Update);
        io.send(to, Send::Update);
        send_changed_to_root(io, id, true);
    })
}

/// port: IOEntity.Disconnect
pub fn disconnect(io: &mut Io, id: u64, index: i32, is_input: bool) -> bool {
    traced(io, "IOEntity.Disconnect", Some(id), || vec![("index", int(index)), ("isInput", flag(is_input))], |io| {
        let n = io.n(id);
        if index as usize >= if is_input { n.inputs.len() } else { n.outputs.len() } {
            return false;
        }
        let Some(other) = io.connected(id, index as usize, is_input) else { return false };
        let i = index as usize;
        let far = if is_input { io.n(id).inputs[i].connected_to_slot } else { io.n(id).outputs[i].connected_to_slot } as usize;
        if is_input {
            virt::update_from_input(io, id, 0, index);
        } else {
            virt::update_from_input(io, other, 0, far as i32);
        }
        if is_input {
            io.m(id).inputs[i].clear();
            io.m(other).outputs[far].clear();
        } else {
            io.m(id).outputs[i].clear();
            io.m(other).inputs[far].clear();
        }
        mark_dirty_force_update_outputs(io, id);
        io.send(id, Send::Immediate);
        if is_input {
            send_changed_to_root(io, other, true);
        } else {
            for j in 0..io.n(id).inputs.len() {
                if io.n(id).inputs[j].main_power_slot
                    && let Some(up) = io.connected(id, j, true)
                {
                    send_changed_to_root(io, up, true);
                }
            }
        }
        io.send(other, Send::Immediate);
        for e in [id, other] {
            if io.n(e).io_type == crate::graph::IoType::Industrial {
                crate::conveyor::notify_industrial_network_changed(io, e);
            }
        }
        true
    })
}

/// port: IOEntity.ClearConnections — every wire off both ways, the far ends told 0, then us.
pub fn clear_connections(io: &mut Io, id: u64) {
    traced(io, "IOEntity.ClearConnections", Some(id), Vec::new, |io| {
        let mut industrial = Vec::new();
        for i in 0..io.n(id).inputs.len() {
            let up = io.connected(id, i, true);
            if let Some(up) = up.filter(|_| io.n(id).inputs[i].ty == crate::graph::IoType::Industrial) {
                industrial.push(up);
            }
            if let Some(up) = up {
                for s in &mut io.m(up).outputs {
                    if s.connected == Some(id) {
                        s.clear();
                    }
                }
            }
            io.m(id).inputs[i].clear();
            if let Some(up) = up {
                io.send(up, Send::Update);
            }
        }
        let mut downstream = Vec::new();
        for i in 0..io.n(id).outputs.len() {
            if let Some(down) = io.connected(id, i, false) {
                if io.n(id).outputs[i].ty == crate::graph::IoType::Industrial {
                    industrial.push(down);
                }
                downstream.push(down);
                for s in &mut io.m(down).inputs {
                    if s.connected == Some(id) {
                        s.clear();
                    }
                }
                let to = io.n(id).outputs[i].connected_to_slot;
                virt::update_from_input(io, down, 0, to);
            }
            io.m(id).outputs[i].clear();
        }
        io.send(id, Send::Update);
        for d in downstream {
            if io.nodes.contains_key(&d) {
                mark_dirty(io, d);
                io.send(d, Send::Update);
            }
        }
        for k in 0..io.n(id).inputs.len() {
            virt::update_from_input(io, id, 0, k as i32);
        }
        for e in industrial {
            if io.nodes.get(&e).is_some_and(|n| !n.destroyed) {
                crate::conveyor::notify_industrial_network_changed(io, e);
            }
        }
    })
}

/// port: IOEntity.Shutdown (from DoServerDestroy)
pub fn shutdown(io: &mut Io, id: u64) {
    crate::trace::mark("IOEntity.Shutdown");
    send_changed_to_root(io, id, true);
    clear_connections(io, id);
}

/// port: IOEntity.IsConnectedTo(IOEntity,Int32,Int32,Boolean) — `slot` Some (main power slots only).
/// port: IOEntity.IsConnectedTo(IOEntity,Int32,Boolean) — `slot` None.
pub fn is_connected_to(io: &mut Io, id: u64, entity: u64, slot: Option<i32>, depth: i32, default: bool) -> bool {
    let args = || {
        let mut a = vec![("entity", serde_json::Value::from(entity)), ("depth", int(depth)), ("defaultReturn", flag(default))];
        if let Some(s) = slot {
            a.push(("slot", int(s)));
        }
        a
    };
    traced(io, "IOEntity.IsConnectedTo", Some(id), args, |io| {
        let slots: Vec<usize> = match slot {
            Some(s) if depth > 0 && (s as usize) < io.n(id).inputs.len() => vec![s as usize],
            Some(_) => return false,
            None if depth > 0 => (0..io.n(id).inputs.len()).collect(),
            None => return default,
        };
        for i in slots {
            if !io.n(id).inputs[i].main_power_slot {
                continue;
            }
            let Some(up) = io.connected(id, i, true) else { continue };
            if up == entity || crate::liquid::consider_connected_to(io, id, entity) || is_connected_to(io, up, entity, None, depth - 1, default) {
                return true;
            }
        }
        false
    })
}
